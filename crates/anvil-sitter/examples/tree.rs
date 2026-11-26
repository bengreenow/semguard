//! Prints a file's syntax tree, each node with its field and line, to see what a grammar
//! names what: `cargo run -p anvil-sitter --example tree -- swift App.swift`.

use std::fmt::Write as _;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(language), Some(path)) = (args.next(), args.next()) else {
        eprintln!("usage: tree swift|cs FILE");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(path).expect("a readable file");
    let language: tree_sitter::Language = if language == "swift" {
        tree_sitter_swift::LANGUAGE.into()
    } else {
        tree_sitter_c_sharp::LANGUAGE.into()
    };
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("a grammar");
    let tree = parser.parse(&text, None).expect("a tree");
    let mut out = String::new();
    print(&mut out, tree.root_node(), &text, 0, None);
    print!("{out}");
}

fn print(
    out: &mut String,
    node: tree_sitter::Node<'_>,
    text: &str,
    depth: usize,
    field: Option<&str>,
) {
    let snippet: String = text[node.byte_range()].chars().take(40).collect();
    let field = field.map_or_else(String::new, |field| format!("{field}: "));
    let _ = writeln!(
        out,
        "{}{field}{} [{}] {:?}",
        "  ".repeat(depth),
        node.kind(),
        node.start_position().row + 1,
        snippet.replace('\n', " ")
    );
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            if cursor.node().is_named() {
                print(out, cursor.node(), text, depth + 1, cursor.field_name());
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}
