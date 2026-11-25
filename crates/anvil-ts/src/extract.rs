//! One file's facts, from its text alone (and where its imports resolve): its
//! declarations, what they refer to, what it imports and exports.

use std::sync::Arc;

use anvil_graph::{FactSet, FactValue};
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_ast::ast::{ExportDefaultDeclarationKind, Expression, JSXElementName, PropertyKey};
use oxc_parser::Parser;
use oxc_semantic::{AstNodes, Scoping, SemanticBuilder};
use oxc_span::{GetSpan, SourceType, Span};
use oxc_syntax::module_record::{
    ExportEntry, ExportExportName, ExportImportName, ExportLocalName, ImportImportName,
    ModuleRecord,
};
use oxc_syntax::node::NodeId;
use oxc_syntax::symbol::{SymbolFlags, SymbolId};
use rustc_hash::FxHashMap;

use crate::id;
use crate::lint::{Lint, parse_options};
use crate::resolve::{Imports, Target};

/// One declaration of the file.
struct Declaration {
    id: String,
    /// The declaration it's written in, if not the file.
    parent: Option<usize>,
}

/// What a reference names.
#[derive(Clone)]
enum To {
    /// A symbol of the project: a declaration, a file, or an export of a file.
    Project(String),
    /// Something outside it: an export of a package, or a global.
    Outside(String),
}

/// What a local name was imported as.
struct Imported {
    target: Target,
    name: ImportName,
}

#[derive(Clone)]
enum ImportName {
    Named(String),
    Default,
    Namespace,
}

impl ImportName {
    fn as_str(&self) -> &str {
        match self {
            Self::Named(name) => name,
            Self::Default => "default",
            Self::Namespace => "*",
        }
    }
}

/// The facts of the project file at `path` (from the root, with `/`), whose text is
/// `text`.
///
/// With `lint`, what oxlint finds in it too (`ts:lint`), if it parses without an error, as
/// oxlint lints only such files.
pub fn extract(imports: &Imports, linter: Option<&Lint>, path: &str, text: &str) -> FactSet {
    let mut out = Out::new(path, text);
    out.file();
    let source_type = SourceType::from_path(path).unwrap_or_default();
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, source_type)
        .with_options(parse_options())
        .parse();
    for error in parsed.diagnostics.errors() {
        let at = error
            .labels
            .as_ref()
            .first()
            .map_or(0, oxc_span::LabeledSpan::offset);
        let line = out.line_of(at);
        out.row(
            "ts:parse_error",
            vec![
                out.path(),
                line.into(),
                FactValue::from(error.message.as_ref()),
            ],
        );
    }
    if parsed.fatal_error {
        return out.finish();
    }
    let linted = linter.filter(|_| parsed.diagnostics.is_empty());
    // The linter needs a control flow graph, and more; extraction, only the nodes.
    let builder = match linted {
        Some(_) => SemanticBuilder::new_linter().with_check_syntax_error(false),
        None => SemanticBuilder::new().with_build_nodes(true),
    };
    let mut semantic = builder.build(&parsed.program).semantic;
    let mut file = File {
        out,
        imports,
        scoping: semantic.scoping(),
        nodes: semantic.nodes(),
        declarations: Vec::new(),
        by_id: FxHashMap::default(),
        by_node: FxHashMap::default(),
        by_symbol: FxHashMap::default(),
        imported: FxHashMap::default(),
        resolved: FxHashMap::default(),
    };
    file.declarations();
    file.members();
    file.imports(&parsed.module_record);
    file.exports(&parsed.module_record);
    file.references();
    file.method_calls();
    let File { mut out, .. } = file;
    if let Some(lint) = linted {
        semantic.set_irregular_whitespaces(parsed.irregular_whitespaces);
        for (at, rule) in lint.run(path, semantic, &parsed.module_record, &allocator) {
            let at_line = out.line_of(at);
            let rule = out.str(&rule);
            out.row("ts:lint", vec![out.path(), at_line.into(), rule]);
        }
    }
    out.finish()
}

