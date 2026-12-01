//! Hybrid fact search (spec: memory-retrieval; add-memory-retrieval design §1–§3).
//!
//! Two ranked sources merged by Reciprocal Rank Fusion (k = 60):
//!
//! - **Full text:** a tantivy index (rebuildable cache) whose `text` and `entities` fields go
//!   through the `lh` tokenizer: split on non-alphanumerics → lowercase → ё/е fold → stop words
//!   dropped → Snowball stem chosen per token by script (RU/EN), i.e. [`similarity::stems`].
//!   A query matches exact stems (BM25) and, with a lower weight, stems that differ only in the
//!   ending (`жил` / `жив`, `пью` / `пьет`), the same rule as the duplicate heuristics.
//! - **Entity neighborhood:** an in-memory map entity → facts; an entity is matched when every
//!   stem of its name occurs in the query.
//!
//! The index holds current and superseded facts with `current` and `private` flags, so history
//! and privacy are filters, not separate indexes. The engine stays the source of truth: the
//! index is rebuilt from it when missing, corrupt or out of step.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, BoostQuery, Occur, Query, RegexQuery, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, NumericOptions, STORED, STRING, Schema, TextFieldIndexing,
    TextOptions, Value,
};
use tantivy::tokenizer::{Token, TokenStream, Tokenizer};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

use crate::{Error, Fact, Result, similarity};

/// Reciprocal Rank Fusion constant.
pub const RRF_K: f64 = 60.0;
/// Name of the RU/EN stemming tokenizer in the index.
pub const TOKENIZER: &str = "lh";
/// Weight of near-stem (ending-only) matches relative to exact stems.
const SOFT_BOOST: f32 = 0.3;
/// Indexing memory of the single writer thread (tantivy's minimum is 15 MB).
const WRITER_BYTES: usize = 20_000_000;

/// The `lh` tokenizer: [`similarity::stems`] as a tantivy token stream.
#[derive(Clone, Default)]
pub struct StemTokenizer;

pub struct VecTokenStream {
    tokens: Vec<Token>,
    /// Index of the current token plus one (0 = before the first).
    next: usize,
}

impl TokenStream for VecTokenStream {
    fn advance(&mut self) -> bool {
        if self.next < self.tokens.len() {
            self.next += 1;
            true
        } else {
            false
        }
    }

    fn token(&self) -> &Token {
        &self.tokens[self.next - 1]
    }

    fn token_mut(&mut self) -> &mut Token {
        &mut self.tokens[self.next - 1]
    }
}

impl Tokenizer for StemTokenizer {
    type TokenStream<'a> = VecTokenStream;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> VecTokenStream {
        let tokens = similarity::stems(text)
            .into_iter()
            .enumerate()
            .map(|(position, text)| Token {
                offset_from: 0,
                offset_to: 0,
                position,
                text,
                position_length: 1,
            })
            .collect();
        VecTokenStream { tokens, next: 0 }
    }
}

/// What a search returns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchOptions {
    /// At most this many results.
    pub limit: usize,
    /// Also superseded and forgotten facts.
    pub include_history: bool,
    /// Also facts marked private.
    pub include_private: bool,
}

/// One result: a fact id and its fused score (higher is better).
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub id: String,
    pub score: f64,
}

#[derive(Clone, Copy)]
struct Fields {
    id: Field,
    text: Field,
    entities: Field,
    kind: Field,
    current: Field,
    private: Field,
}

fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let stemmed = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer(TOKENIZER)
            .set_index_option(IndexRecordOption::WithFreqs),
    );
    let flag = NumericOptions::default().set_indexed();
    let f = Fields {
        id: b.add_text_field("id", STRING | STORED),
        text: b.add_text_field("text", stemmed.clone()),
        entities: b.add_text_field("entities", stemmed),
        kind: b.add_text_field("kind", STRING),
        current: b.add_u64_field("current", flag.clone()),
        private: b.add_u64_field("private", flag),
    };
    (b.build(), f)
}

