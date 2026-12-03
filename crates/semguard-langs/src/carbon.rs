//! Carbon for semguard (`.carbon`): parses Carbon packages, imports, functions, classes,
//! interfaces, choices, control flow, and comments via [`semguard_lang::native`].

use semguard_graph::Relation;
use semguard_lang::ast_relations;
use semguard_lang::native::{
    AstNode, CommentSyntax, Native, NativeLang, NodeInit, ParsedFile, ParsedImport, brace_delta,
    close_node, extract_calls, has_empty_braces, leading_ident, scan_comments,
};
use semguard_lang::summary::DeclKind;
use semguard_lang::units::Units;

/// Carbon, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Carbon;

/// Carbon's frontend.
pub type Frontend = Native<Carbon>;

/// Carbon's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("carbon");

impl Units for Carbon {
    const UNIT: &'static str = "module";
}

impl NativeLang for Carbon {
    const NAME: &'static str = "carbon";
    const PREFIX: &'static str = "carbon";
    const EXTENSIONS: &'static [&'static str] = &["carbon"];
    const SKIPPED: &'static [&'static str] = &["bazel-bin", "bazel-out", "build", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    fn parse(text: &str) -> ParsedFile {
        parse_carbon(text)
    }
}

struct Scope {
    node_id: u32,
    brace_depth: i32,
}

fn parse_carbon(text: &str) -> ParsedFile {
    let scanned = scan_comments(
        text,
        CommentSyntax {
            line: &["//"],
            block: None,
            nested_block: false,
            single_quoted_strings: false,
        },
    );
    let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
    let mut nodes: Vec<AstNode> = Vec::new();
    let mut imports = Vec::new();
    let mut stack: Vec<Scope> = Vec::new();
    let mut next_id = 2u32;
    let mut depth = 0i32;

    for (idx, raw) in scanned.stripped.lines().enumerate() {
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let before = depth;
        let delta = brace_delta(trimmed);
        let cleaned = strip_modifiers(trimmed);
        let parent = stack.last().map_or(1, |s| s.node_id);

        if let Some(path) = parse_import(cleaned) {
            imports.push(ParsedImport { path, line });
            nodes.push(AstNode::new(NodeInit {
                id: next_id,
                parent,
                kind_name: "import_declaration",
                field: "item",
                name: None,
                decl_kind: None,
                line,
                text: trimmed,
            }));
            next_id += 1;
        } else if let Some((kind, dk, name)) = parse_decl(cleaned) {
            let id = next_id;
            next_id += 1;
            nodes.push(AstNode::new(NodeInit {
                id,
                parent,
                kind_name: kind,
                field: "item",
                name: Some(name),
                decl_kind: Some(dk),
                line,
                text: trimmed,
            }));
            push_extras(&mut nodes, &mut next_id, id, trimmed, line);
            if delta > 0 {
                stack.push(Scope {
                    node_id: id,
                    brace_depth: before,
                });
            }
        } else {
            push_carbon_stmt(
                cleaned,
                trimmed,
                line,
                parent,
                before,
                delta,
                &mut next_id,
                &mut nodes,
                &mut stack,
            );
        }

        depth = (depth + delta).max(0);
        while let Some(top) = stack.last() {
            if depth > top.brace_depth {
                break;
            }
            let closed = top.node_id;
            stack.pop();
            close_node(&mut nodes, closed, line);
        }
    }
    for top in stack {
        close_node(&mut nodes, top.node_id, total_lines);
    }
    ParsedFile {
        total_lines,
        nodes,
        comments: scanned.comments,
        imports,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_carbon_stmt(
    cleaned: &str,
    trimmed: &str,
    line: u32,
    parent: u32,
    before: i32,
    delta: i32,
    next_id: &mut u32,
    nodes: &mut Vec<AstNode>,
    stack: &mut Vec<Scope>,
) {
    let id = *next_id;
    *next_id += 1;
    let mut node = AstNode::new(NodeInit {
        id,
        parent,
        kind_name: stmt_kind(cleaned),
        field: "statement",
        name: None,
        decl_kind: None,
        line,
        text: trimmed,
    });
    node.calls = extract_calls(
        trimmed,
        line,
        true,
        false,
        &[],
        &["if", "for", "while", "match", "return"],
    );
    nodes.push(node);
    push_extras(nodes, next_id, id, trimmed, line);
    if delta > 0 {
        stack.push(Scope {
            node_id: id,
            brace_depth: before,
        });
    }
}

fn push_extras(nodes: &mut Vec<AstNode>, next_id: &mut u32, owner: u32, trimmed: &str, line: u32) {
    if has_empty_braces(trimmed) {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent: owner,
            kind_name: "empty_block",
            field: "body",
            name: None,
            decl_kind: None,
            line,
            text: "{}",
        }));
        *next_id += 1;
    }
    if contains_word(trimmed, "unsafe") {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent: owner,
            kind_name: "unsafe_expression",
            field: "unsafe",
            name: None,
            decl_kind: None,
            line,
            text: "unsafe",
        }));
        *next_id += 1;
    }
}

fn strip_modifiers(mut s: &str) -> &str {
    for kw in [
        "private ",
        "protected ",
        "abstract ",
        "base ",
        "virtual ",
        "override ",
        "extern ",
        "export ",
    ] {
        while let Some(rest) = s.strip_prefix(kw) {
            s = rest.trim_start();
        }
    }
    s
}

fn parse_import(s: &str) -> Option<Vec<String>> {
    let rest = s.strip_prefix("import ")?.trim();
    let end = rest.find(';').unwrap_or(rest.len());
    let parts: Vec<String> = rest[..end]
        .split([' ', '.', '"', '/'])
        .filter(|p| !p.is_empty() && *p != "library")
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() { None } else { Some(parts) }
}

fn parse_decl(s: &str) -> Option<(&'static str, DeclKind, String)> {
    let prefixes = [
        ("fn ", "function_definition", DeclKind::Function),
        ("class ", "class_definition", DeclKind::Class),
        ("interface ", "interface_definition", DeclKind::Interface),
        ("choice ", "choice_definition", DeclKind::Enum),
    ];
    for (kw, kind, dk) in prefixes {
        if let Some(rest) = s.strip_prefix(kw) {
            let name = leading_ident(rest.trim_start())?.to_owned();
            return Some((kind, dk, name));
        }
    }
    None
}

fn stmt_kind(s: &str) -> &'static str {
    if s.starts_with("if ") || s.starts_with("if(") {
        "if_statement"
    } else if s.starts_with("for ") || s.starts_with("for(") {
        "for_statement"
    } else if s.starts_with("while ") || s.starts_with("while(") {
        "while_statement"
    } else if s.starts_with("match ") || s.starts_with("match(") {
        "match_statement"
    } else if s.starts_with("var ") {
        "var_definition"
    } else if s.starts_with("package ") {
        "package_declaration"
    } else {
        "statement"
    }
}

fn contains_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|w| w == word)
}
