//! A summarized file's facts, from its summary alone: its symbols as the project's facts
//! have them, and its syntax (`swift:*`, `cs:*`, `py:*`), which rules read one file at a
//! time (RFD0009).

use std::sync::Arc;

use anvil_graph::{Atoms, FactSet, FactValue};

use crate::frontend::Frontend;
use crate::ids::{self, base_name};
use crate::summary::{Decl, DeclKind, FileSummary, NameUse};

/// The syntax relations every summarized language has, without its prefix, in the order
/// [`syntax_relations!`] makes them; a language's own come after.
pub const SYNTAX: &[&str] = &[
    "lines",
    "nesting",
    "params",
    "param",
    "returns",
    "modifier",
    "syntax",
    "syntax_part",
    "syntax_in",
    "call",
    "argument",
    "import",
    "inherits",
    "comment",
    "comment_word",
    "comment_code_word",
    "comment_beside",
    "comment_run",
];

/// A language's syntax relations: those of [`SYNTAX`], named with `$prefix`, then
/// `$extra`.
#[macro_export]
macro_rules! syntax_relations {
    ($prefix:literal $(, $extra:expr)* $(,)?) => {
        &[
            $crate::facts::__Relation::new(
                concat!($prefix, ":lines"),
                &["S", "N"],
                "Declaration `S` spans `N` lines.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":nesting"),
                &["S", "D"],
                "A non-type declaration's control flow nests `D` deep (`else if` doesn't add one).",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":params"),
                &["F", "N"],
                "Function `F` has `N` parameters.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":param"),
                &["F", "Ix", "Name", "Type"],
                "`F`'s parameter `Ix` (0-based): its name and its type as written (empty if it isn't).",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":returns"),
                &["S", "Type"],
                "A function's return type, or a property's or field's type, as written.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":modifier"),
                &["S", "M"],
                "A modifier, attribute or decorator of `S`, as written: `public`, `static`, `async`, `throws`, `@MainActor`, `[Obsolete]`, `@property`.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":syntax"),
                &["Site", "S", "Kind", "File", "Line"],
                "A construct of the language, in declaration `S`: what's written, by its kind (each language's list is its `SITES`), never a verdict on it.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":syntax_part"),
                &["Site", "Role", "Node", "Text", "Children"],
                "A part of construct `Site` by its role (`type`, `name`, `body`): its node's kind in the tree, its text if on one line (else empty), and how many named nodes it holds, but comments.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":syntax_in"),
                &["Site", "Outer"],
                "Construct `Site` is written in construct `Outer`, the innermost around it: a `throw` in its `catch`.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":call"),
                &["S", "Callee", "Arguments", "File", "Line"],
                "A call in `S`, by its callee as written (`print`, `self.save`, `new User`, `.save` on an expression, `Task.Delay`), and how many arguments it's given, a trailing closure with them.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":argument"),
                &["S", "Callee", "Label", "File", "Line"],
                "A labeled or named argument of a call (or attribute) to `Callee`, on the call's line: `Task.sleep(nanoseconds:)`, `[Fact(Skip = ...)]`, `run(timeout=5)`.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":import"),
                &["File", "Path", "Line"],
                "An import, by the path it names: `import Foundation`, `using System.Text;`, `from ..models import User` (`..models.User`).",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":inherits"),
                &["S", "Name", "Line"],
                "A base type, protocol or extended type of `S`, as written.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":comment"),
                &["C", "Kind", "Text", "File", "Line"],
                "Each comment, by its kind: `line` (`//`, `#`), `block` (`/* */`) or `doc` (`///`, `/** */`, a docstring). Its text is without its delimiters, trimmed.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":comment_word"),
                &["C", "Word"],
                "The words of comment `C`'s text, lowercased, split where an identifier's case changes.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":comment_code_word"),
                &["C", "Word"],
                "The words of the first line of the code right after comment `C`, outside strings, if nothing but whitespace comes between and the code starts on a later line.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":comment_beside"),
                &["C", "Side"],
                "Something is written beside comment `C`: `before` it on its first line, or `after` it on its last. Code, or another comment.",
            ),
            $crate::facts::__Relation::new(
                concat!($prefix, ":comment_run"),
                &["C", "Next"],
                "Comment `Next` follows comment `C` with nothing but whitespace between: a paragraph of `//` lines is a run of comments.",
            ),
            $($extra,)*
        ]
    };
}