/// What the search needs to know about a fact without the engine.
#[derive(Debug, Clone)]
struct Meta {
    current: bool,
    private: bool,
    pinned: bool,
    valid_from: String,
    entities: Vec<String>,
}

impl Meta {
    fn of(f: &Fact) -> Meta {
        Meta {
            current: f.is_current(),
            private: f.private,
            pinned: f.pinned,
            valid_from: f.valid_from.clone(),
            entities: f.entities.clone(),
        }
    }

    fn visible(&self, o: &SearchOptions) -> bool {
        (o.include_history || self.current) && (o.include_private || !self.private)
    }
}

/// Facts by id, facts by entity, entity names by their first stem.
#[derive(Default)]
struct Maps {
    facts: HashMap<String, Meta>,
    by_entity: HashMap<String, HashSet<String>>,
    /// First stem → (all stems, entity name).
    entity_names: HashMap<String, Vec<(Vec<String>, String)>>,
}

impl Maps {
    fn insert(&mut self, id: &str, m: Meta) {
        self.remove(id);
        for e in &m.entities {
            let ids = self.by_entity.entry(e.clone()).or_default();
            if ids.is_empty() {
                let stems = similarity::stems(e);
                if let Some(first) = stems.first() {
                    self.entity_names
                        .entry(first.clone())
                        .or_default()
                        .push((stems.clone(), e.clone()));
                }
            }
            ids.insert(id.to_string());
        }
        self.facts.insert(id.to_string(), m);
    }

    fn remove(&mut self, id: &str) {
        let Some(old) = self.facts.remove(id) else {
            return;
        };
        for e in old.entities {
            let empty = self.by_entity.get_mut(&e).is_some_and(|ids| {
                ids.remove(id);
                ids.is_empty()
            });
            if empty {
                self.by_entity.remove(&e);
                if let Some(first) = similarity::stems(&e).first()
                    && let Some(v) = self.entity_names.get_mut(first)
                {
                    v.retain(|(_, name)| name != &e);
                    if v.is_empty() {
                        self.entity_names.remove(first);
                    }
                }
            }
        }
    }
}

struct Inner {
    writer: IndexWriter,
    reader: IndexReader,
    fields: Fields,
}

/// The search index of one memory store.
pub struct SearchIndex {
    dir: PathBuf,
    inner: Mutex<Inner>,
    maps: RwLock<Maps>,
}

fn store_err(what: &str) -> impl Fn(tantivy::TantivyError) -> Error + '_ {
    move |e| Error::Store(format!("search index: {what}: {e}"))
}

fn open_existing(dir: &Path) -> tantivy::Result<Index> {
    let index = Index::open_in_dir(dir)?;
    let (expected, _) = schema();
    if index.schema() != expected {
        return Err(tantivy::TantivyError::SchemaError(
            "the index has another schema".into(),
        ));
    }
    Ok(index)
}

fn create(dir: &Path) -> Result<Index> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)
            .map_err(|e| Error::Store(format!("cannot remove {}: {e}", dir.display())))?;
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| Error::Store(format!("cannot create {}: {e}", dir.display())))?;
    let (s, _) = schema();
    Index::create_in_dir(dir, s).map_err(store_err("create"))
}

fn inner(index: Index) -> Result<Inner> {
    index.tokenizers().register(TOKENIZER, StemTokenizer);
    let (_, fields) = schema();
    let writer = index
        .writer_with_num_threads(1, WRITER_BYTES)
        .map_err(store_err("open writer"))?;
    let reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::Manual)
        .try_into()
        .map_err(store_err("open reader"))?;
    Ok(Inner {
        writer,
        reader,
        fields,
    })
}

