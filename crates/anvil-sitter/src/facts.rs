//! A Swift or C# file's facts, from its summary alone: its symbols as the project's
//! facts have them, and its syntax (`swift:*`, `cs:*`), which rules read one file at a
//! time (RFD0009).

use std::sync::Arc;

use anvil_graph::{Atoms, FactSet, FactValue};

use crate::Language;
use crate::ids::{self, base_name};
use crate::summary::{Decl, DeclKind, FileSummary, NameUse};

/// Each language's syntax relations, without its prefix.
const SYNTAX: &[&str] = &[
    "lines",
    "nesting",
    "params",
    "param",
    "returns",
    "modifier",
    "syntax",
    "call",
    "argument",
    "import",
    "inherits",
    "comment",
    "comment_word",
    "comment_code_word",
];

/// Swift's syntax relations, with their arities: a rule that reads one is checked one
/// file at a time.
pub const SWIFT: &[(&str, usize)] = &[
    ("swift:lines", 2),
    ("swift:nesting", 2),
    ("swift:params", 2),
    ("swift:param", 4),
    ("swift:returns", 2),
    ("swift:modifier", 2),
    ("swift:syntax", 4),
    ("swift:call", 4),
    ("swift:argument", 5),
    ("swift:import", 3),
    ("swift:inherits", 3),
    ("swift:comment", 5),
    ("swift:comment_word", 2),
    ("swift:comment_code_word", 2),
];

/// C#'s syntax relations, with their arities; `cs:namespace` names the namespace of each
/// type outside any.
pub const CSHARP: &[(&str, usize)] = &[
    ("cs:lines", 2),
    ("cs:nesting", 2),
    ("cs:params", 2),
    ("cs:param", 4),
    ("cs:returns", 2),
    ("cs:modifier", 2),
    ("cs:syntax", 4),
    ("cs:call", 4),
    ("cs:argument", 5),
    ("cs:import", 3),
    ("cs:inherits", 3),
    ("cs:comment", 5),
    ("cs:comment_word", 2),
    ("cs:comment_code_word", 2),
    ("cs:namespace", 2),
];

/// The core relations a file's facts have of it: its symbols, what contains each in it,
/// and where each is. What it refers to is resolved with the project's other files.
pub const OF_A_FILE: &[&str] = &["symbol", "parent", "module_of", "defined_at"];

/// The facts of the file `path` of `language` that `summary` summarizes.
#[must_use]
pub fn facts(language: Language, path: &str, summary: &FileSummary) -> FactSet {
    let ids = ids::decls(path, &summary.decls)
        .into_iter()
        .map(|id| FactValue::Str(id.into()))
        .collect();
    let mut out = Out {
        language,
        file: path.into(),
        ids,
        atoms: Atoms::default(),
        facts: FactSet::new(),
    };
    out.declarations(summary);
    out.sites(summary);
    out.comments(summary);
    out.facts
}

/// A file's facts, as they're written.
struct Out<'s> {
    language: Language,
    file: Arc<str>,
    /// Each declaration's id.
    ids: Vec<FactValue>,
    atoms: Atoms<'s>,
    facts: FactSet,
}

