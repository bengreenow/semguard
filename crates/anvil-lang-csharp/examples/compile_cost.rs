//! Spike: what compiling each query costs.
fn main() {
    let language: tree_sitter::Language = tree_sitter_c_sharp::LANGUAGE.into();
    for path in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/queries")).expect("dir") {
        let path = path.expect("entry").path();
        let source = std::fs::read_to_string(&path).expect("reads");
        let best = (0..5)
            .map(|_| {
                let t = std::time::Instant::now();
                let _ = tree_sitter::Query::new(&language, &source).expect("compiles");
                t.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min);
        println!(
            "csharp {} {best:.2} ms",
            path.file_name().unwrap().to_string_lossy()
        );
    }
}