impl SearchIndex {
    /// Open the index in `dir` for the store whose facts (current and past) are `facts`. A
    /// missing or unreadable index, or one whose document count differs from the store, is
    /// rebuilt. Returns the index and whether it was rebuilt.
    pub fn open(dir: &Path, facts: &[Fact]) -> Result<(SearchIndex, bool)> {
        let existing = match open_existing(dir) {
            Ok(index) => match inner(index) {
                Ok(i) => {
                    let n = i.reader.searcher().num_docs();
                    (n == facts.len() as u64).then_some(i)
                }
                Err(e) => {
                    tracing::warn!("memory search index unusable, rebuilding: {e}");
                    None
                }
            },
            Err(e) => {
                if dir.exists() {
                    tracing::warn!("memory search index unreadable, rebuilding: {e}");
                }
                None
            }
        };
        let rebuilt = existing.is_none();
        let i = match existing {
            Some(i) => i,
            None => inner(create(dir)?)?,
        };
        let idx = SearchIndex {
            dir: dir.to_path_buf(),
            inner: Mutex::new(i),
            maps: RwLock::new(Maps::default()),
        };
        if rebuilt {
            idx.rebuild(facts)?;
        } else {
            let mut m = idx.maps.write().expect("search maps");
            for f in facts {
                m.insert(&f.id, Meta::of(f));
            }
        }
        Ok((idx, rebuilt))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Replace the whole index by `facts`.
    pub fn rebuild(&self, facts: &[Fact]) -> Result<()> {
        let mut i = self.inner.lock().expect("search index");
        i.writer
            .delete_all_documents()
            .map_err(store_err("clear"))?;
        let fields = i.fields;
        for f in facts {
            i.writer
                .add_document(doc(fields, f))
                .map_err(store_err("add"))?;
        }
        commit(&mut i)?;
        let mut m = Maps::default();
        for f in facts {
            m.insert(&f.id, Meta::of(f));
        }
        *self.maps.write().expect("search maps") = m;
        Ok(())
    }

    /// Add or replace these facts (by id), committed before returning.
    pub fn put(&self, facts: &[Fact]) -> Result<()> {
        let mut i = self.inner.lock().expect("search index");
        let fields = i.fields;
        for f in facts {
            i.writer
                .delete_term(Term::from_field_text(fields.id, &f.id));
            i.writer
                .add_document(doc(fields, f))
                .map_err(store_err("add"))?;
        }
        commit(&mut i)?;
        let mut m = self.maps.write().expect("search maps");
        for f in facts {
            m.insert(&f.id, Meta::of(f));
        }
        Ok(())
    }

    /// Remove these fact ids, committed before returning.
    pub fn remove(&self, ids: &[String]) -> Result<()> {
        let mut i = self.inner.lock().expect("search index");
        let fields = i.fields;
        for id in ids {
            i.writer.delete_term(Term::from_field_text(fields.id, id));
        }
        commit(&mut i)?;
        let mut m = self.maps.write().expect("search maps");
        for id in ids {
            m.remove(id);
        }
        Ok(())
    }

    /// Number of indexed facts (current and past).
    pub fn len(&self) -> usize {
        self.maps.read().expect("search maps").facts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Ids of pinned facts passing `o` (current, private only when allowed), newest first.
    pub fn pinned(&self, o: &SearchOptions) -> Vec<String> {
        let m = self.maps.read().expect("search maps");
        let mut v: Vec<(&String, &Meta)> = m
            .facts
            .iter()
            .filter(|(_, f)| f.pinned && f.visible(o))
            .collect();
        v.sort_by(|a, b| b.1.valid_from.cmp(&a.1.valid_from).then(b.0.cmp(a.0)));
        v.into_iter().map(|(id, _)| id.clone()).collect()
    }

    /// Hybrid search: full text and entity neighborhood fused by RRF.
    pub fn search(&self, query: &str, o: &SearchOptions) -> Result<Vec<Hit>> {
        if o.limit == 0 {
            return Ok(Vec::new());
        }
        let stems = dedup(similarity::stems(query));
        let text = self.text_ranked(&stems, o)?;
        let ents = self.entity_ranked(&stems, o);
        Ok(rrf(&[text, ents], o.limit))
    }

    /// Full-text ranking (BM25 over exact stems plus weaker near-stem matches).
    fn text_ranked(&self, stems: &[String], o: &SearchOptions) -> Result<Vec<String>> {
        if stems.is_empty() {
            return Ok(Vec::new());
        }
        let (searcher, f) = {
            let i = self.inner.lock().expect("search index");
            (i.reader.searcher(), i.fields)
        };
        let mut should: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for s in stems {
            for field in [f.text, f.entities] {
                should.push((
                    Occur::Should,
                    Box::new(TermQuery::new(
                        Term::from_field_text(field, s),
                        IndexRecordOption::WithFreqs,
                    )),
                ));
            }
            if let Some(pattern) = near_stems(s) {
                for field in [f.text, f.entities] {
                    let re =
                        RegexQuery::from_pattern(&pattern, field).map_err(store_err("query"))?;
                    should.push((
                        Occur::Should,
                        Box::new(BoostQuery::new(Box::new(re), SOFT_BOOST)),
                    ));
                }
            }
        }
        let mut q: Vec<(Occur, Box<dyn Query>)> =
            vec![(Occur::Must, Box::new(BooleanQuery::new(should)))];
        if !o.include_history {
            q.push((Occur::Must, flag_query(f.current, true)));
        }
        if !o.include_private {
            q.push((Occur::MustNot, flag_query(f.private, true)));
        }
        let top = searcher
            .search(
                &BooleanQuery::new(q),
                &TopDocs::with_limit(o.limit * 2).order_by_score(),
            )
            .map_err(store_err("search"))?;
        let mut out = Vec::with_capacity(top.len());
        for (_, addr) in top {
            let d: TantivyDocument = searcher.doc(addr).map_err(store_err("read"))?;
            if let Some(id) = d.get_first(f.id).and_then(|v| v.as_str()) {
                out.push(id.to_string());
            }
        }
        Ok(out)
    }

    /// Facts about entities named in the query: more matched entities first, then newest.
    fn entity_ranked(&self, stems: &[String], o: &SearchOptions) -> Vec<String> {
        let m = self.maps.read().expect("search maps");
        let mut matched: HashSet<&str> = HashSet::new();
        for s in stems {
            for (es, name) in m.entity_names.get(s).into_iter().flatten() {
                if es
                    .iter()
                    .all(|e| stems.iter().any(|q| similarity::same_token(e, q)))
                {
                    matched.insert(name);
                }
            }
        }
        let mut count: HashMap<&str, usize> = HashMap::new();
        for e in matched {
            for id in m.by_entity.get(e).into_iter().flatten() {
                if m.facts.get(id).is_some_and(|f| f.visible(o)) {
                    *count.entry(id).or_default() += 1;
                }
            }
        }
        let mut v: Vec<(&str, usize)> = count.into_iter().collect();
        v.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| m.facts[b.0].valid_from.cmp(&m.facts[a.0].valid_from))
                .then_with(|| b.0.cmp(a.0))
        });
        v.into_iter()
            .take(o.limit * 2)
            .map(|(id, _)| id.to_string())
            .collect()
    }
}

