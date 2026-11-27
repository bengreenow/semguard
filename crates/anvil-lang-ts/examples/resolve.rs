//! Resolves one import as anvil does: `cargo run -p anvil-lang-ts --example resolve -- <root> <file> <specifier>`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let imports = anvil_lang_ts::Imports::new(std::path::Path::new(&args[0]));
    println!("{:?}", imports.resolve(&args[1], &args[2]));
}
