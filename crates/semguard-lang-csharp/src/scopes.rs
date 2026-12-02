//! How C# looks names up: among the members of the types a name is written in (with
//! those another `partial` part declares), then in its namespace and those enclosing
//! it, then those its file's `using`s name (an alias is its target, a `using static`
//! type's members are in scope).

use rustc_hash::{FxHashMap, FxHashSet};
use semguard_graph::SymbolIx;
use semguard_lang::Unit;
use semguard_lang::resolve::{FamilyIx, File, Here, Index, Named, Scopes, Start};
use semguard_lang::summary::{Decl, FileSummary};

/// A type's full name: what makes each `partial` part of it one type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key(String);

/// What C#'s names are looked up in.
#[derive(Default)]
pub struct CSharpScopes {
    /// Each namespace's types outside any, by name (`""` is the global namespace).
    types: FxHashMap<String, FxHashMap<String, FamilyIx>>,
    /// The namespaces in each namespace a type is declared in, or that enclose one:
    /// `App` has `Models` if `App.Models` is one.
    namespaces: FxHashMap<String, FxHashSet<String>>,
}

/// What a file's `using`s bring into scope.
#[derive(Default)]
pub struct Imports {
    /// The namespaces `using`d.
    namespaces: Vec<String>,
    /// `using Alias = Some.Path;`.
    aliases: FxHashMap<String, Vec<String>>,
    /// The project's types a `using static` names.
    statics: Vec<FamilyIx>,
}

impl CSharpScopes {
    fn is_namespace(&self, outer: &str, name: &str) -> bool {
        self.namespaces
            .get(outer)
            .is_some_and(|children| children.contains(name))
    }

    /// The type `path`'s first names name in the namespace `namespace`: a type in it, or
    /// in a namespace in it (`Models.User` in `App`).
    fn qualified(&self, index: &Index<Key>, namespace: &str, path: &[String]) -> Option<Start> {
        let types = self.types.get(namespace);
        if let Some(start) = index.start(types.and_then(|types| types.get(&path[0])).copied(), 1) {
            return Some(start);
        }
        if path.len() < 2 || !self.is_namespace(namespace, &path[0]) {
            return None;
        }
        let mut inner = if namespace.is_empty() {
            path[0].clone()
        } else {
            format!("{namespace}.{}", path[0])
        };
        for (at, segment) in path.iter().enumerate().skip(1) {
            let types = self.types.get(&inner);
            if let Some(start) =
                index.start(types.and_then(|types| types.get(segment)).copied(), at + 1)
            {
                return Some(start);
            }
            if !self.is_namespace(&inner, segment) {
                return None;
            }
            inner.push('.');
            inner.push_str(segment);
        }
        None
    }
}

impl Scopes for CSharpScopes {
    type Key = Key;
    type Imports = Imports;
    const UNIT: &'static str = "project";

    fn new(_units: &[Unit]) -> Self {
        Self::default()
    }

    fn key(&self, _file: &File<'_>, decl: &Decl, outer: Option<&Key>) -> Key {
        Key(match (outer, &decl.namespace) {
            (Some(Key(outer)), _) => format!("{outer}.{}", decl.name),
            (None, Some(namespace)) => format!("{namespace}.{}", decl.name),
            (None, None) => decl.name.clone(),
        })
    }

    fn top_level(
        &mut self,
        _index: &mut Index<Key>,
        _file: &File<'_>,
        decl: &Decl,
        family: Option<FamilyIx>,
        _symbol: SymbolIx,
    ) {
        let Some(family) = family else {
            return;
        };
        let namespace = decl.namespace.as_deref().unwrap_or_default();
        let mut inner = namespace;
        while !inner.is_empty() {
            let (outer, last) = inner.rsplit_once('.').unwrap_or(("", inner));
            let children = self.namespaces.entry(outer.to_owned()).or_default();
            children.insert(last.to_owned());
            inner = outer;
        }
        let types = self.types.entry(namespace.to_owned()).or_default();
        types.entry(decl.name.clone()).or_insert(family);
    }

    fn imports(&self, index: &Index<Key>, file: &File<'_>) -> Imports {
        let mut imports = Imports::default();
        for import in &file.summary.imports {
            let joined = import.path.join(".");
            if let Some(alias) = &import.alias {
                imports.aliases.insert(alias.clone(), import.path.clone());
            } else if import.is_static {
                imports.statics.extend(index.find(&Key(joined)));
            } else {
                imports.namespaces.push(joined);
            }
        }
        imports
    }

    fn alias<'i>(&self, imports: &'i Imports, first: &str) -> Option<&'i [String]> {
        imports.aliases.get(first).map(Vec::as_slice)
    }

    fn top(
        &self,
        index: &Index<Key>,
        here: &Here<'_>,
        imports: &Imports,
        named: Named<'_>,
    ) -> Option<Start> {
        let path = match named {
            Named::Aliased(path) => return self.qualified(index, "", path),
            Named::Written(path) => path,
        };
        let summary = here.file.summary;
        let namespace = here
            .scope
            .and_then(|decl| top_namespace(summary, decl))
            .or_else(|| file_namespace(summary))
            .unwrap_or_default();
        let mut enclosing = Some(namespace);
        while let Some(current) = enclosing {
            if let Some(start) = self.qualified(index, current, path) {
                return Some(start);
            }
            enclosing =
                (!current.is_empty()).then(|| current.rfind('.').map_or("", |dot| &current[..dot]));
        }
        for namespace in &imports.namespaces {
            if let Some(start) = self.qualified(index, namespace, path) {
                return Some(start);
            }
        }
        imports.statics.iter().find_map(|&family| {
            let member = index.member(family, &path[0])?;
            Some(Start::Symbol {
                symbol: member,
                at: 1,
            })
        })
    }
}

/// The namespace of the type outside any that `decl` is in.
fn top_namespace(summary: &FileSummary, decl: u32) -> Option<&str> {
    let mut decl = decl;
    while let Some(parent) = summary.decls[decl as usize].parent {
        decl = parent;
    }
    summary.decls[decl as usize].namespace.as_deref()
}

/// A file's namespace, for code outside its types: its first type's.
fn file_namespace(summary: &FileSummary) -> Option<&str> {
    summary
        .decls
        .iter()
        .find_map(|decl| decl.namespace.as_deref())
}