/// Regex over index terms `t` with `similarity::same_token(q, t)` for the query stem `q` of at
/// least 3 characters: `t` starts with `q` minus its last character (`жив` → `живет`, `жил`),
/// or `t` is a prefix of `q` of length k (2 ≤ k ≤ |q| − 2) plus one character. Stems are
/// alphanumeric (`similarity::normalize`), so they need no regex escaping.
pub fn near_stems(q: &str) -> Option<String> {
    let c: Vec<char> = q.chars().collect();
    let n = c.len();
    if n < 3 {
        return None;
    }
    let mut alts = vec![format!("{}.*", c[..n - 1].iter().collect::<String>())];
    for k in 2..n - 1 {
        alts.push(format!("{}.", c[..k].iter().collect::<String>()));
    }
    Some(alts.join("|"))
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    v.into_iter().filter(|s| seen.insert(s.clone())).collect()
}

fn flag_query(field: Field, v: bool) -> Box<dyn Query> {
    Box::new(TermQuery::new(
        Term::from_field_u64(field, v as u64),
        IndexRecordOption::Basic,
    ))
}

fn doc(f: Fields, fact: &Fact) -> TantivyDocument {
    let mut d = TantivyDocument::default();
    d.add_text(f.id, &fact.id);
    d.add_text(f.text, &fact.text);
    d.add_text(f.entities, fact.entities.join(" "));
    d.add_text(f.kind, fact.kind.as_str());
    d.add_u64(f.current, fact.is_current() as u64);
    d.add_u64(f.private, fact.private as u64);
    d
}

