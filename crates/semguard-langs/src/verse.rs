//! Verse for semguard (`.verse`): parses Epic Games Verse modules, classes, structs,
//! interfaces, enums, functions, effects, concurrency blocks, and comments via
//! [`semguard_lang::native`].

use semguard_graph::Relation;
use semguard_lang::ast_relations;
use semguard_lang::native::{
    AstNode, CommentSyntax, Native, NativeLang, NodeInit, ParsedFile, ParsedImport, brace_delta,
    close_node, extract_calls, has_empty_braces, leading_ident, leading_spaces, scan_comments,
};
use semguard_lang::summary::DeclKind;
use semguard_lang::units::Units;

/// Verse, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Verse;

/// Verse's frontend.
pub type Frontend = Native<Verse>;

/// Verse's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("verse");

impl Units for Verse {
    const UNIT: &'static str = "module";
}

impl NativeLang for Verse {
    const NAME: &'static str = "verse";
    const PREFIX: &'static str = "verse";
    const EXTENSIONS: &'static [&'static str] = &["verse"];
    const SKIPPED: &'static [&'static str] = &[
        "Saved",
        "Intermediate",
        "DerivedDataCache",
        "node_modules",
        ".git",
    ];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    fn parse(text: &str) -> ParsedFile {
        parse_verse(text)
    }
}

struct ScopeFrame {
    node_id: u32,
    indent: usize,
    brace_depth: i32,
    is_brace_block: bool,
}

const CONTROL_KEYWORDS: &[(&str, &str)] = &[
    ("if", "if_expression"),
    ("else", "else_clause"),
    ("for", "for_expression"),
    ("loop", "loop_expression"),
    ("case", "case_expression"),
    ("block", "block_expression"),
    ("sync", "sync_expression"),
    ("race", "race_expression"),
    ("rush", "rush_expression"),
    ("branch", "branch_expression"),
    ("spawn", "spawn_expression"),
    ("defer", "defer_expression"),
];

const NON_CALL_KEYWORDS: &[&str] = &[
    "if",
    "for",
    "case",
    "class",
    "struct",
    "enum",
    "interface",
    "module",
    "tuple",
];

fn parse_verse(text: &str) -> ParsedFile {
    let scanned = scan_comments(
        text,
        CommentSyntax {
            line: &["#"],
            block: Some(("<#", "#>")),
            nested_block: true,
            single_quoted_strings: false,
        },
    );
    let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
    let mut nodes: Vec<AstNode> = Vec::new();
    let mut imports = Vec::new();
    let mut stack: Vec<ScopeFrame> = Vec::new();
    let mut next_id = 2u32;
    let mut brace_depth = 0i32;
    let mut prev_line = 1u32;

    for (idx, raw) in scanned.stripped.lines().enumerate() {
        let line = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = leading_spaces(raw);
        while let Some(top) = stack.last() {
            if top.is_brace_block || indent > top.indent {
                break;
            }
            let id = top.node_id;
            stack.pop();
            close_node(&mut nodes, id, prev_line);
        }

        let parent = stack.last().map_or(1, |f| f.node_id);
        let before_brace = brace_depth;
        let delta = brace_delta(trimmed);

        push_verse_line(
            trimmed,
            line,
            parent,
            indent,
            before_brace,
            delta,
            &mut next_id,
            &mut nodes,
            &mut imports,
            &mut stack,
        );

        brace_depth = (brace_depth + delta).max(0);
        while let Some(top) = stack.last() {
            if !top.is_brace_block || brace_depth > top.brace_depth {
                break;
            }
            let id = top.node_id;
            stack.pop();
            close_node(&mut nodes, id, line);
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

#[allow(clippy::too_many_arguments)]
fn push_verse_line(
    trimmed: &str,
    line: u32,
    parent: u32,
    indent: usize,
    before_brace: i32,
    delta: i32,
    next_id: &mut u32,
    nodes: &mut Vec<AstNode>,
    imports: &mut Vec<ParsedImport>,
    stack: &mut Vec<ScopeFrame>,
) {
    if let Some(path) = parse_using(trimmed) {
        imports.push(ParsedImport { path, line });
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent,
            kind_name: "using_directive",
            field: "item",
            name: None,
            decl_kind: None,
            line,
            text: trimmed,
        }));
        *next_id += 1;
    } else if let Some((kind, dk, name)) = parse_type_or_module(trimmed) {
        let id = *next_id;
        *next_id += 1;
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
        attach_empty(nodes, next_id, id, trimmed, line);
        open_scope(stack, id, trimmed, indent, before_brace, delta);
    } else if let Some(name) = strip_keyword(trimmed, "var").and_then(leading_ident) {
        let id = *next_id;
        *next_id += 1;
        let mut n = AstNode::new(NodeInit {
            id,
            parent,
            kind_name: "var_definition",
            field: "statement",
            name: Some(name.to_owned()),
            decl_kind: None,
            line,
            text: trimmed,
        });
        n.calls = extract_calls(trimmed, line, false, true, &[], NON_CALL_KEYWORDS);
        nodes.push(n);
    } else if let Some(name) = parse_function_decl(trimmed) {
        let id = *next_id;
        *next_id += 1;
        let dk = if in_type(nodes, parent) {
            DeclKind::Method
        } else {
            DeclKind::Function
        };
        let mut n = AstNode::new(NodeInit {
            id,
            parent,
            kind_name: "function_definition",
            field: "item",
            name: Some(name),
            decl_kind: Some(dk),
            line,
            text: trimmed,
        });
        if let Some((_, rhs)) = trimmed.split_once('=') {
            n.calls = extract_calls(rhs, line, false, true, &[], NON_CALL_KEYWORDS);
        }
        nodes.push(n);
        attach_empty(nodes, next_id, id, trimmed, line);
        open_scope(stack, id, trimmed, indent, before_brace, delta);
    } else {
        let id = *next_id;
        *next_id += 1;
        let ctrl = parse_control_keyword(trimmed);
        let mut n = AstNode::new(NodeInit {
            id,
            parent,
            kind_name: ctrl.unwrap_or("statement"),
            field: "statement",
            name: None,
            decl_kind: None,
            line,
            text: trimmed,
        });
        n.calls = extract_calls(trimmed, line, false, true, &[], NON_CALL_KEYWORDS);
        nodes.push(n);
        if ctrl.is_some() {
            attach_empty(nodes, next_id, id, trimmed, line);
            open_scope(stack, id, trimmed, indent, before_brace, delta);
        }
    }
}

