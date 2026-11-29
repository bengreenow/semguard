//! Spike: summarize one file many times, to profile.
fn main() {
    let path = std::env::args().nth(1).expect("a file");
    let n: usize = std::env::args().nth(2).map_or(20, |n| n.parse().expect("n"));
    let text = std::fs::read_to_string(path).expect("reads");
    let mut best = f64::MAX;
    for _ in 0..n {
        let t = std::time::Instant::now();
        let s = <anvil_lang_go::Frontend as anvil_lang::Frontend>::summarize(&text);
        std::hint::black_box(s);
        best = best.min(t.elapsed().as_secs_f64() * 1e3);
    }
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_go::LANGUAGE.into()).expect("grammar");
    let t = std::time::Instant::now();
    let tree = parser.parse(&text, None).expect("parses");
    println!("summarize best {best:.1} ms; parse alone {:.1} ms; {} nodes", t.elapsed().as_secs_f64() * 1e3, tree.root_node().descendant_count());
    // An agent's edit: a statement inserted in the middle of a function.
    let at = text.len() / 2;
    let at = at + text[at..].find("\n\t").expect("a line") + 1;
    let inserted = "\tx := 1\n";
    let edited = format!("{}{}{}", &text[..at], inserted, &text[at..]);
    let point = |byte: usize| {
        let row = text[..byte].matches('\n').count();
        let col = byte - text[..byte].rfind('\n').map_or(0, |i| i + 1);
        tree_sitter::Point { row, column: col }
    };
    let mut best_inc = f64::MAX;
    for _ in 0..n {
        let mut old = tree.clone();
        old.edit(&tree_sitter::InputEdit {
            start_byte: at,
            old_end_byte: at,
            new_end_byte: at + inserted.len(),
            start_position: point(at),
            old_end_position: point(at),
            new_end_position: tree_sitter::Point { row: point(at).row + 1, column: 0 },
        });
        let t = std::time::Instant::now();
        let new = parser.parse(&edited, Some(&old)).expect("reparses");
        best_inc = best_inc.min(t.elapsed().as_secs_f64() * 1e3);
        std::hint::black_box(new);
    }
    let mut best_full = f64::MAX;
    for _ in 0..n {
        let t = std::time::Instant::now();
        let new = parser.parse(&edited, None).expect("parses");
        best_full = best_full.min(t.elapsed().as_secs_f64() * 1e3);
        std::hint::black_box(new);
    }
    println!("after a one-line edit: reparse from the old tree {best_inc:.2} ms, from nothing {best_full:.1} ms");
}

#[allow(dead_code)]
fn incremental() {}