fn commit(i: &mut Inner) -> Result<()> {
    i.writer.commit().map_err(store_err("commit"))?;
    i.reader.reload().map_err(store_err("reload"))
}

/// Reciprocal Rank Fusion: score = Σ 1 / (k + rank), rank from 1; ties by id.
pub fn rrf(lists: &[Vec<String>], limit: usize) -> Vec<Hit> {
    let mut score: HashMap<&str, f64> = HashMap::new();
    for l in lists {
        for (i, id) in l.iter().enumerate() {
            *score.entry(id).or_default() += 1.0 / (RRF_K + (i + 1) as f64);
        }
    }
    let mut v: Vec<Hit> = score
        .into_iter()
        .map(|(id, score)| Hit {
            id: id.to_string(),
            score,
        })
        .collect();
    v.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    v.truncate(limit);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, NewFact, new_id};

    const T0: &str = "2026-01-01T00:00:00.000000Z";

    fn fact(text: &str, entities: &[&str]) -> Fact {
        NewFact::manual(text, Kind::Fact)
            .with_entities(entities)
            .validated()
            .unwrap()
            .into_fact(new_id(), T0)
    }

    fn opts(limit: usize) -> SearchOptions {
        SearchOptions {
            limit,
            ..SearchOptions::default()
        }
    }

    fn ids(h: &[Hit]) -> Vec<&str> {
        h.iter().map(|h| h.id.as_str()).collect()
    }

    #[test]
    fn russian_word_forms() {
        let dir = tempfile::tempdir().unwrap();
        let gost = fact("Пишу отчёты по ГОСТ", &[]);
        let mut all = vec![
            fact("Любит зелёный чай", &[]),
            fact("Работает в банке", &[]),
            fact("Отчётный период закрывается в пятницу", &[]),
            fact("Prefers dark mode", &[]),
        ];
        all.push(gost.clone());
        let (idx, rebuilt) = SearchIndex::open(&dir.path().join("idx"), &all).unwrap();
        assert!(rebuilt);
        let hits = idx.search("как оформить отчёт", &opts(3)).unwrap();
        assert!(ids(&hits).contains(&gost.id.as_str()), "{hits:?}");
        // English stemming too
        let hits = idx.search("dark", &opts(3)).unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn word_forms_in_both_directions() {
        let dir = tempfile::tempdir().unwrap();
        let kazan = fact("Живёт в Казани с ноября 2026", &[]);
        let all = vec![kazan.clone(), fact("Не пьёт кофе, пьёт чай", &[])];
        let (idx, _) = SearchIndex::open(&dir.path().join("idx"), &all).unwrap();
        // query stem shorter than the fact's (жив / живет) and longer (жил → жи + 1)
        for q in ["где я живу", "где я жил", "Казань"] {
            let hits = idx.search(q, &opts(3)).unwrap();
            assert_eq!(
                ids(&hits).first(),
                Some(&kazan.id.as_str()),
                "{q}: {hits:?}"
            );
        }
        assert_eq!(near_stems("жив").unwrap(), "жи.*");
        assert_eq!(near_stems("отчет").unwrap(), "отче.*|от.|отч.");
        assert!(near_stems("чай").is_some() && near_stems("я").is_none());
    }

    #[test]
    fn entity_neighborhood() {
        let dir = tempfile::tempdir().unwrap();
        let oleg = fact("Олег — юрист компании", &["Олег"]);
        let all = vec![
            fact("Звонить маме по воскресеньям", &["мама"]),
            oleg.clone(),
        ];
        let (idx, _) = SearchIndex::open(&dir.path().join("idx"), &all).unwrap();
        // only the entity links the query to the fact ("Олегу" is also a word form of the text,
        // so check the entity source alone first)
        let stems = similarity::stems("позвонить Олегу насчёт договора");
        assert_eq!(
            idx.entity_ranked(&stems, &opts(5)),
            std::slice::from_ref(&oleg.id)
        );
        let hits = idx
            .search("позвонить Олегу насчёт договора", &opts(5))
            .unwrap();
        assert_eq!(hits[0].id, oleg.id);
    }

    #[test]
    fn history_and_private_filters() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = fact("Живу в Москве", &["город"]);
        old.valid_to = Some("2026-02-01T00:00:00.000000Z".into());
        let new = fact("Живу в Казани", &["город"]);
        let mut secret = fact("Живу с диагнозом", &[]);
        secret.private = true;
        let all = vec![old.clone(), new.clone(), secret.clone()];
        let (idx, _) = SearchIndex::open(&dir.path().join("idx"), &all).unwrap();
        let cur = idx.search("где я жил раньше", &opts(10)).unwrap();
        assert_eq!(ids(&cur), [new.id.as_str()]);
        let mut o = opts(10);
        o.include_history = true;
        let hist = idx.search("где я жил раньше", &o).unwrap();
        assert!(ids(&hist).contains(&old.id.as_str()), "{hist:?}");
        assert!(!ids(&hist).contains(&secret.id.as_str()));
        o.include_private = true;
        let all_hits = idx.search("где я жил раньше", &o).unwrap();
        assert_eq!(all_hits.len(), 3);
    }

    #[test]
    fn writes_update_and_reopen_keeps_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("idx");
        let a = fact("Любит велосипед", &["спорт"]);
        let (idx, _) = SearchIndex::open(&path, &[]).unwrap();
        idx.put(std::slice::from_ref(&a)).unwrap();
        assert_eq!(idx.search("велосипеды", &opts(5)).unwrap().len(), 1);
        let mut b = a.clone();
        b.pinned = true;
        idx.put(std::slice::from_ref(&b)).unwrap();
        assert_eq!(idx.search("велосипеды", &opts(5)).unwrap().len(), 1);
        assert_eq!(idx.pinned(&opts(5)), std::slice::from_ref(&a.id));
        drop(idx);
        let (idx, rebuilt) = SearchIndex::open(&path, &[b.clone()]).unwrap();
        assert!(!rebuilt, "an index in step with the store is kept");
        assert_eq!(idx.search("спорт", &opts(5)).unwrap().len(), 1);
        idx.remove(std::slice::from_ref(&a.id)).unwrap();
        assert!(idx.search("велосипеды", &opts(5)).unwrap().is_empty());
        assert!(idx.search("спорт", &opts(5)).unwrap().is_empty());
    }

    #[test]
    fn corrupt_index_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("idx");
        let a = fact("Любит велосипед", &[]);
        drop(SearchIndex::open(&path, std::slice::from_ref(&a)).unwrap());
        std::fs::write(path.join("meta.json"), "not json").unwrap();
        let (idx, rebuilt) = SearchIndex::open(&path, std::slice::from_ref(&a)).unwrap();
        assert!(rebuilt);
        assert_eq!(idx.search("велосипед", &opts(5)).unwrap().len(), 1);
    }

    #[test]
    fn rrf_merges_lists() {
        let a = vec!["x".to_string(), "y".to_string()];
        let b = vec!["y".to_string(), "z".to_string()];
        let h = rrf(&[a, b], 2);
        assert_eq!(h[0].id, "y");
        assert_eq!(h.len(), 2);
    }
}