/// The facts being written, interned.
struct Out {
    path: Arc<str>,
    lines: Vec<u32>,
    strings: FxHashMap<String, Arc<str>>,
    facts: FactSet,
    deps: rustc_hash::FxHashSet<(String, String, String)>,
}

impl Out {
    fn new(path: &str, text: &str) -> Self {
        let lines = std::iter::once(0)
            .chain(
                text.match_indices('\n')
                    .map(|(at, _)| u32::try_from(at + 1).unwrap_or(u32::MAX)),
            )
            .collect();
        Self {
            path: Arc::from(path),
            lines,
            strings: FxHashMap::default(),
            facts: FactSet::new(),
            deps: rustc_hash::FxHashSet::default(),
        }
    }

    fn path(&self) -> FactValue {
        FactValue::Str(Arc::clone(&self.path))
    }

    fn str(&mut self, text: &str) -> FactValue {
        if let Some(interned) = self.strings.get(text) {
            return FactValue::Str(Arc::clone(interned));
        }
        let interned: Arc<str> = Arc::from(text);
        self.strings.insert(text.to_owned(), Arc::clone(&interned));
        FactValue::Str(interned)
    }

    /// The 1-based line of a byte offset.
    fn line_of(&self, offset: u32) -> u32 {
        let index = self.lines.partition_point(|&start| start <= offset);
        u32::try_from(index).unwrap_or(u32::MAX)
    }

    fn row(&mut self, relation: &'static str, tuple: Vec<FactValue>) {
        self.facts.insert(relation, tuple);
    }

    /// The file's own facts: it's a module in its directory.
    fn file(&mut self) {
        let path = Arc::clone(&self.path);
        let file = self.path();
        let name = self.str(id::base_name(&path));
        self.row("symbol", vec![file.clone(), "module".into(), name]);
        let directory = self.str(id::parent_directory(&path));
        self.row("parent", vec![file.clone(), directory]);
        self.row("defined_at", vec![file.clone(), file.clone(), 1u32.into()]);
        self.row("within", vec![file.clone(), file.clone()]);
        for directory in id::directories(&path) {
            let directory = self.str(directory);
            self.row("within", vec![file.clone(), directory]);
        }
    }

    /// A symbol written in the file, under `parent` (a declaration of it or the file).
    fn symbol(&mut self, symbol: &str, kind: &str, name: &str, parent: &str, line: u32) {
        let path = Arc::clone(&self.path);
        let s = self.str(symbol);
        let kind = self.str(kind);
        let name = self.str(name);
        let parent_value = self.str(parent);
        self.row("symbol", vec![s.clone(), kind, name]);
        self.row("parent", vec![s.clone(), parent_value]);
        self.row("module_of", vec![s.clone(), self.path()]);
        self.row("defined_at", vec![s.clone(), self.path(), line.into()]);
        for ancestor in id::chain(symbol).into_iter().rev() {
            let ancestor = self.str(ancestor);
            self.row("within", vec![s.clone(), ancestor]);
        }
        debug_assert!(symbol.starts_with(&*path));
    }

    /// A reference from `from` (a symbol of the file) to `to`, and the edge it lifts to.
    fn reference(&mut self, from: &str, to: &To, kind: &str, line: u32) {
        let target = match to {
            To::Project(target) | To::Outside(target) => target,
        };
        if from == target {
            return;
        }
        let from_value = self.str(from);
        let to_value = self.str(target);
        let kind_value = self.str(kind);
        self.row(
            "ref",
            vec![from_value, to_value, kind_value, self.path(), line.into()],
        );
        if let To::Project(target) = to {
            let (from_chain, to_chain) = (id::chain(from), id::chain(target));
            if let Some((parent, a, b)) = id::lift(&from_chain, &to_chain) {
                self.deps
                    .insert((parent.to_owned(), a.to_owned(), b.to_owned()));
            }
        }
    }

    /// The file's facts, each once.
    fn finish(mut self) -> FactSet {
        let mut deps: Vec<_> = std::mem::take(&mut self.deps).into_iter().collect();
        deps.sort_unstable();
        for (parent, from, to) in deps {
            let tuple = vec![self.str(&parent), self.str(&from), self.str(&to)];
            self.row("dep", tuple);
        }
        self.facts.dedup();
        self.facts
    }
}

