//! A Swift file's summary, from tree-sitter-swift's tree.

use tree_sitter::Node;

use anvil_lang::extract::{Binds, Extractor, is_capitalized, squash};
use anvil_lang::sitter::{self, children, fields};
use anvil_lang::summary::{DeclIx, DeclKind, FileSummary, Import, NameUse, Unknown};

/// What `swift:syntax` has: how Swift is written where a rule may care.
pub const SITES: &[&str] = &[
    // `x!`
    "force_unwrap",
    // `try!`
    "force_try",
    // `as!`
    "force_cast",
    // `var x: T!`
    "implicitly_unwrapped_optional",
    // `catch {}`
    "empty_catch",
    // `class C: @unchecked Sendable`
    "unchecked_sendable",
    // `.onAppear { Task { … } }`, where `.task { … }` would cancel it
    "task_in_on_appear",
];

/// The summary of the Swift file `text`.
#[must_use]
pub fn summarize(text: &str) -> FileSummary {
    let language = tree_sitter_swift::LANGUAGE.into();
    let Some(tree) = sitter::parse(text, &language) else {
        return FileSummary {
            error: Some("doesn't parse".to_owned()),
            ..FileSummary::default()
        };
    };
    let mut x = Extractor::new(text);
    visit(&mut x, tree.root_node());
    x.finish_tree(&tree, &["comment", "multiline_comment"])
}

fn visit(x: &mut Extractor<'_>, node: Node<'_>) {
    if !x.down() {
        return;
    }
    if !declaration(x, node) && !expression(x, node) && !control(x, node) {
        binding(x, node);
    }
    x.up();
}

/// Walks the declaration at `node`, if it's one.
fn declaration(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "import_declaration" => import(x, node),
        "class_declaration" => {
            let keyword = node
                .child_by_field_name("declaration_kind")
                .map_or("class", |kind| x.text_of(kind));
            let kind = match keyword {
                "struct" => DeclKind::Struct,
                "enum" => DeclKind::Enum,
                "extension" => DeclKind::Extension,
                "actor" => DeclKind::Actor,
                _ => DeclKind::Class,
            };
            type_decl(x, node, kind);
        }
        "protocol_declaration" => type_decl(x, node, DeclKind::Protocol),
        "function_declaration" | "protocol_function_declaration" => {
            let name = node
                .child_by_field_name("name")
                .map_or("", |name| x.text_of(name));
            let kind = if x.scope_kind().is_some_and(DeclKind::is_type) {
                DeclKind::Method
            } else {
                DeclKind::Function
            };
            function(x, node, kind, name);
        }
        "init_declaration" => function(x, node, DeclKind::Constructor, "init"),
        "deinit_declaration" => function(x, node, DeclKind::Method, "deinit"),
        "subscript_declaration" => function(x, node, DeclKind::Method, "subscript"),
        "property_declaration" | "protocol_property_declaration" => property(x, node),
        "typealias_declaration" | "associatedtype_declaration" => alias(x, node),
        "enum_entry" => variants(x, node),
        _ => return false,
    }
    true
}

/// Walks the expression or type at `node`, if it's one anvil reads.
fn expression(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "inheritance_specifier" => {
            for (field, child) in fields(node) {
                if field == Some("inherits_from") {
                    type_ref(x, child, NameUse::Inherit);
                } else {
                    visit(x, child);
                }
            }
        }
        "user_type" => type_ref(x, node, NameUse::Type),
        "call_expression" => call(x, node),
        "navigation_expression" => navigation(x, node),
        "postfix_expression" => {
            let bang = node
                .child_by_field_name("operation")
                .is_some_and(|op| op.kind() == "bang");
            if bang {
                x.site("force_unwrap", node, Vec::new());
            }
            walk(x, node);
        }
        "try_operator" if x.text_of(node) == "try!" => x.site("force_try", node, Vec::new()),
        "as_operator" if x.text_of(node) == "as!" => x.site("force_cast", node, Vec::new()),
        "type_annotation" => {
            if x.text_of(node).trim_end().ends_with('!') {
                x.site("implicitly_unwrapped_optional", node, Vec::new());
            }
            walk(x, node);
        }
        _ => return false,
    }
    true
}