impl<'s> Out<'s> {
    /// The language's name of the syntax relation `name`.
    fn relation(&self, name: &str) -> &'static str {
        let all = match self.language {
            Language::Swift => SWIFT,
            Language::CSharp => CSHARP,
        };
        let at = SYNTAX
            .iter()
            .position(|n| *n == name)
            .expect("a syntax relation");
        all[at].0
    }

    fn file(&self) -> FactValue {
        FactValue::Str(Arc::clone(&self.file))
    }

    /// The symbol of what's in `decl`, or in the file outside any.
    fn scope(&self, decl: Option<u32>) -> FactValue {
        decl.map_or_else(|| self.file(), |decl| self.ids[decl as usize].clone())
    }

    fn insert(&mut self, relation: &str, row: Vec<FactValue>) {
        let relation = self.relation(relation);
        self.facts.insert(relation, row);
    }

    fn declarations(&mut self, summary: &'s FileSummary) {
        let base = base_name(&self.file).to_owned();
        let file = self.file();
        self.facts.insert(
            "symbol",
            vec![file.clone(), "file".into(), base.as_str().into()],
        );
        self.facts
            .insert("defined_at", vec![file.clone(), file.clone(), 1u32.into()]);
        for (ix, decl) in summary.decls.iter().enumerate() {
            let id = self.ids[ix].clone();
            let name = self.atoms.get(&decl.name);
            self.facts
                .insert("symbol", vec![id.clone(), decl.kind.as_str().into(), name]);
            let parent = self.scope(decl.parent);
            self.facts.insert("parent", vec![id.clone(), parent]);
            self.facts
                .insert("module_of", vec![id.clone(), file.clone()]);
            self.facts.insert(
                "defined_at",
                vec![id.clone(), file.clone(), decl.line.into()],
            );
            self.declaration(&id, decl);
        }
    }

    /// What's written of a declaration: its size, parameters, type and modifiers.
    fn declaration(&mut self, id: &FactValue, decl: &'s Decl) {
        self.insert("lines", vec![id.clone(), decl.lines.into()]);
        if !decl.kind.is_type() {
            self.insert("nesting", vec![id.clone(), decl.nesting.into()]);
        }
        if is_callable(decl.kind) {
            let count = u32::try_from(decl.params.len()).unwrap_or(u32::MAX);
            self.insert("params", vec![id.clone(), count.into()]);
            for (index, param) in (0u32..).zip(&decl.params) {
                let row = vec![
                    id.clone(),
                    index.into(),
                    self.atoms.get(&param.name),
                    self.atoms.get(&param.ty),
                ];
                self.insert("param", row);
            }
        }
        if let Some(returns) = &decl.returns {
            let row = vec![id.clone(), self.atoms.get(returns)];
            self.insert("returns", row);
        }
        for modifier in &decl.modifiers {
            let row = vec![id.clone(), self.atoms.get(modifier)];
            self.insert("modifier", row);
        }
        if self.language == Language::CSharp
            && let Some(namespace) = &decl.namespace
        {
            let row = vec![id.clone(), self.atoms.get(namespace)];
            self.facts.insert("cs:namespace", row);
        }
    }

    /// What the file's code says where a rule may care: its patterns, calls, imports and
    /// bases.
    fn sites(&mut self, summary: &'s FileSummary) {
        for site in &summary.sites {
            let row = vec![
                self.scope(site.scope),
                self.atoms.get(&site.kind),
                self.file(),
                site.line.into(),
            ];
            self.insert("syntax", row);
        }
        for call in &summary.callees {
            let row = vec![
                self.scope(call.scope),
                self.atoms.get(&call.callee),
                self.file(),
                call.line.into(),
            ];
            self.insert("call", row);
        }
        for argument in &summary.arguments {
            let row = vec![
                self.scope(argument.scope),
                self.atoms.get(&argument.callee),
                self.atoms.get(&argument.label),
                self.file(),
                argument.line.into(),
            ];
            self.insert("argument", row);
        }
        for import in &summary.imports {
            let row = vec![
                self.file(),
                import.path.join(".").as_str().into(),
                import.line.into(),
            ];
            self.insert("import", row);
        }
        for name in summary.refs.iter().filter(|r| r.kind == NameUse::Inherit) {
            let row = vec![
                self.scope(name.scope),
                name.path.join(".").as_str().into(),
                name.line.into(),
            ];
            self.insert("inherits", row);
        }
    }

    /// Each comment, its words, and those of the code it leads.
    fn comments(&mut self, summary: &'s FileSummary) {
        for (n, comment) in summary.comments.iter().enumerate() {
            let id = FactValue::Str(format!("{}~c{n}", self.file).into());
            let row = vec![
                id.clone(),
                comment.kind.as_str().into(),
                self.atoms.get(&comment.text),
                self.file(),
                comment.line.into(),
            ];
            self.insert("comment", row);
            for word in anvil_graph::words(&comment.text) {
                self.insert("comment_word", vec![id.clone(), word.as_str().into()]);
            }
            let code = comment
                .code
                .as_deref()
                .map_or_else(Vec::new, anvil_graph::code_words);
            for word in code {
                self.insert("comment_code_word", vec![id.clone(), word.as_str().into()]);
            }
        }
    }
}

/// Whether a declaration of `kind` takes parameters.
const fn is_callable(kind: DeclKind) -> bool {
    matches!(
        kind,
        DeclKind::Function | DeclKind::Method | DeclKind::Constructor | DeclKind::Delegate
    )
}
