//! Write the scenario-8 sample project (budget workbook, report, presentation, PDF, CSV,
//! notes) into a folder: `cargo run -p lh-office --features fixtures --example sample_project -- <dir>`.

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: sample_project <dir>");
    for f in lh_office::fixtures::sample_project(std::path::Path::new(&dir)).expect("write files") {
        println!("{dir}/{f}");
    }
}
