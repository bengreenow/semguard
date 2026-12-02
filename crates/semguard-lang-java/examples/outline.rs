//! Prints a Java file's tree as tree-sitter sees it, for writing the crate's queries:
//! `cargo run -p semguard-lang-java --example outline -- File.java`.

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: outline <File.java>");
        std::process::exit(2);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{path}: {error}");
            std::process::exit(1);
        }
    };
    print!(
        "{}",
        semguard_lang::sitter::outline(&text, &tree_sitter_java::LANGUAGE.into())
    );
}
