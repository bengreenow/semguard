//! A summarized file's facts, from its summary alone: its symbols as the project's facts
//! have them, and its syntax (`swift:*`, `cs:*`, `py:*`), which rules read one file at a
//! time (RFD0009).

use std::sync::Arc;

use semguard_graph::{Atoms, FactSet, FactValue};

use crate::frontend::Frontend;
use crate::ids::{self, base_name};
use crate::summary::{Decl, DeclKind, FileSummary, NameUse};

#[doc(hidden)]
pub use semguard_graph::Relation as __Relation;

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
    out.summary_facts(summary);
    out.comments(summary);
    out.facts
}

/// A file's facts, as they're written.
struct Out<'s> {
    prefix: &'static str,
    /// What a file is, as the project's facts say: [`crate::resolve::Scopes::FILE`].
    file_kind: &'static str,
    syntax: &'static [semguard_graph::Relation],
    file: Arc<str>,
    /// Each declaration's id.
    ids: Vec<FactValue>,
    atoms: Atoms<'s>,
    facts: FactSet,
}

impl<'s> Out<'s> {
    /// The language's name of the syntax relation `name`.
    fn relation(&self, name: &str) -> &'static str {
        self.syntax
            .iter()
            .find(|r| {
                r.name
                    .strip_prefix(self.prefix)
                    .and_then(|s| s.strip_prefix(':'))
                    == Some(name)
            })
            .expect("a syntax relation")
            .name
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

    /// What the file's code says in its summary: calls, labeled arguments, imports and
    /// bases.
    fn summary_facts(&mut self, summary: &'s FileSummary) {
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
            for word in semguard_graph::words(&comment.text) {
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
                .map_or_else(Vec::new, semguard_graph::code_words);
            for word in code {
                self.insert("comment_code_word", vec![id.clone(), word.as_str().into()]);
            }
        }
    }
}

/// Whether a declaration of `kind` takes parameters.
pub(crate) const fn is_callable(kind: DeclKind) -> bool {
    matches!(
        kind,
        DeclKind::Function | DeclKind::Method | DeclKind::Constructor | DeclKind::Delegate
    )
}