/// Walks the control flow at `node`, if it's control flow: one level deeper.
fn control(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "catch_block" => {
            let empty = !fields(node)
                .iter()
                .any(|(_, child)| child.kind() == "statements");
            if empty {
                x.site("empty_catch", node, Vec::new());
            }
            walk(x, node);
        }
        "if_statement" if node.parent().is_some_and(|p| p.kind() == "if_statement") => {
            // `else if` continues its `if`: it nests no deeper.
            walk(x, node);
        }
        "if_statement"
        | "guard_statement"
        | "for_statement"
        | "while_statement"
        | "repeat_while_statement"
        | "switch_statement"
        | "do_statement"
        | "lambda_literal" => {
            x.nested(|x| walk(x, node));
        }
        _ => return false,
    }
    true
}

/// Walks `node`, binding the names it binds in a body.
fn binding(x: &mut Extractor<'_>, node: Node<'_>) {
    match node.kind() {
        "pattern" | "lambda_parameter" => bind_names(x, node),
        "simple_identifier" if node.parent().is_some_and(|parent| is_binding(parent, node)) => {
            x.bind(x.text_of(node));
        }
        _ => {}
    }
    walk(x, node);
}

fn walk(x: &mut Extractor<'_>, node: Node<'_>) {
    for (_, child) in fields(node) {
        visit(x, child);
    }
}

/// Whether `node` is the name `parent` binds: `if let a = …`, `for a in …`.
fn is_binding(parent: Node<'_>, node: Node<'_>) -> bool {
    let mut cursor = parent.walk();
    parent
        .children_by_field_name("bound_identifier", &mut cursor)
        .any(|bound| bound == node)
}

/// Binds the names a pattern or a closure's parameter binds, in a body.
fn bind_names(x: &mut Extractor<'_>, node: Node<'_>) {
    let mut cursor = node.walk();
    let names: Vec<Node<'_>> = node
        .children(&mut cursor)
        .filter(|child| child.kind() == "simple_identifier")
        .collect();
    for name in names {
        x.bind(x.text_of(name));
    }
}

/// `import Foundation`, `import struct App.Models.User`, `@testable import App`.
fn import(x: &mut Extractor<'_>, node: Node<'_>) {
    let Some(identifier) = fields(node)
        .into_iter()
        .map(|(_, child)| child)
        .find(|child| child.kind() == "identifier")
    else {
        return;
    };
    let path = fields(identifier)
        .into_iter()
        .map(|(_, part)| x.text_of(part).to_owned())
        .collect();
    x.import(Import {
        path,
        alias: None,
        is_static: false,
        level: 0,
        line: Extractor::line(node),
    });
}

/// A class, struct, enum, actor, extension or protocol, and its members.
fn type_decl(x: &mut Extractor<'_>, node: Node<'_>, kind: DeclKind) {
    let Some(name_node) = node.child_by_field_name("name") else {
        return walk(x, node);
    };
    let name = type_path(x, name_node).join(".");
    let decl = x.declare(kind, &name, node);
    modifiers(x, decl, node);
    x.inside(decl, Binds::Members, |x| {
        if kind == DeclKind::Extension {
            type_ref(x, name_node, NameUse::Inherit);
        }
        for (field, child) in fields(node) {
            if child.kind() == "attribute" && x.text_of(child) == "@unchecked" {
                let sendable = child
                    .next_named_sibling()
                    .is_some_and(|next| x.text_of(next) == "Sendable");
                if sendable {
                    x.site("unchecked_sendable", child, Vec::new());
                }
            } else if field != Some("name") {
                visit(x, child);
            }
        }
    });
}

