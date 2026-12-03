//! WebAssembly Text Format (`.wat`, `.wast`) for semguard: parses S-expression modules,
//! functions, imports, calls, and comments via [`semguard_lang::native`].

use semguard_graph::Relation;
use semguard_lang::ast_relations;
use semguard_lang::native::{
    AstNode, CallSite, CommentSyntax, Native, NativeLang, ParsedFile, ParsedImport, scan_comments,
    skip_string,
};
use semguard_lang::summary::DeclKind;
use semguard_lang::units::Units;

/// WebAssembly Text Format, as semguard reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Wasm;

/// WebAssembly Text Format's frontend.
pub type Frontend = Native<Wasm>;

/// WebAssembly's syntax relations: a rule that reads one is checked one file at a time.
pub const SYNTAX: &[Relation] = ast_relations!("wasm");

impl Units for Wasm {
    const UNIT: &'static str = "module";
}

impl NativeLang for Wasm {
    const NAME: &'static str = "wasm";
    const PREFIX: &'static str = "wasm";
    const EXTENSIONS: &'static [&'static str] = &["wat", "wast"];
    const SKIPPED: &'static [&'static str] = &["target", "build", "dist", "node_modules", ".git"];
    const SYNTAX: &'static [Relation] = SYNTAX;
    const VERSION: u32 = 1;

    fn parse(text: &str) -> ParsedFile {
        parse_wasm(text)
    }
}

struct Token {
    text: String,
    line: u32,
}

struct WasmState {
    nodes: Vec<AstNode>,
    imports: Vec<ParsedImport>,
    stack: Vec<usize>,
    next_id: u32,
    anon_func: u32,
}

impl WasmState {
    fn open_sexpr(&mut self, tokens: &[Token], i: usize) -> usize {
        let tok = &tokens[i];
        let head = tokens
            .get(i + 1)
            .filter(|t| t.text != "(" && t.text != ")")
            .map_or_default(|t| t.text.clone());
        let parent = self.stack.last().map_or(1, |&idx| self.nodes[idx].id);
        let id = self.next_id;
        self.next_id += 1;
        let (name, decl_kind) = if head == "func" {
            let func_name = tokens
                .get(i + 2)
                .filter(|t| t.text.starts_with('$'))
                .map_or_else(
                    || {
                        let n = self.anon_func;
                        self.anon_func += 1;
                        format!("func_{n}")
                    },
                    |t| t.text.clone(),
                );
            (Some(func_name), Some(DeclKind::Function))
        } else {
            (None, None)
        };
        if head == "import"
            && let Some(mod_tok) = tokens.get(i + 2)
        {
            let module = mod_tok.text.trim_matches('"');
            if !module.is_empty() {
                self.imports.push(ParsedImport {
                    path: vec![module.to_owned()],
                    line: tok.line,
                });
            }
        }
        let node_idx = self.nodes.len();
        self.nodes.push(AstNode {
            id,
            parent,
            kind_name: if head.is_empty() {
                "list".to_owned()
            } else {
                head.clone()
            },
            field: "item",
            name,
            decl_kind,
            line: tok.line,
            end_line: tok.line,
            text: head.clone(),
            calls: Vec::new(),
        });
        self.stack.push(node_idx);
        if head.is_empty() { 1 } else { 2 }
    }

    fn push_instr(&mut self, tokens: &[Token], i: usize, owner_idx: usize) {
        let tok = &tokens[i];
        let parent = self.nodes[owner_idx].id;
        let id = self.next_id;
        self.next_id += 1;
        if tok.text == "call"
            && let Some(callee) = tokens.get(i + 1).filter(|t| t.text.starts_with('$'))
        {
            self.nodes[owner_idx].calls.push(CallSite {
                callee: callee.text.clone(),
                args: None,
                line: tok.line,
            });
        }
        self.nodes.push(AstNode {
            id,
            parent,
            kind_name: tok.text.clone(),
            field: "item",
            name: None,
            decl_kind: None,
            line: tok.line,
            end_line: tok.line,
            text: tok.text.clone(),
            calls: Vec::new(),
        });
    }
}

fn parse_wasm(text: &str) -> ParsedFile {
    let scanned = scan_comments(
        text,
        CommentSyntax {
            line: &[";;"],
            block: Some(("(;", ";)")),
            nested_block: true,
            single_quoted_strings: false,
        },
    );
    let total_lines = u32::try_from(text.lines().count().max(1)).unwrap_or(u32::MAX);
    let tokens = tokenize(&scanned.stripped);
    let mut state = WasmState {
        nodes: Vec::new(),
        imports: Vec::new(),
        stack: Vec::new(),
        next_id: 2,
        anon_func: 0,
    };
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        if tok.text == "(" {
            i += state.open_sexpr(&tokens, i);
            continue;
        } else if tok.text == ")" {
            if let Some(idx) = state.stack.pop() {
                state.nodes[idx].end_line = tok.line;
            }
        } else if let Some(&idx) = state.stack.last()
            && matches!(
                tok.text.as_str(),
                "unreachable" | "nop" | "call" | "call_indirect" | "memory.grow"
            )
        {
            state.push_instr(&tokens, i, idx);
        }
        i += 1;
    }
    for idx in state.stack {
        state.nodes[idx].end_line = total_lines;
    }
    ParsedFile {
        total_lines,
        nodes: state.nodes,
        comments: scanned.comments,
        imports: state.imports,
    }
}

fn tokenize(text: &str) -> Vec<Token> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut line = 1u32;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\n' {
            line += 1;
            i += 1;
        } else if b.is_ascii_whitespace() {
            i += 1;
        } else if b == b'(' || b == b')' {
            out.push(Token {
                text: (b as char).to_string(),
                line,
            });
            i += 1;
        } else if b == b'"' {
            let end = skip_string(bytes, i, b'"');
            out.push(Token {
                text: text[i..end].to_owned(),
                line,
            });
            i = end;
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'('
                && bytes[i] != b')'
            {
                i += 1;
            }
            out.push(Token {
                text: text[start..i].to_owned(),
                line,
            });
        }
    }
    out
}
