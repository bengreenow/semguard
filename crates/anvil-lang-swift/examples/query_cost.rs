//! Spike: what each pattern of sites.scm costs on a file.
use std::time::Instant;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Parser, Query, QueryCursor};

fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let text = std::fs::read_to_string(path).expect("reads");
    let language: tree_sitter::Language = tree_sitter_swift::LANGUAGE.into();
    let source = include_str!("../queries/sites.scm");
    let mut parser = Parser::new();
    parser.set_language(&language).expect("grammar");
    let tree = parser.parse(&text, None).expect("parses");
    let best = |f: &dyn Fn() -> usize| {
        let mut n = 0;
        let ms = (0..7)
            .map(|_| {
                let t = Instant::now();
                n = f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .fold(f64::MAX, f64::min);
        (ms, n)
    };
    let t = Instant::now();
    let all = Query::new(&language, source).expect("compiles");
    println!("compile all: {:.2} ms", t.elapsed().as_secs_f64() * 1e3);
    let blocks: Vec<&str> = source.split("\n\n").filter(|b| b.contains('(')).collect();
    for b in &blocks {
        let t = Instant::now();
        let _ = Query::new(&language, b).expect("compiles");
        let head = b
            .lines()
            .filter(|l| !l.starts_with(';'))
            .next()
            .unwrap_or("");
        println!(
            "  compile {head:<45} {:7.2} ms",
            t.elapsed().as_secs_f64() * 1e3
        );
    }
    let run = |q: &Query| {
        let mut c = QueryCursor::new();
        let mut m = c.matches(q, tree.root_node(), text.as_bytes());
        let mut n = 0;
        while m.next().is_some() {
            n += 1;
        }
        n
    };
    let (ms, n) = best(&|| run(&all));
    println!("all patterns: {ms:.2} ms, {n} matches");
    let (ms, n) = best(&|| {
        let mut c = QueryCursor::new();
        let mut k = c.captures(&all, tree.root_node(), text.as_bytes());
        let mut n = 0;
        while k.next().is_some() {
            n += 1;
        }
        n
    });
    println!("all as captures(): {ms:.2} ms, {n}");
    let (ms, n) = best(&|| anvil_lang::constructs::constructs(&all, &tree, &text).len());
    println!("constructs(): {ms:.2} ms, {n} constructs");
    for i in 0..all.pattern_count() {
        let mut q = Query::new(&language, source).expect("compiles");
        for j in 0..all.pattern_count() {
            if j != i {
                q.disable_pattern(j);
            }
        }
        let start = all.start_byte_for_pattern(i);
        let head: String = source[start..]
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(40)
            .collect();
        let (ms, n) = best(&|| run(&q));
        println!("  pattern {i} {head:<40} {ms:7.2} ms {n:6} matches");
    }
    let (ms, _) = best(&|| {
        let mut c = tree.walk();
        let mut n = 0;
        loop {
            n += 1;
            if c.goto_first_child() {
                continue;
            }
            while !c.goto_next_sibling() {
                if !c.goto_parent() {
                    return n;
                }
            }
        }
    });
    println!("a full tree walk: {ms:.2} ms");
}