/// A file being read: its semantic model and what was found so far.
struct File<'s, 'a> {
    out: Out,
    imports: &'s Imports,
    scoping: &'s Scoping,
    nodes: &'s AstNodes<'a>,
    declarations: Vec<Declaration>,
    /// Declarations by name: an overload declares again what's declared.
    by_id: FxHashMap<String, usize>,
    /// Declarations by the node that declares them.
    by_node: FxHashMap<NodeId, usize>,
    by_symbol: FxHashMap<SymbolId, usize>,
    /// Imports by local name.
    imported: FxHashMap<String, Imported>,
    /// Each specifier's target, resolved once.
    resolved: FxHashMap<String, Target>,
}

impl File<'_, '_> {
    fn path(&self) -> String {
        self.out.path.to_string()
    }

    fn line(&self, span: Span) -> u32 {
        self.out.line_of(span.start)
    }

    fn declare(
        &mut self,
        name: &str,
        kind: &str,
        node: NodeId,
        parent: Option<usize>,
        span: Span,
    ) -> usize {
        let id = match parent {
            Some(parent) => format!("{}.{name}", self.declarations[parent].id),
            None => id::declaration(&self.path(), name),
        };
        if let Some(&declared) = self.by_id.get(&id) {
            self.by_node.entry(node).or_insert(declared);
            return declared;
        }
        let container = parent.map_or_else(|| self.path(), |p| self.declarations[p].id.clone());
        let line = self.line(span);
        self.out.symbol(&id, kind, name, &container, line);
        let index = self.declarations.len();
        self.by_id.insert(id.clone(), index);
        self.declarations.push(Declaration { id, parent });
        self.by_node.entry(node).or_insert(index);
        index
    }

    /// The file's top-level declarations, and an anonymous default export.
    fn declarations(&mut self) {
        let root = self.scoping.root_scope_id();
        let mut symbols: Vec<SymbolId> = self
            .scoping
            .symbol_ids()
            .filter(|&symbol| self.scoping.symbol_scope_id(symbol) == root)
            .collect();
        symbols.sort_by_key(|&symbol| self.scoping.symbol_span(symbol).start);
        for symbol in symbols {
            let node = self.scoping.symbol_declaration(symbol);
            let Some(kind) = kind_of(self.scoping.symbol_flags(symbol), self.nodes.kind(node))
            else {
                continue;
            };
            let name = self.scoping.symbol_name(symbol).to_owned();
            let span = self.scoping.symbol_span(symbol);
            let index = self.declare(&name, kind, node, None, span);
            self.by_symbol.insert(symbol, index);
        }
        for node in self.nodes.iter() {
            let AstKind::ExportDefaultDeclaration(export) = node.kind() else {
                continue;
            };
            let (kind, inner) = match &export.declaration {
                ExportDefaultDeclarationKind::FunctionDeclaration(f) if f.id.is_none() => {
                    ("function", f.node_id())
                }
                ExportDefaultDeclarationKind::ClassDeclaration(c) if c.id.is_none() => {
                    ("class", c.node_id())
                }
                _ => continue,
            };
            let index = self.declare("default", kind, inner, None, export.span);
            self.by_node.insert(node.id(), index);
        }
    }

    /// The members of the file's classes.
    fn members(&mut self) {
        let mut found = Vec::new();
        for node in self.nodes.iter() {
            let (key, kind, span) = match node.kind() {
                AstKind::MethodDefinition(method) => (&method.key, "method", method.span),
                AstKind::PropertyDefinition(property) => {
                    let kind = match &property.value {
                        Some(
                            Expression::ArrowFunctionExpression(_)
                            | Expression::FunctionExpression(_),
                        ) => "method",
                        _ => "field",
                    };
                    (&property.key, kind, property.span)
                }
                AstKind::AccessorProperty(property) => (&property.key, "field", property.span),
                _ => continue,
            };
            let Some(name) = member_name(key) else {
                continue;
            };
            // A member's parent is its class's body, whose parent is the class.
            let class = self.nodes.parent_id(self.nodes.parent_id(node.id()));
            if let Some(&class) = self.by_node.get(&class) {
                found.push((name, kind, node.id(), class, span));
            }
        }
        for (name, kind, node, class, span) in found {
            self.declare(&name, kind, node, Some(class), span);
        }
    }