/// A function, method, initializer or subscript, and its body.
fn function(x: &mut Extractor<'_>, node: Node<'_>, kind: DeclKind, name: &str) {
    let decl = x.declare(kind, name, node);
    modifiers(x, decl, node);
    for child in children(node) {
        match child.kind() {
            "async" => x.decl_mut(decl).modifiers.push("async".to_owned()),
            "throws" => {
                let throws = x.text_of(child).to_owned();
                x.decl_mut(decl).modifiers.push(throws);
            }
            _ => {}
        }
    }
    if let Some(returns) = node.child_by_field_name("return_type") {
        x.decl_mut(decl).returns = Some(squash(x.text_of(returns)));
    }
    x.inside(decl, Binds::Locals, |x| {
        for (field, child) in fields(node) {
            match child.kind() {
                "parameter" => parameter(x, decl, child),
                _ if field == Some("name") && child.kind() == "simple_identifier" => {}
                _ => visit(x, child),
            }
        }
    });
}

/// `to other: User`: its name is `other`.
fn parameter(x: &mut Extractor<'_>, decl: DeclIx, node: Node<'_>) {
    let parts = fields(node);
    let name = parts
        .iter()
        .find(|(field, child)| *field == Some("name") && child.kind() == "simple_identifier");
    let ty = parts.iter().find(|(field, child)| {
        child.kind() != "simple_identifier"
            && *field != Some("external_name")
            && !matches!(child.kind(), "attribute" | "parameter_modifiers")
    });
    let (Some((_, name)), ty) = (name, ty) else {
        return;
    };
    let ty = ty.map_or("", |(_, ty)| x.text_of(*ty));
    x.param(decl, x.text_of(*name), ty);
    for (_, child) in parts {
        if child.kind() != "simple_identifier" {
            visit(x, child);
        }
    }
}

/// `let name: String`: a property in a type, a variable outside one, a local in a body.
fn property(x: &mut Extractor<'_>, node: Node<'_>) {
    if x.in_body() {
        return walk(x, node);
    }
    let kind = if x.scope_kind().is_some_and(DeclKind::is_type) {
        DeclKind::Property
    } else {
        DeclKind::Variable
    };
    let mut cursor = node.walk();
    let names: Vec<Node<'_>> = node.children_by_field_name("name", &mut cursor).collect();
    let ty = fields(node)
        .into_iter()
        .find(|(_, child)| child.kind() == "type_annotation")
        .and_then(|(_, annotation)| annotation.child_by_field_name("name"))
        .map(|ty| squash(x.text_of(ty)));
    let mut decls = Vec::new();
    for name in names {
        let name = name
            .child_by_field_name("bound_identifier")
            .map_or_else(|| x.text_of(name), |bound| x.text_of(bound));
        let decl = x.declare(kind, name, node);
        modifiers(x, decl, node);
        x.decl_mut(decl).returns.clone_from(&ty);
        decls.push(decl);
    }
    let Some(&first) = decls.first() else {
        return walk(x, node);
    };
    x.inside(first, Binds::Locals, |x| {
        for (field, child) in fields(node) {
            if field != Some("name") {
                visit(x, child);
            }
        }
    });
}

/// `typealias Users = [User]`.
fn alias(x: &mut Extractor<'_>, node: Node<'_>) {
    let mut cursor = node.walk();
    let mut names = node.children_by_field_name("name", &mut cursor);
    let Some(name) = names.next() else {
        return walk(x, node);
    };
    let decl = x.declare(DeclKind::TypeAlias, x.text_of(name), node);
    modifiers(x, decl, node);
    x.inside(decl, Binds::Members, |x| {
        for (_, child) in fields(node) {
            if child != name {
                visit(x, child);
            }
        }
    });
}

