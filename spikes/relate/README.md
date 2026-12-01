# Spike: Relate as the Hearth L2 store

A standalone cargo project (an empty `[workspace]` keeps it out of the root workspace).
It checks the `relate` crate (1.4.0, embedded Cypher graph DB) against the L2 "semantic facts"
design (concept.md §2.3, §5.4). Results and decision: `docs/adr/0002-memory-graph-relate.md`.

## Build

```sh
CARGO_BUILD_JOBS=2 cargo build --release   # first build ~7 min on M3/8 GB, relinks take ~5 min
```

## Run

```sh
B=target/release/relate-spike
mkdir -p data

# 1-2. schema + 100k facts, 20k entities, ~200k edges into a single-file store
/usr/bin/time -l $B load data/f100k.rl 100000

# 3. p50/p95 over 200 runs: current facts, as-of, 2-hop, supersede-in-tx
/usr/bin/time -l $B bench data/f100k.rl 200

# 4. reopen after restart: load time + integrity counts
/usr/bin/time -l $B reopen data/f100k.rl

# crash check: kill -9 during the supersede loop, then reopen
$B load data/crash.rl 100000 && ($B bench data/crash.rl 2000 &) ; sleep 5; pkill -9 -f "bench data/crash.rl"
$B reopen data/crash.rl     # current must stay 80000; rels = 200500 + 2*supersedes

# 5. markdown codec + git diff after superseding one fact
mkdir -p /tmp/md && cd /tmp/md && git init -q
$B md-demo vault seed && git add -A && git commit -qm seed
$B md-demo vault supersede && git diff -- vault ':!vault/.relate'

# markdown codec at scale (a directory store, one .md file per node)
SPIKE_CODEC=markdown $B load data/md20k 20000
```

`SPIKE_CODEC=parquet|json|markdown` picks the codec of a new store. A path ending in `.rl` is a
single file; any other path is a directory store. `data/` and `target/` are gitignored.

## Data model

```
(:Person {name})-[:PREFERS {valid_from, confidence, source}]->(:Preference {name, text})
(:Entity {name, kind})-[:HAS_FACT]->(:Fact {name, text, valid_from, valid_to, recorded_at, source_event, confidence})
(:Fact)-[:SUPERSEDES]->(:Fact)
(:Entity)-[:RELATED_TO {type}]->(:Entity)
```

Unique constraints on `name` for every label (this also creates the lookup index). Each entity has 5
facts; fact slot 0 is superseded by slot 1 (20% of facts are historical). Timestamps are Cypher
`datetime` values. Every node has a unique `name` because the markdown codec needs one per label
(it is the file name).

`results/` holds the raw output of the measured runs.