    fn resolve(&mut self, specifier: &str) -> Target {
        if let Some(target) = self.resolved.get(specifier) {
            return target.clone();
        }
        let target = self.imports.resolve(&self.path(), specifier);
        let (file, spec, to) = (
            self.out.path(),
            self.out.str(specifier),
            self.out.str(target.id()),
        );
        self.out
            .row("ts:resolved", vec![file.clone(), spec.clone(), to]);
        if let Target::Unresolved(_) = target {
            self.out.row("ts:unresolved", vec![file, spec]);
        }
        self.resolved.insert(specifier.to_owned(), target.clone());
        target
    }

    /// The file's imports, each a reference from the file to what it imports.
    fn imports(&mut self, record: &ModuleRecord<'_>) {
        let path = self.path();
        for entry in &record.import_entries {
            let target = self.resolve(entry.module_request.name.as_str());
            let name = match &entry.import_name {
                ImportImportName::Name(name) => ImportName::Named(name.name.to_string()),
                ImportImportName::Default(_) => ImportName::Default,
                ImportImportName::NamespaceObject => ImportName::Namespace,
            };
            let local = entry.local_name.name.to_string();
            let row = vec![
                self.out.path(),
                self.out.str(&local),
                self.out.str(target.id()),
                self.out.str(name.as_str()),
            ];
            self.out.row("ts:import", row);
            let to = imported(&target, &name);
            let kind = if entry.is_type { "type" } else { "use" };
            let line = self.line(entry.statement_span);
            self.out.reference(&path, &to, kind, line);
            self.imported.insert(local, Imported { target, name });
        }
        // `import "./polyfill"`, and `import("./page")` with a string.
        let mut bare: Vec<(String, Span)> = record
            .requested_modules
            .iter()
            .filter(|(specifier, requests)| {
                requests.iter().any(|r| r.is_import)
                    && !record
                        .import_entries
                        .iter()
                        .any(|e| e.module_request.name.as_str() == specifier.as_str())
            })
            .filter_map(|(specifier, requests)| {
                let request = requests.iter().find(|r| r.is_import)?;
                Some((specifier.to_string(), request.statement_span))
            })
            .collect();
        let text = self.nodes.program().source_text;
        for import in &record.dynamic_imports {
            let written = import.module_request.source_text(text);
            if let Some(specifier) = string_literal(written) {
                bare.push((specifier.to_owned(), import.span));
            }
        }
        bare.sort_by_key(|(_, span)| span.start);
        for (specifier, span) in bare {
            let target = self.resolve(&specifier);
            let row = vec![
                self.out.path(),
                self.out.str(""),
                self.out.str(target.id()),
                self.out.str("*"),
            ];
            self.out.row("ts:import", row);
            let line = self.line(span);
            self.out.reference(
                &path,
                &imported(&target, &ImportName::Namespace),
                "use",
                line,
            );
        }
    }

    /// The file's exports and re-exports. An export under another name than its
    /// declaration's is a symbol of its own, referring to what it exports, so another
    /// file importing it names something that exists.
    fn exports(&mut self, record: &ModuleRecord<'_>) {
        for entry in &record.local_export_entries {
            self.local_export(entry);
        }
        for entry in &record.indirect_export_entries {
            self.reexport(entry);
        }
        for entry in &record.star_export_entries {
            self.star_export(entry);
        }
    }

