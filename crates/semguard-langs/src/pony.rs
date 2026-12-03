//! Pony for semguard (`.pony`): parses Pony actors, classes, primitives, traits, interfaces,
//! behaviors, functions, FFI `@calls`, `error`, and comments via [`semguard_lang::native`].

use semguard_graph::Relation;
use semguard_lang::ast_relations;
use semguard_lang::native::{
    AstNode, CommentSyntax, Native, NativeLang, NodeInit, ParsedFile, ParsedImport, close_node,
    extract_calls, leading_ident, leading_spaces, scan_comments,
};
use semguard_lang::summary::DeclKind;
use semguard_lang::units::Units;

/// Pony, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pony;

/// Pony's frontend.
pub type Frontend = Native<Pony>;

/// Pony's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("pony");

impl Units for Pony {
    const UNIT: &'static str = "module";
}

impl NativeLang for Pony {
    const NAME: &'static str = "pony";
    const PREFIX: &'static str = "pony";
    const EXTENSIONS: &'static [&'static str] = &["pony"];
    const SKIPPED: &'static [&'static str] = &["_corral", "build", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    fn parse(text: &str) -> ParsedFile {
        parse_pony(text)
    }
}

struct Frame {
    node_id: u32,
    indent: usize,
    ends_with_end: bool,
}

fn parse_pony(text: &str) -> ParsedFile {
    let scanned = scan_comments(
        text,
        CommentSyntax {
            line: &["//"],
            block: Some(("/*", "*/")),
            nested_block: true,
            single_quoted_strings: false,
        },
    );
    let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
    let mut nodes: Vec<AstNode> = Vec::new();
    let mut imports = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut next_id = 2u32;
    let mut prev_line = 1u32;

    for (idx, raw) in scanned.stripped.lines().enumerate() {
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = leading_spaces(raw);
        if trimmed == "end" || trimmed.starts_with("end ") {
            while let Some(top) = stack.pop() {
                close_node(&mut nodes, top.node_id, line);
                if top.ends_with_end {
                    break;
                }
            }
            prev_line = line;
            continue;
        }
        while let Some(top) = stack.last() {
            if top.ends_with_end || indent > top.indent {
                break;
            }
            let id = top.node_id;
            stack.pop();
            close_node(&mut nodes, id, prev_line);
        }

        let parent = stack.last().map_or(1, |f| f.node_id);
        if let Some(path) = parse_use(trimmed) {
            imports.push(ParsedImport { path, line });
            nodes.push(AstNode::new(NodeInit {
                id: next_id,
                parent,
                kind_name: "use_statement",
                field: "item",
                name: None,
                decl_kind: None,
                line,
                text: trimmed,
            }));
            next_id += 1;
        } else if let Some((kind, dk, name)) = parse_pony_decl(trimmed) {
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
            stack.push(Frame {
                node_id: id,
                indent,
                ends_with_end: false,
            });
        } else {
            push_pony_stmt(
                trimmed,
                line,
                parent,
                indent,
                &mut next_id,
                &mut nodes,
                &mut stack,
            );
        }
        prev_line = line;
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

fn push_pony_stmt(
    trimmed: &str,
    line: u32,
    parent: u32,
    indent: usize,
    next_id: &mut u32,
    nodes: &mut Vec<AstNode>,
    stack: &mut Vec<Frame>,
) {
    let id = *next_id;
    *next_id += 1;
    let (kind, opens) = parse_pony_stmt(trimmed);
    let mut node = AstNode::new(NodeInit {
        id,
        parent,
        kind_name: kind,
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
        &["if", "while", "for", "match", "try", "return"],
    );
    nodes.push(node);
    if has_ffi_call(trimmed) {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent: id,
            kind_name: "ffi_call",
            field: "ffi",
            name: None,
            decl_kind: None,
            line,
            text: trimmed,
        }));
        *next_id += 1;
    }
    if opens && !trimmed.ends_with(" end") {
        stack.push(Frame {
            node_id: id,
            indent,
            ends_with_end: true,
        });
    }
}

fn parse_use(trimmed: &str) -> Option<Vec<String>> {
    let rest = trimmed.strip_prefix("use ")?.trim();
    let quote_start = rest.find('"')?;
    let after = &rest[quote_start + 1..];
    let inner = &after[..after.find('"')?];
    if inner.starts_with("lib:") || inner.starts_with("path:") {
        return None;
    }
    let parts: Vec<String> = inner
        .split('/')
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() { None } else { Some(parts) }
}

fn parse_pony_decl(trimmed: &str) -> Option<(&'static str, DeclKind, String)> {
    let specs = [
        ("actor ", "actor_definition", DeclKind::Class),
        ("class ", "class_definition", DeclKind::Class),
        ("struct ", "struct_definition", DeclKind::Struct),
        ("primitive ", "primitive_definition", DeclKind::Class),
        ("trait ", "trait_definition", DeclKind::Interface),
        ("interface ", "interface_definition", DeclKind::Interface),
        ("fun ", "function_definition", DeclKind::Method),
        ("be ", "behavior_definition", DeclKind::Method),
        ("new ", "constructor_definition", DeclKind::Method),
    ];
    for (kw, kind, dk) in specs {
        if let Some(rest) = trimmed.strip_prefix(kw) {
            let mut body = rest.trim_start();
            for cap in ["iso ", "trn ", "ref ", "val ", "box ", "tag "] {
                if let Some(after) = body.strip_prefix(cap) {
                    body = after.trim_start();
                }
            }
            let name = leading_ident(body)?.to_owned();
            return Some((kind, dk, name));
        }
    }
    None
}

fn parse_pony_stmt(trimmed: &str) -> (&'static str, bool) {
    if trimmed.starts_with("if ") || trimmed.starts_with("ifdef ") {
        ("if_expression", true)
    } else if trimmed.starts_with("while ") {
        ("while_expression", true)
    } else if trimmed.starts_with("for ") {
        ("for_expression", true)
    } else if trimmed == "repeat" || trimmed.starts_with("repeat ") {
        ("repeat_expression", true)
    } else if trimmed.starts_with("match ") {
        ("match_expression", true)
    } else if trimmed == "try" || trimmed.starts_with("try ") {
        ("try_expression", true)
    } else if trimmed == "error" || trimmed.starts_with("error ") {
        ("error_expression", false)
    } else {
        ("statement", false)
    }
}

fn has_ffi_call(trimmed: &str) -> bool {
    let bytes = trimmed.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if in_str && bytes[i] == b'\\' {
            i += 1;
        } else if !in_str
            && bytes[i] == b'@'
            && bytes
                .get(i + 1)
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        {
            return true;
        }
        i += 1;
    }
    false
}