#[doc(hidden)]
pub use anvil_graph::Relation as __Relation;

/// The core relations a file's facts have of it: its symbols, what contains each in it,
/// and where each is. What it refers to is resolved with the project's other files.
pub const OF_A_FILE: &[&str] = &["symbol", "parent", "module_of", "defined_at"];

/// The facts of the file `path` of `language` that `summary` summarizes.
#[must_use]
pub fn facts<F: Frontend>(path: &str, summary: &FileSummary) -> FactSet {
    let ids = ids::decls(path, &summary.decls)
        .into_iter()
        .map(FactValue::Str)
        .collect();
    let mut out = Out {
        prefix: F::PREFIX,
        file_kind: <F::Scopes as crate::resolve::Scopes>::FILE,
        syntax: F::SYNTAX,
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
    prefix: &'static str,
    /// What a file is, as the project's facts say: [`crate::resolve::Scopes::FILE`].
    file_kind: &'static str,
    syntax: &'static [anvil_graph::Relation],
    file: Arc<str>,
    /// Each declaration's id.
    ids: Vec<FactValue>,
    atoms: Atoms<'s>,
    facts: FactSet,
}

impl<'s> Out<'s> {
    /// The language's name of the syntax relation `name`, one of [`SYNTAX`].
    fn relation(&self, name: &str) -> &'static str {
        let at = SYNTAX
            .iter()
            .position(|n| *n == name)
            .expect("a syntax relation");
        self.syntax[at].name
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
            vec![file.clone(), self.file_kind.into(), base.as_str().into()],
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
        if let Some(namespace) = &decl.namespace {
            // Only C# has namespaces: `cs:namespace`.
            let relation = self.namespaced();
            let row = vec![id.clone(), self.atoms.get(namespace)];
            self.facts.insert(relation, row);
        }
    }

    /// The language's relation of a type's namespace.
    fn namespaced(&self) -> &'static str {
        let name = format!("{}:namespace", self.prefix);
        self.syntax
            .iter()
            .find(|r| r.name == name)
            .expect("a language with namespaces has a `namespace` relation")
            .name
    }

    /// What the file's code says where a rule may care: its patterns, calls, imports and
    /// bases.
    fn sites(&mut self, summary: &'s FileSummary) {
        let file = Arc::clone(&self.file);
        let id = |n: usize| FactValue::Str(format!("{file}~s{n}").into());
        for (n, site) in summary.sites.iter().enumerate() {
            if let Some(outer) = site.outer {
                self.insert("syntax_in", vec![id(n), id(outer as usize)]);
            }
            let id = id(n);
            let row = vec![
                id.clone(),
                self.scope(site.scope),
                self.atoms.get(&site.kind),
                self.file(),
                site.line.into(),
            ];
            self.insert("syntax", row);
            for part in &site.parts {
                let row = vec![
                    id.clone(),
                    self.atoms.get(&part.role),
                    self.atoms.get(&part.node),
                    self.atoms.get(&part.text),
                    part.children.into(),
                ];
                self.insert("syntax_part", row);
            }
        }
        for call in &summary.callees {
            let row = vec![
                self.scope(call.scope),
                self.atoms.get(&call.callee),
                call.arguments.into(),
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
            let dots = ".".repeat(import.level as usize);
            let path = format!("{dots}{}", import.path.join("."));
            let row = vec![self.file(), path.as_str().into(), import.line.into()];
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

    /// Each comment, its words, where it's written, and the words of the code right
    /// after it.
    fn comments(&mut self, summary: &'s FileSummary) {
        let ids: Vec<FactValue> = (0..summary.comments.len())
            .map(|n| FactValue::Str(format!("{}~c{n}", self.file).into()))
            .collect();
        for (comment, (n, id)) in summary.comments.iter().zip(ids.iter().enumerate()) {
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
            let placement = &comment.placement;
            if placement.text_before {
                self.insert("comment_beside", vec![id.clone(), "before".into()]);
            }
            if placement.text_after {
                self.insert("comment_beside", vec![id.clone(), "after".into()]);
            }
            if placement.runs_on
                && let Some(next) = ids.get(n + 1)
            {
                self.insert("comment_run", vec![id.clone(), next.clone()]);
            }
            let code = placement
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