    /// `export function f`, `export { a as b }`, `export default <expression>`.
    fn local_export(&mut self, entry: &ExportEntry<'_>) {
        let path = self.path();
        let Some(name) = export_name(&entry.export_name) else {
            return;
        };
        let local = match &entry.local_name {
            ExportLocalName::Name(local) | ExportLocalName::Default(local) => {
                local.name.to_string()
            }
            ExportLocalName::Null => name.clone(),
        };
        let declared = |wanted: &str| {
            let id = id::declaration(&path, wanted);
            self.declarations
                .iter()
                .find(|d| d.parent.is_none() && d.id == id)
                .map(|d| d.id.clone())
        };
        let exported = declared(&local).or_else(|| declared(&name));
        let alias = id::declaration(&path, &name);
        let line = self.line(entry.span);
        let target = if let Some(declared) = exported {
            declared
        } else {
            // `export default <expression>`: the expression is the export.
            self.out.symbol(&alias, "value", &name, &path, line);
            alias.clone()
        };
        let row = vec![self.out.path(), self.out.str(&name), self.out.str(&target)];
        self.out.row("ts:export", row);
        if target != alias {
            self.out.symbol(&alias, "export", &name, &path, line);
            self.out
                .reference(&alias, &To::Project(target), "use", line);
        }
    }

    /// `export { a as b } from "./m"`, `export * as ns from "./m"`.
    fn reexport(&mut self, entry: &ExportEntry<'_>) {
        let path = self.path();
        let (Some(request), Some(name)) = (&entry.module_request, export_name(&entry.export_name))
        else {
            return;
        };
        let imported_name = match &entry.import_name {
            ExportImportName::Name(imported) => ImportName::Named(imported.name.to_string()),
            ExportImportName::All | ExportImportName::AllButDefault => ImportName::Namespace,
            ExportImportName::Null => return,
        };
        let target = self.resolve(request.name.as_str());
        let row = vec![
            self.out.path(),
            self.out.str(&name),
            self.out.str(target.id()),
            self.out.str(imported_name.as_str()),
        ];
        self.out.row("ts:reexport", row);
        let alias = id::declaration(&path, &name);
        let line = self.line(entry.span);
        self.out.symbol(&alias, "export", &name, &path, line);
        self.out
            .reference(&alias, &imported(&target, &imported_name), "use", line);
    }

    /// `export * from "./m"`.
    fn star_export(&mut self, entry: &ExportEntry<'_>) {
        let path = self.path();
        let Some(request) = &entry.module_request else {
            return;
        };
        let target = self.resolve(request.name.as_str());
        let row = vec![
            self.out.path(),
            self.out.str("*"),
            self.out.str(target.id()),
            self.out.str("*"),
        ];
        self.out.row("ts:reexport", row);
        let line = self.line(entry.span);
        self.out.reference(
            &path,
            &imported(&target, &ImportName::Namespace),
            "use",
            line,
        );
    }

    /// The symbol a node is written in: the innermost declaration around it, or the file.
    fn enclosing(&self, node: NodeId) -> String {
        self.nodes
            .ancestor_ids(node)
            .find_map(|ancestor| self.by_node.get(&ancestor))
            .map_or_else(|| self.path(), |&index| self.declarations[index].id.clone())
    }

    /// Every name used in the file that resolves to a declaration of it, an import, or a
    /// global.
    fn references(&mut self) {
        let mut found = Vec::new();
        for node in self.nodes.iter() {
            let AstKind::IdentifierReference(identifier) = node.kind() else {
                continue;
            };
            let Some(reference) = identifier.reference_id.get() else {
                continue;
            };
            let reference = self.scoping.get_reference(reference);
            let name = identifier.name.as_str();
            let to = match reference.symbol_id() {
                Some(symbol) => {
                    if let Some(&index) = self.by_symbol.get(&symbol) {
                        To::Project(self.declarations[index].id.clone())
                    } else if let Some(import) = self.imported.get(name) {
                        match (&import.name, self.member_of(node.id(), identifier.span)) {
                            (ImportName::Namespace, Some(member)) => {
                                imported(&import.target, &ImportName::Named(member))
                            }
                            (name, _) => imported(&import.target, name),
                        }
                    } else {
                        // A parameter or a local variable.
                        continue;
                    }
                }
                None => To::Outside(name.to_owned()),
            };
            let kind = if reference.is_type() {
                "type"
            } else {
                self.use_of(node.id(), identifier.span)
            };
            found.push((
                self.enclosing(node.id()),
                to,
                kind,
                self.line(identifier.span),
            ));
        }
        for (from, to, kind, line) in found {
            self.out.reference(&from, &to, kind, line);
        }
    }