/// `case a, b(Int)`: a variant each.
fn variants(x: &mut Extractor<'_>, node: Node<'_>) {
    for (field, child) in fields(node) {
        if field == Some("name") {
            x.declare(DeclKind::Variant, x.text_of(child), child);
        } else {
            visit(x, child);
        }
    }
}

/// The modifiers and attributes written before a declaration: `public`, `static`,
/// `@MainActor`.
fn modifiers(x: &mut Extractor<'_>, decl: DeclIx, node: Node<'_>) {
    let Some(modifiers) = fields(node)
        .into_iter()
        .map(|(_, child)| child)
        .find(|child| child.kind() == "modifiers")
    else {
        return;
    };
    let written: Vec<String> = fields(modifiers)
        .into_iter()
        .map(|(_, modifier)| squash(x.text_of(modifier)))
        .collect();
    x.decl_mut(decl).modifiers.extend(written);
}

/// The names a type is written with: `A.B` in `A.B<C>`.
fn type_path(x: &Extractor<'_>, node: Node<'_>) -> Vec<String> {
    match node.kind() {
        "type_identifier" | "simple_identifier" => vec![x.text_of(node).to_owned()],
        "user_type" => fields(node)
            .into_iter()
            .filter(|(_, child)| child.kind() == "type_identifier")
            .map(|(_, child)| x.text_of(child).to_owned())
            .collect(),
        _ => Vec::new(),
    }
}

/// A type written at `node`, and those in its arguments: `Result<User, Error>` names all
/// three.
fn type_ref(x: &mut Extractor<'_>, node: Node<'_>, kind: NameUse) {
    if node.kind() != "user_type" {
        return visit(x, node);
    }
    let path = type_path(x, node);
    x.name_ref(path, kind, Unknown::Outside, node);
    for (_, child) in fields(node) {
        if child.kind() != "type_identifier" {
            visit(x, child);
        }
    }
}

/// Where a chain of names starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    /// A name: `Greeter` in `Greeter.shared.say`.
    Name,
    /// `self`.
    This,
}

/// A callee or a value written as a chain of names: `self.a.b`.
struct Chain {
    root: Root,
    /// `[a, b]`.
    path: Vec<String>,
}

impl Chain {
    fn of_name(name: &str) -> Self {
        Self {
            root: Root::Name,
            path: vec![name.to_owned()],
        }
    }

    /// The chain as written.
    fn written(&self) -> String {
        match self.root {
            Root::Name => self.path.join("."),
            Root::This => format!("self.{}", self.path.join(".")),
        }
    }
}

/// The chain of names `node` is written with, if it's one.
fn chain(x: &Extractor<'_>, node: Node<'_>) -> Option<Chain> {
    match node.kind() {
        "simple_identifier" | "type_identifier" => Some(Chain::of_name(x.text_of(node))),
        "user_type" => Some(Chain {
            root: Root::Name,
            path: type_path(x, node),
        }),
        "self_expression" => Some(Chain {
            root: Root::This,
            path: Vec::new(),
        }),
        "navigation_expression" => {
            let mut chain = chain(x, node.child_by_field_name("target")?)?;
            let suffix = node.child_by_field_name("suffix")?;
            let name = suffix.child_by_field_name("suffix")?;
            if name.kind() != "simple_identifier" {
                return None;
            }
            chain.path.push(x.text_of(name).to_owned());
            Some(chain)
        }
        _ => None,
    }
}

