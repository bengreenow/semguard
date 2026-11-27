//! A Swift or C# file's facts, from its summary alone: its symbols as the project's
//! facts have them, and its syntax (`swift:*`, `cs:*`), which rules read one file at a
//! time (RFD0009).

use std::sync::Arc;

use anvil_graph::{Atoms, FactSet, FactValue, Relation};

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

/// Swift's syntax relations: a rule that reads one is checked one file at a time.
pub const SWIFT: &[Relation] = &[
    Relation::new(
        "swift:lines",
        &["S", "N"],
        "Declaration `S` spans `N` lines.",
    ),
    Relation::new(
        "swift:nesting",
        &["S", "D"],
        "A non-type declaration's control flow nests `D` deep (`else if` doesn't add one).",
    ),
    Relation::new(
        "swift:params",
        &["F", "N"],
        "Function `F` has `N` parameters.",
    ),
    Relation::new(
        "swift:param",
        &["F", "Ix", "Name", "Type"],
        "`F`'s parameter `Ix` (0-based): its name and its type as written.",
    ),
    Relation::new(
        "swift:returns",
        &["S", "Type"],
        "A function's return type, or a property's or field's type, as written.",
    ),
    Relation::new(
        "swift:modifier",
        &["S", "M"],
        "A modifier or attribute of `S`, as written: `public`, `static`, `async`, `throws`, `@MainActor`, `[Obsolete]`, `[Fact]`.",
    ),
    Relation::new(
        "swift:syntax",
        &["S", "Kind", "File", "Line"],
        "A pattern of how Swift is written that rules name, in declaration `S`.",
    ),
    Relation::new(
        "swift:call",
        &["S", "Callee", "File", "Line"],
        "A call in `S`, by its callee as written: `print`, `self.save`, `new User`, `.save` (on an expression), `Task.Delay`.",
    ),
    Relation::new(
        "swift:argument",
        &["S", "Callee", "Label", "File", "Line"],
        "A labeled or named argument of a call (or attribute) to `Callee`, on the call's line: `Task.sleep(nanoseconds:)`, `[Fact(Skip = ...)]`.",
    ),
    Relation::new(
        "swift:import",
        &["File", "Path", "Line"],
        "`import Foundation`, `using System.Text;`.",
    ),
    Relation::new(
        "swift:inherits",
        &["S", "Name", "Line"],
        "A base type, protocol or extended type of `S`, as written.",
    ),
    Relation::new(
        "swift:comment",
        &["C", "Kind", "Text", "File", "Line"],
        "Each comment, by its kind: `line` (`//`), `block` (`/* */`) or `doc` (`///`, `/** */`). Its text is without its delimiters, trimmed.",
    ),
    Relation::new(
        "swift:comment_word",
        &["C", "Word"],
        "The words of comment `C`'s text, lowercased, split where an identifier's case changes.",
    ),
    Relation::new(
        "swift:comment_code_word",
        &["C", "Word"],
        "For a comment on lines of its own, with no other comment right above or below, the words of the first line of the code it leads, outside strings.",
    ),
];

/// C#'s syntax relations; `cs:namespace` names the namespace of each type outside any.
pub const CSHARP: &[Relation] = &[
    Relation::new("cs:lines", &["S", "N"], "Declaration `S` spans `N` lines."),
    Relation::new(
        "cs:nesting",
        &["S", "D"],
        "A non-type declaration's control flow nests `D` deep (`else if` doesn't add one).",
    ),
    Relation::new("cs:params", &["F", "N"], "Function `F` has `N` parameters."),
    Relation::new(
        "cs:param",
        &["F", "Ix", "Name", "Type"],
        "`F`'s parameter `Ix` (0-based): its name and its type as written.",
    ),
    Relation::new(
        "cs:returns",
        &["S", "Type"],
        "A function's return type, or a property's or field's type, as written.",
    ),
    Relation::new(
        "cs:modifier",
        &["S", "M"],
        "A modifier or attribute of `S`, as written: `public`, `static`, `async`, `throws`, `@MainActor`, `[Obsolete]`, `[Fact]`.",
    ),
    Relation::new(
        "cs:syntax",
        &["S", "Kind", "File", "Line"],
        "A pattern of how C# is written that rules name, in declaration `S`.",
    ),
    Relation::new(
        "cs:call",
        &["S", "Callee", "File", "Line"],
        "A call in `S`, by its callee as written: `print`, `self.save`, `new User`, `.save` (on an expression), `Task.Delay`.",
    ),
    Relation::new(
        "cs:argument",
        &["S", "Callee", "Label", "File", "Line"],
        "A labeled or named argument of a call (or attribute) to `Callee`, on the call's line: `Task.sleep(nanoseconds:)`, `[Fact(Skip = ...)]`.",
    ),
    Relation::new(
        "cs:import",
        &["File", "Path", "Line"],
        "`import Foundation`, `using System.Text;`.",
    ),
    Relation::new(
        "cs:inherits",
        &["S", "Name", "Line"],
        "A base type, protocol or extended type of `S`, as written.",
    ),
    Relation::new(
        "cs:comment",
        &["C", "Kind", "Text", "File", "Line"],
        "Each comment, by its kind: `line` (`//`), `block` (`/* */`) or `doc` (`///`, `/** */`). Its text is without its delimiters, trimmed.",
    ),
    Relation::new(
        "cs:comment_word",
        &["C", "Word"],
        "The words of comment `C`'s text, lowercased, split where an identifier's case changes.",
    ),
    Relation::new(
        "cs:comment_code_word",
        &["C", "Word"],
        "For a comment on lines of its own, with no other comment right above or below, the words of the first line of the code it leads, outside strings.",
    ),
    Relation::new(
        "cs:namespace",
        &["S", "Ns"],
        "The namespace of type `S`, written outside any other type.",
    ),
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
        all[at].name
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
