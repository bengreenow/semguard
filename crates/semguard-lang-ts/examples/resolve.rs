//! Resolves one import as semguard does: `cargo run -p semguard-lang-ts --example resolve -- <root> <file> <specifier>`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let imports = semguard_lang_ts::Imports::new(std::path::Path::new(&args[0]));
    println!("{:?}", imports.resolve(&args[1], &args[2]));
}
