//! Prints a file's syntax tree, each node with its field and line, to see what the
//! grammar names what: `cargo run -p semguard-lang-swift --example tree -- App.swift`.

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: tree FILE");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(path).expect("a readable file");
    print!(
        "{}",
        semguard_lang::sitter::outline(&text, &tree_sitter_swift::LANGUAGE.into())
    );
}
