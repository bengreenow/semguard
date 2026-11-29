//! Spike: sites.scm by tree-sitter's Query and by anvil-lang's matcher, on every file of a
//! project: the same constructs, and what each costs. `matcher_compare <root>`
use std::time::{Duration, Instant};

fn key(c: &anvil_lang::constructs::Construct<'_>) -> String {
    let mut parts: Vec<String> = c.parts.iter().map(|p| format!("{}={}:{}/{}", p.role, p.node, p.text, p.children)).collect();
    parts.sort();
    format!("{}@{}..{} in {:?} {}", c.kind, c.node.start_byte(), c.node.end_byte(), c.outer, parts.join(" "))
}

fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("a root"));
    let language: tree_sitter::Language = tree_sitter_swift::LANGUAGE.into();
    let source = include_str!("../queries/sites.scm");
    let t = Instant::now();
    let query = tree_sitter::Query::new(&language, source).expect("compiles");
    let compile_query = t.elapsed();
    let t = Instant::now();
    let patterns = anvil_lang::matcher::Patterns::parse(&language, source).expect("parses");
    let compile_matcher = t.elapsed();
    let out = std::process::Command::new("git").args(["ls-files", "*.swift"]).current_dir(&root).output().expect("git");
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).expect("grammar");
    let (mut by_query, mut by_matcher, mut parse) = (Duration::ZERO, Duration::ZERO, Duration::ZERO);
    let (mut files, mut constructs, mut differ) = (0, 0, 0);
    for file in String::from_utf8_lossy(&out.stdout).lines() {
        let Ok(text) = std::fs::read_to_string(root.join(file)) else { continue };
        let t = Instant::now();
        let Some(tree) = parser.parse(&text, None) else { continue };
        parse += t.elapsed();
        files += 1;
        let t = Instant::now();
        let a = anvil_lang::constructs::constructs(&query, &tree, &text);
        by_query += t.elapsed();
        let t = Instant::now();
        let b = patterns.constructs(&tree, &text);
        by_matcher += t.elapsed();
        constructs += a.len();
        let a: Vec<String> = a.iter().map(key).collect();
        let b: Vec<String> = b.iter().map(key).collect();
        if a != b {
            differ += 1;
            if differ <= 3 {
                let only_a: Vec<_> = a.iter().filter(|x| !b.contains(x)).take(3).collect();
                let only_b: Vec<_> = b.iter().filter(|x| !a.contains(x)).take(3).collect();
                println!("DIFFER {file}: query {} matcher {}; only query {only_a:?}; only matcher {only_b:?}", a.len(), b.len());
            }
        }
    }
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    println!("swift: {files} files, {constructs} constructs, {differ} files differ");
    println!("  compile: Query {:.2} ms, matcher {:.3} ms", ms(compile_query), ms(compile_matcher));
    println!("  match:   Query {:.2} ms, matcher {:.2} ms (parse {:.1} ms)", ms(by_query), ms(by_matcher), ms(parse));
}