/// `f(x)`, `User(name:)`, `Greeter.shared.say(…)`, `self.save()`, `user.save()`.
fn call(x: &mut Extractor<'_>, node: Node<'_>) {
    let parts = fields(node);
    let Some(&(_, callee)) = parts.first() else {
        return;
    };
    // A chained call is where its name is: `.animation` on its own line.
    let at = callee.child_by_field_name("suffix").unwrap_or(node);
    let written = if let Some(chain) = chain(x, callee) {
        let written = chain.written();
        x.callee(written.clone(), arguments(node), at);
        named_call(x, chain, at);
        Some(written)
    } else if let Some(name) = callee
        .child_by_field_name("suffix")
        .and_then(|suffix| suffix.child_by_field_name("suffix"))
        .filter(|name| name.kind() == "simple_identifier")
    {
        // `make().save()`: a method of a value that isn't a name.
        let name = x.text_of(name);
        x.callee(format!(".{name}"), arguments(node), at);
        x.member_call(name, at);
        if let Some(target) = callee.child_by_field_name("target") {
            visit(x, target);
        }
        Some(format!(".{name}"))
    } else {
        visit(x, callee);
        None
    };
    let Some(written) = written else {
        for (_, child) in parts.into_iter().skip(1) {
            visit(x, child);
        }
        return;
    };
    if written == "Task" && x.is_inside_call(&[".onAppear", "onAppear"]) {
        x.site("task_in_on_appear", at, Vec::new());
    }
    for (_, suffix) in parts.iter().skip(1) {
        labels(x, &written, *suffix, at);
    }
    x.inside_calls.push(written);
    for (_, child) in parts.into_iter().skip(1) {
        visit(x, child);
    }
    x.inside_calls.pop();
}

/// The labels of a call's arguments: `nanoseconds` in `Task.sleep(nanoseconds: 1)`. Each
/// is on the call's line, `at`, so a rule can join them.
fn labels(x: &mut Extractor<'_>, callee: &str, suffix: Node<'_>, at: Node<'_>) {
    let arguments = children(suffix)
        .into_iter()
        .filter(|child| child.kind() == "value_arguments")
        .flat_map(children)
        .filter(|argument| argument.kind() == "value_argument");
    for argument in arguments {
        if let Some(label) = argument.child_by_field_name("name") {
            let label = x.text_of(label).trim_end_matches(':').trim().to_owned();
            x.argument(callee, &label, at);
        }
    }
}

/// A call whose callee is a chain of names: of a project's declaration if it names one,
/// else of something outside it (`print`, `Date`), or of a method of a value.
fn named_call(x: &mut Extractor<'_>, chain: Chain, node: Node<'_>) {
    let Chain { root, path } = chain;
    let Some(first) = path.first() else { return };
    match root {
        Root::This => x.name_ref(path, NameUse::Call, Unknown::Member, node),
        Root::Name if x.is_local(first) => {
            if let Some(last) = path.get(1..).and_then(<[String]>::last) {
                x.member_call(&last.clone(), node);
            }
        }
        Root::Name => {
            let unknown = if path.len() == 1 || is_capitalized(first) {
                Unknown::Outside
            } else {
                Unknown::Member
            };
            x.name_ref(path, NameUse::Call, unknown, node);
        }
    }
}

/// `Kind.a`, `Greeter.shared`: a value named through a type.
fn navigation(x: &mut Extractor<'_>, node: Node<'_>) {
    match chain(x, node) {
        Some(Chain {
            root: Root::Name,
            path,
        }) if !x.is_local(&path[0]) => {
            let unknown = if is_capitalized(&path[0]) {
                Unknown::Outside
            } else {
                Unknown::Member
            };
            x.name_ref(path, NameUse::Value, unknown, node);
        }
        Some(_) => {}
        None => walk(x, node),
    }
}

/// How many arguments the call `node` is given: those in its parentheses, and its
/// trailing closures.
fn arguments(node: Node<'_>) -> u32 {
    let Some(suffix) = children(node)
        .into_iter()
        .find(|c| c.kind() == "call_suffix")
    else {
        return 0;
    };
    let given: usize = fields(suffix)
        .into_iter()
        .map(|(_, part)| match part.kind() {
            "value_arguments" => fields(part)
                .iter()
                .filter(|(_, argument)| argument.kind() == "value_argument")
                .count(),
            _ if part.is_extra() => 0,
            _ => 1,
        })
        .sum();
    u32::try_from(given).unwrap_or(u32::MAX)
}
