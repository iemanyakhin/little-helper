//! The `temporal-ru-en` set (spec: temporal, "Evaluation set").

use lh_time::eval::{Verdict, load, matches, rule_expr, run_rules};
use lh_time::{TemporalExpr, parse};

const SET: &str = include_str!("../../../evals/temporal-ru-en.jsonl");

#[test]
fn set_has_enough_cases_and_categories() {
    let cases = load(SET).unwrap();
    assert!(cases.len() >= 500, "{} cases", cases.len());
    for cat in [
        "dst",
        "absolute",
        "colloquial",
        "recurrence",
        "model",
        "english",
    ] {
        assert!(cases.iter().any(|c| c.category == cat), "no {cat} cases");
    }
    // leap years, year and month ends
    for needle in ["2028-02-29", "2027-01-01", "2027-02-28"] {
        assert!(SET.contains(needle), "no case reaches {needle}");
    }
}

/// The Rust resolver agrees with the independent resolver that produced `expect` on every gold
/// expression.
#[test]
fn resolver_matches_the_reference_on_gold_expressions() {
    let mut bad = Vec::new();
    for c in load(SET).unwrap() {
        let Some(e) = &c.expr else { continue };
        let e = TemporalExpr::from_json(e).unwrap();
        let r = c.resolve(&e);
        if !matches(&r, &c.expect) {
            bad.push(format!(
                "{}: {:?} vs {}",
                c.id,
                r.map(|r| r.to_json(c.language())),
                c.expect
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// Rules alone are exact on the rule-covered subset and leave the model cases to the model.
#[test]
fn rules_only_subset_is_exact() {
    let mut bad = Vec::new();
    for c in load(SET).unwrap() {
        let v = run_rules(&c);
        if c.rules && v != Verdict::Pass {
            bad.push(format!("{} `{}`: {v:?}", c.id, c.text));
        }
        if !c.rules {
            let p = parse::parse_rules(&c.text);
            if rule_expr(&c.text).is_ok() || p.model_span(&c.text).is_none() {
                bad.push(format!(
                    "{} `{}`: rules should leave it to the model: {p:?}",
                    c.id, c.text
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} failures:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
