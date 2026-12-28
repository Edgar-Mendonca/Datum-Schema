//! Writes docs/BENCHMARK.md: the drawing-reading benchmark (crates/core/src/bench.rs).
fn main() {
    let scores = datum_core::bench::run();
    let page = datum_core::bench::markdown(&scores);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/BENCHMARK.md");
    std::fs::write(path, &page).expect("write docs/BENCHMARK.md");
    print!("{page}");
}
