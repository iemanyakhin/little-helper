//! Little Helper temporal engine (spec: temporal; add-temporal-engine design §1–§6).
//!
//! The model extracts, code computes: [`parse::parse_rules`] turns common Russian and English
//! phrases into a structured [`TemporalExpr`] without a model, [`fallback`] builds the strict
//! structured-output request for the spans the rules do not cover, and [`resolve::resolve`]
//! computes exact dates, instants, ranges and RRULEs on `jiff` (IANA zones, DST). The crate has
//! no I/O: callers bring the clock, the zone, preferences and the model.

pub mod cal;
pub mod check;
pub mod context;
pub mod eval;
pub mod expr;
pub mod fallback;
mod lex;
pub mod parse;
pub mod prefs;
pub mod resolve;

pub use cal::Lang;
pub use expr::TemporalExpr;
pub use prefs::Prefs;
pub use resolve::{Resolution, resolve};
