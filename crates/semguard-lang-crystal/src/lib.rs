//! Crystal for semguard (`.cr`): parses Crystal modules, classes, structs, enums,
//! methods, control flow, `not_nil!`, `uninitialized`, and `#` comments via
//! [`semguard_lang::native`].

use semguard_graph::Relation;
use semguard_lang::ast_relations;
use semguard_lang::native::{
    AstNode, CallSite, CommentSyntax, Native, NativeLang, NodeInit, ParsedFile, ParsedImport,
    close_node, extract_calls, leading_ident_with, scan_comments,
};
use semguard_lang::summary::DeclKind;
use semguard_lang::units::Units;

/// Crystal, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Crystal;

/// Crystal's frontend.
pub type Frontend = Native<Crystal>;

/// Crystal's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("crystal");

impl Units for Crystal {
    const UNIT: &'static str = "module";
}

impl NativeLang for Crystal {
    const NAME: &'static str = "crystal";
    const PREFIX: &'static str = "crystal";
    const EXTENSIONS: &'static [&'static str] = &["cr"];
    const SKIPPED: &'static [&'static str] = &["lib", "bin", ".shards", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    fn parse(text: &str) -> ParsedFile {
        parse_crystal(text)
    }
}

fn parse_crystal(text: &str) -> ParsedFile {
    let scanned = scan_comments(
        text,
        CommentSyntax {
            line: &["#"],
            block: None,
            nested_block: false,
            single_quoted_strings: true,
        },
    );
    let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
    let mut nodes: Vec<AstNode> = Vec::new();
    let mut imports = Vec::new();
    let mut stack: Vec<u32> = Vec::new();
    let mut next_id = 2u32;

    for (idx, raw) in scanned.stripped.lines().enumerate() {
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "end" || trimmed.starts_with("end ") {
            if let Some(id) = stack.pop() {
                close_node(&mut nodes, id, line);
            }
            continue;
        }
        let parent = stack.last().copied().unwrap_or(1);
        let cleaned = trimmed
            .strip_prefix("private ")
            .or_else(|| trimmed.strip_prefix("protected "))
            .or_else(|| trimmed.strip_prefix("abstract "))
            .unwrap_or(trimmed)
            .trim_start();

        if let Some(path) = parse_require(cleaned) {
            imports.push(ParsedImport { path, line });
            nodes.push(AstNode::new(NodeInit {
                id: next_id,
                parent,
                kind_name: "require_statement",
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
            if !trimmed.ends_with(" end") {
                stack.push(id);
            }
        } else {
            let id = next_id;
            next_id += 1;
            let (kind, opens) = parse_stmt(cleaned);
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
            node.calls = crystal_calls(trimmed, line);
            nodes.push(node);
            push_crystal_extras(&mut nodes, &mut next_id, id, trimmed, line);
            if opens && !trimmed.ends_with(" end") {
                stack.push(id);
            }
        }
    }
    for id in stack {
        close_node(&mut nodes, id, total_lines);
    }
    ParsedFile {
        total_lines,
        nodes,
        comments: scanned.comments,
        imports,
    }
}

fn push_crystal_extras(
    nodes: &mut Vec<AstNode>,
    next_id: &mut u32,
    owner: u32,
    trimmed: &str,
    line: u32,
) {
    if trimmed.contains(".not_nil!") {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent: owner,
            kind_name: "not_nil_call",
            field: "not_nil",
            name: None,
            decl_kind: None,
            line,
            text: "not_nil!",
        }));
        *next_id += 1;
    }
    if trimmed.contains("uninitialized ") {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent: owner,
            kind_name: "uninitialized_expression",
            field: "uninitialized",
            name: None,
            decl_kind: None,
            line,
            text: "uninitialized",
        }));
        *next_id += 1;
    }
}

fn crystal_calls(trimmed: &str, line: u32) -> Vec<CallSite> {
    let mut calls = extract_calls(
        trimmed,
        line,
        false,
        false,
        b"!?",
        &["if", "unless", "while", "until"],
    );
    for bare in ["puts ", "p ", "p! ", "pp ", "pp! ", "sleep ", "system "] {
        if trimmed.starts_with(bare) {
            calls.push(CallSite {
                callee: bare.trim().to_owned(),
                args: None,
                line,
            });
        }
    }
    calls
}

fn parse_require(s: &str) -> Option<Vec<String>> {
    let rest = s
        .strip_prefix("require ")?
        .trim()
        .trim_matches(|c| c == '"' || c == '\'');
    let parts: Vec<String> = rest
        .split('/')
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() { None } else { Some(parts) }
}

fn parse_decl(s: &str) -> Option<(&'static str, DeclKind, String)> {
    let prefixes = [
        ("module ", "module_definition", DeclKind::Module),
        ("class ", "class_definition", DeclKind::Class),
        ("struct ", "struct_definition", DeclKind::Struct),
        ("enum ", "enum_definition", DeclKind::Enum),
        ("def ", "method_definition", DeclKind::Method),
    ];
    for (kw, kind, dk) in prefixes {
        if let Some(rest) = s.strip_prefix(kw) {
            let clean = rest
                .trim_start()
                .strip_prefix("self.")
                .unwrap_or(rest.trim_start());
            let name = leading_ident_with(clean, b"!?")?.to_owned();
            return Some((kind, dk, name));
        }
    }
    None
}

fn parse_stmt(s: &str) -> (&'static str, bool) {
    if s.starts_with("if ") {
        ("if_expression", true)
    } else if s.starts_with("unless ") {
        ("unless_expression", true)
    } else if s.starts_with("while ") {
        ("while_expression", true)
    } else if s.starts_with("until ") {
        ("until_expression", true)
    } else if s.starts_with("case ") {
        ("case_expression", true)
    } else if s == "begin" || s.starts_with("begin ") {
        ("begin_expression", true)
    } else if s == "rescue" || s.starts_with("rescue ") {
        ("rescue_clause", false)
    } else {
        ("statement", false)
    }
}
