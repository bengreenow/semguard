//! Prints a Java file's summary, for writing the crate's queries:
//! `cargo run -p semguard-lang-java --example summary -- File.java`.

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: summary <File.java>");
        std::process::exit(2);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{path}: {error}");
            std::process::exit(1);
        }
    };
    println!(
        "{:#?}",
        semguard_lang::grammar::summarize::<semguard_langs::java::Java>(&text)
    );
}
