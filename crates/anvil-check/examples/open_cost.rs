//! Spike: what opening a project (config, library, rules) costs. `open_cost <root>...`
fn main() {
    for root in std::env::args().skip(1) {
        let root = std::path::PathBuf::from(root);
        let mut best = f64::MAX;
        let mut rules = 0;
        for _ in 0..9 {
            let inputs = anvil_cache::Inputs::new();
            let t = std::time::Instant::now();
            let project = anvil_check::Project::open(&root, &inputs).expect("opens");
            best = best.min(t.elapsed().as_secs_f64() * 1e3);
            rules = project.rules.len();
        }
        println!("{} open best {best:.2} ms, {rules} rules", root.display());
    }
}