fn open_scope(
    stack: &mut Vec<ScopeFrame>,
    node_id: u32,
    trimmed: &str,
    indent: usize,
    brace_depth: i32,
    delta: i32,
) {
    if delta > 0 {
        stack.push(ScopeFrame {
            node_id,
            indent,
            brace_depth,
            is_brace_block: true,
        });
    } else if trimmed.ends_with(':') || trimmed.ends_with('=') {
        stack.push(ScopeFrame {
            node_id,
            indent,
            brace_depth,
            is_brace_block: false,
        });
    }
}

fn attach_empty(
    nodes: &mut Vec<AstNode>,
    next_id: &mut u32,
    parent: u32,
    trimmed: &str,
    line: u32,
) {
    if has_empty_braces(trimmed) {
        nodes.push(AstNode::new(NodeInit {
            id: *next_id,
            parent,
            kind_name: "empty_block",
            field: "body",
            name: None,
            decl_kind: None,
            line,
            text: "{}",
        }));
        *next_id += 1;
    }
}

fn in_type(nodes: &[AstNode], parent: u32) -> bool {
    nodes.iter().rev().any(|n| {
        n.id == parent
            && matches!(
                n.decl_kind,
                Some(DeclKind::Class | DeclKind::Struct | DeclKind::Interface)
            )
    })
}

fn parse_using(trimmed: &str) -> Option<Vec<String>> {
    let inner = trimmed
        .strip_prefix("using")?
        .trim_start()
        .strip_prefix('{')?
        .split('}')
        .next()?
        .trim();
    let parts: Vec<String> = inner
        .split(['/', '.'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if parts.is_empty() { None } else { Some(parts) }
}

fn parse_type_or_module(trimmed: &str) -> Option<(&'static str, DeclKind, String)> {
    let (lhs, rhs) = trimmed.split_once(":=")?;
    let rhs = rhs.trim();
    let specs = [
        ("module", "module_definition", DeclKind::Module),
        ("class", "class_definition", DeclKind::Class),
        ("struct", "struct_definition", DeclKind::Struct),
        ("interface", "interface_definition", DeclKind::Interface),
        ("enum", "enum_definition", DeclKind::Enum),
    ];
    for (kw, kind, dk) in specs {
        if strip_keyword(rhs, kw).is_some() {
            let name = leading_ident(lhs.trim())?.to_owned();
            return Some((kind, dk, name));
        }
    }
    None
}

fn parse_function_decl(trimmed: &str) -> Option<String> {
    if parse_control_keyword(trimmed).is_some()
        || strip_keyword(trimmed, "set").is_some()
        || strip_keyword(trimmed, "return").is_some()
        || strip_keyword(trimmed, "var").is_some()
    {
        return None;
    }
    let name = leading_ident(trimmed)?;
    let rest = skip_specifiers(trimmed[name.len()..].trim_start());
    if !rest.starts_with('(') {
        return None;
    }
    let after_params = skip_parens(rest)?;
    if skip_specifiers(after_params.trim_start()).starts_with(':') {
        Some(name.to_owned())
    } else {
        None
    }
}

fn parse_control_keyword(trimmed: &str) -> Option<&'static str> {
    CONTROL_KEYWORDS
        .iter()
        .find(|&&(kw, _)| strip_keyword(trimmed, kw).is_some())
        .map(|&(_, k)| k)
}

fn strip_keyword<'a>(text: &'a str, kw: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(kw)?;
    match rest.as_bytes().first() {
        None => Some(rest),
        Some(b) if !b.is_ascii_alphanumeric() && *b != b'_' => Some(rest.trim_start()),
        _ => None,
    }
}

fn skip_specifiers(mut text: &str) -> &str {
    while let Some(rest) = text.strip_prefix('<') {
        let Some(end) = rest.find('>') else { break };
        text = rest[end + 1..].trim_start();
    }
    text
}

fn skip_parens(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            in_str = !in_str;
        } else if in_str && bytes[i] == b'\\' {
            i += 1;
        } else if !in_str {
            if bytes[i] == b'(' {
                depth += 1;
            } else if bytes[i] == b')' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&text[i + 1..]);
                }
            }
        }
        i += 1;
    }
    None
}