    /// `x` in `x.member`: the member's name.
    fn member_of(&self, node: NodeId, span: Span) -> Option<String> {
        match self.nodes.parent_kind(node) {
            AstKind::StaticMemberExpression(member) if member.object.span() == span => {
                Some(member.property.name.to_string())
            }
            _ => None,
        }
    }

    /// How a value is used: called (or constructed, or rendered), or otherwise.
    fn use_of(&self, node: NodeId, span: Span) -> &'static str {
        match self.nodes.parent_kind(node) {
            AstKind::CallExpression(call) if call.callee.span() == span => "call",
            AstKind::NewExpression(new) if new.callee.span() == span => "call",
            AstKind::JSXOpeningElement(element)
                if matches!(&element.name, JSXElementName::IdentifierReference(_)) =>
            {
                "call"
            }
            _ => "value",
        }
    }

    /// Every `x.name(...)` call, by the method's name.
    fn method_calls(&mut self) {
        let mut found = Vec::new();
        for node in self.nodes.iter() {
            let AstKind::CallExpression(call) = node.kind() else {
                continue;
            };
            let Expression::StaticMemberExpression(member) = &call.callee else {
                continue;
            };
            found.push((
                self.enclosing(node.id()),
                member.property.name.to_string(),
                self.line(member.property.span),
            ));
        }
        for (from, name, line) in found {
            let row = vec![
                self.out.str(&from),
                self.out.str(&name),
                self.out.path(),
                line.into(),
            ];
            self.out.row("ts:method_call", row);
        }
    }
}

/// The name an entry exports under, if any.
fn export_name(name: &ExportExportName<'_>) -> Option<String> {
    match name {
        ExportExportName::Name(name) => Some(name.name.to_string()),
        ExportExportName::Default(_) => Some("default".to_owned()),
        ExportExportName::Null => None,
    }
}

/// What an import of `name` from `target` refers to.
fn imported(target: &Target, name: &ImportName) -> To {
    let module = target.id();
    let id = match name {
        ImportName::Namespace => module.to_owned(),
        ImportName::Default => id::declaration(module, "default"),
        ImportName::Named(name) => id::declaration(module, name),
    };
    match target {
        Target::Project(_) => To::Project(id),
        Target::External(_) | Target::Unresolved(_) => To::Outside(id),
    }
}

/// A declaration's kind, if it's one anvil names.
fn kind_of(flags: SymbolFlags, node: AstKind<'_>) -> Option<&'static str> {
    if flags.intersects(SymbolFlags::Import | SymbolFlags::TypeImport) {
        return None;
    }
    if flags.contains(SymbolFlags::Class) {
        Some("class")
    } else if flags.contains(SymbolFlags::Function) {
        Some("function")
    } else if flags.contains(SymbolFlags::Interface) {
        Some("interface")
    } else if flags.contains(SymbolFlags::TypeAlias) {
        Some("type")
    } else if flags.intersects(SymbolFlags::Enum) {
        Some("enum")
    } else if flags.intersects(SymbolFlags::Namespace) {
        Some("namespace")
    } else if flags.intersects(SymbolFlags::Variable) {
        match node {
            AstKind::VariableDeclarator(declarator) => match &declarator.init {
                Some(
                    Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_),
                ) => Some("function"),
                _ => Some("variable"),
            },
            _ => Some("variable"),
        }
    } else {
        None
    }
}

fn member_name(key: &PropertyKey<'_>) -> Option<String> {
    match key {
        PropertyKey::PrivateIdentifier(private) => Some(format!("#{}", private.name)),
        key => key.static_name().map(|name| name.display().to_string()),
    }
}

/// The text of a string literal as written, without its quotes.
fn string_literal(written: &str) -> Option<&str> {
    let quote = written.chars().next()?;
    if !matches!(quote, '"' | '\'' | '`') || written.len() < 2 || !written.ends_with(quote) {
        return None;
    }
    let inner = &written[1..written.len() - 1];
    (!inner.contains("${")).then_some(inner)
}
