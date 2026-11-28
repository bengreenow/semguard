//! A C# file's summary, from tree-sitter-c-sharp's tree.

use tree_sitter::Node;

use anvil_lang::extract::{Binds, Extractor, is_capitalized, squash};
use anvil_lang::sitter::{self, children, fields};
use anvil_lang::summary::{DeclIx, DeclKind, FileSummary, Import, NameUse, Unknown};

/// What `cs:syntax` has: how C# is written where a rule may care.
pub const SITES: &[&str] = &[
    // `async void M()`
    "async_void",
    // `x!`
    "null_forgiving",
    // `task.Result`, `task.Wait()`, `task.GetAwaiter().GetResult()`
    "sync_over_async",
    // `catch { }`
    "empty_catch",
    // `catch { … }`, `catch (Exception) { … }`
    "catch_all",
    // `#pragma warning disable`
    "pragma_warning_disable",
    // `#nullable disable`
    "nullable_disable",
    // `dynamic x`
    "dynamic",
    // `goto`
    "goto",
    // `throw ex;` in `catch (Exception ex)`, which loses where it was thrown
    "rethrow_variable",
    // `x == null`, `x != null`, where `is null` can't be overloaded
    "null_equality",
    // `#region`
    "region",
    // `#if false`
    "if_false",
    // `lock (this)`
    "lock_this",
];

/// The summary of the C# file `text`.
#[must_use]
pub fn summarize(text: &str) -> FileSummary {
    let language = tree_sitter_c_sharp::LANGUAGE.into();
    let Some(tree) = sitter::parse(text, &language) else {
        return FileSummary {
            error: Some("doesn't parse".to_owned()),
            ..FileSummary::default()
        };
    };
    let mut x = Extractor::new(text);
    visit(&mut x, tree.root_node());
    x.finish_tree(&tree, &["comment"])
}

fn visit(x: &mut Extractor<'_>, node: Node<'_>) {
    if !x.down() {
        return;
    }
    if !declaration(x, node) && !member(x, node) && !expression(x, node) && !control(x, node) {
        binding(x, node);
    }
    x.up();
}

/// Walks the namespace, `using` or type declaration at `node`, if it's one.
fn declaration(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "using_directive" => using(x, node),
        "namespace_declaration" => {
            let outer = x.namespace.clone();
            if let Some(name) = node.child_by_field_name("name") {
                let name = squash(x.text_of(name)).replace(' ', "");
                x.namespace = Some(
                    outer
                        .as_ref()
                        .map_or(name.clone(), |o| format!("{o}.{name}")),
                );
            }
            walk(x, node);
            x.namespace = outer;
        }
        "file_scoped_namespace_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                x.namespace = Some(squash(x.text_of(name)).replace(' ', ""));
            }
            walk(x, node);
        }
        "class_declaration" => type_decl(x, node, DeclKind::Class),
        "struct_declaration" => type_decl(x, node, DeclKind::Struct),
        "interface_declaration" => type_decl(x, node, DeclKind::Interface),
        "enum_declaration" => type_decl(x, node, DeclKind::Enum),
        "record_declaration" | "record_struct_declaration" => {
            type_decl(x, node, DeclKind::Record);
        }
        "delegate_declaration" => function(x, node, DeclKind::Delegate, None),
        _ => return false,
    }
    true
}

/// Walks the member declaration at `node`, if it's one.
fn member(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "method_declaration" => function(x, node, DeclKind::Method, None),
        "local_function_statement" => function(x, node, DeclKind::Function, None),
        "constructor_declaration" => function(x, node, DeclKind::Constructor, None),
        "destructor_declaration" => function(x, node, DeclKind::Method, Some("~")),
        "operator_declaration" | "conversion_operator_declaration" => {
            function(x, node, DeclKind::Method, Some("operator"));
        }
        "indexer_declaration" => function(x, node, DeclKind::Method, Some("this")),
        "property_declaration" => function(x, node, DeclKind::Property, None),
        "event_declaration" => function(x, node, DeclKind::Event, None),
        "field_declaration" => fields_of(x, node, DeclKind::Field),
        "event_field_declaration" => fields_of(x, node, DeclKind::Event),
        "enum_member_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                x.declare(DeclKind::Variant, x.text_of(name), node);
            }
            for (field, child) in fields(node) {
                if field != Some("name") {
                    visit(x, child);
                }
            }
        }
        _ => return false,
    }
    true
}

/// Walks the expression or type at `node`, if it's one anvil reads.
fn expression(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "base_list" => {
            for (_, child) in fields(node) {
                if child.kind() == "argument_list" {
                    visit(x, child);
                } else {
                    type_ref(x, child, NameUse::Inherit);
                }
            }
        }
        "type_argument_list" | "type_parameter_constraint" | "type_constraint" => {
            for (_, child) in fields(node) {
                type_ref(x, child, NameUse::Type);
            }
        }
        "invocation_expression" => invocation(x, node),
        "object_creation_expression" => {
            for (field, child) in fields(node) {
                if field == Some("type") {
                    type_ref(x, child, NameUse::Call);
                    x.callee(
                        format!("new {}", squash(x.text_of(child))),
                        sitter::arguments(node),
                        node,
                    );
                } else {
                    visit(x, child);
                }
            }
        }
        "member_access_expression" => member_access(x, node),
        "as_expression" | "is_expression" => {
            for (field, child) in fields(node) {
                if field == Some("right") {
                    type_ref(x, child, NameUse::Type);
                } else {
                    visit(x, child);
                }
            }
        }
        "postfix_unary_expression" => {
            if x.text_of(node).trim_end().ends_with('!') {
                x.site("null_forgiving", node, Vec::new());
            }
            walk(x, node);
        }
        "preproc_pragma" => {
            if squash(x.text_of(node)).contains("warning disable") {
                x.site("pragma_warning_disable", node, Vec::new());
            }
        }
        "binary_expression" => {
            let operator = node.child_by_field_name("operator").map(|op| x.text_of(op));
            let null = ["left", "right"].iter().any(|side| {
                node.child_by_field_name(side)
                    .is_some_and(|side| side.kind() == "null_literal")
            });
            if null && matches!(operator, Some("==" | "!=")) {
                x.site("null_equality", node, Vec::new());
            }
            walk(x, node);
        }
        "preproc_region" => x.site("region", node, Vec::new()),
        "preproc_if" => {
            let never = node
                .child_by_field_name("condition")
                .is_some_and(|condition| x.text_of(condition) == "false");
            if never {
                x.site("if_false", node, Vec::new());
            }
            walk(x, node);
        }
        "preproc_nullable" => {
            if x.text_of(node).contains("disable") {
                x.site("nullable_disable", node, Vec::new());
            }
        }
        _ => return false,
    }
    true
}

/// Walks the control flow at `node`, if it's control flow: one level deeper.
fn control(x: &mut Extractor<'_>, node: Node<'_>) -> bool {
    match node.kind() {
        "catch_clause" => {
            catch_sites(x, node);
            walk(x, node);
        }
        "lock_statement" if is_lock_this(x.text_of(node)) => {
            x.site("lock_this", node, Vec::new());
            x.nested(|x| walk(x, node));
        }
        "goto_statement" => {
            x.site("goto", node, Vec::new());
            walk(x, node);
        }
        "if_statement" if node.parent().is_some_and(|p| p.kind() == "if_statement") => {
            // `else if` continues its `if`: it nests no deeper.
            walk(x, node);
        }
        "if_statement"
        | "for_statement"
        | "foreach_statement"
        | "while_statement"
        | "do_statement"
        | "switch_statement"
        | "switch_expression"
        | "try_statement"
        | "lambda_expression"
        | "anonymous_method_expression"
        | "lock_statement"
        | "using_statement" => x.nested(|x| walk(x, node)),
        _ => return false,
    }
    true
}

/// Walks `node`, binding the names it binds in a body.
fn binding(x: &mut Extractor<'_>, node: Node<'_>) {
    match node.kind() {
        "variable_declarator"
        | "catch_declaration"
        | "declaration_expression"
        | "declaration_pattern"
        | "recursive_pattern" => {
            bind_name(x, node, "name");
            walk(x, node);
        }
        "single_variable_designation" | "implicit_parameter" => x.bind(x.text_of(node)),
        _ => walk(x, node),
    }
}

/// Walks `node`'s children, each type among them as one.
fn walk(x: &mut Extractor<'_>, node: Node<'_>) {
    for (field, child) in fields(node) {
        match field {
            Some("type" | "returns") => type_ref(x, child, NameUse::Type),
            Some("left") if node.kind() == "foreach_statement" && child.kind() == "identifier" => {
                x.bind(x.text_of(child));
            }
            _ => visit(x, child),
        }
    }
}

fn bind_name(x: &mut Extractor<'_>, node: Node<'_>, field: &str) {
    if let Some(name) = node.child_by_field_name(field) {
        x.bind(x.text_of(name));
    }
}

/// `using System.Text;`, `using static System.Math;`, `using Json = System.Text.Json;`,
/// `global using …`.
fn using(x: &mut Extractor<'_>, node: Node<'_>) {
    let alias = node.child_by_field_name("name");
    let is_static = children(node).iter().any(|child| child.kind() == "static");
    let Some(target) = fields(node)
        .into_iter()
        .map(|(_, child)| child)
        .find(|child| Some(*child) != alias)
    else {
        return;
    };
    let path = type_path(x, target);
    x.import(Import {
        path,
        alias: alias.map(|alias| x.text_of(alias).to_owned()),
        is_static,
        level: 0,
        line: Extractor::line(node),
    });
}

/// A class, struct, interface, enum or record, and its members.
fn type_decl(x: &mut Extractor<'_>, node: Node<'_>, kind: DeclKind) {
    let Some(name) = node.child_by_field_name("name") else {
        return walk(x, node);
    };
    let decl = x.declare(kind, x.text_of(name), node);
    modifiers(x, decl, node);
    x.inside(decl, Binds::Members, |x| {
        for (field, child) in fields(node) {
            match child.kind() {
                _ if field == Some("name") => {}
                // A record's, or a primary constructor's, parameters are its properties.
                "parameter_list" => primary_parameters(x, decl, child),
                _ => visit(x, child),
            }
        }
    });
}

fn primary_parameters(x: &mut Extractor<'_>, decl: DeclIx, list: Node<'_>) {
    for (_, parameter) in fields(list) {
        let Some(name) = parameter.child_by_field_name("name") else {
            continue;
        };
        let ty = parameter.child_by_field_name("type");
        let property = x.declare(DeclKind::Property, x.text_of(name), parameter);
        x.decl_mut(property).returns = ty.map(|ty| squash(x.text_of(ty)));
        let param = anvil_lang::summary::Param {
            name: x.text_of(name).to_owned(),
            ty: squash(ty.map_or("", |ty| x.text_of(ty))),
        };
        x.decl_mut(decl).params.push(param);
        walk(x, parameter);
    }
}

/// A method, constructor, property, operator, delegate or local function, and its body.
/// `name` names one that has no name of its own (`this`, `operator`).
fn function(x: &mut Extractor<'_>, node: Node<'_>, kind: DeclKind, name: Option<&str>) {
    let name = match (name, node.child_by_field_name("name")) {
        (Some("~"), Some(class)) => format!("~{}", x.text_of(class)),
        (Some(name), _) => name.to_owned(),
        (None, Some(name)) => x.text_of(name).to_owned(),
        (None, None) => return walk(x, node),
    };
    let decl = x.declare(kind, &name, node);
    modifiers(x, decl, node);
    let returns = node
        .child_by_field_name("returns")
        .or_else(|| node.child_by_field_name("type"));
    if let Some(returns) = returns {
        x.decl_mut(decl).returns = Some(squash(x.text_of(returns)));
    }
    let modifiers = &x.summary.decls[decl as usize].modifiers;
    let is_async = modifiers.iter().any(|modifier| modifier == "async");
    let async_void =
        kind == DeclKind::Method && is_async && returns.is_some_and(|r| x.text_of(r) == "void");
    x.inside(decl, Binds::Locals, |x| {
        if async_void {
            x.site("async_void", node, Vec::new());
        }
        for (field, child) in fields(node) {
            match (field, child.kind()) {
                (Some("name"), _) => {}
                (_, "parameter_list" | "bracketed_parameter_list") => parameters(x, decl, child),
                _ => {
                    if matches!(field, Some("type" | "returns")) {
                        type_ref(x, child, NameUse::Type);
                    } else {
                        visit(x, child);
                    }
                }
            }
        }
    });
}

fn parameters(x: &mut Extractor<'_>, decl: DeclIx, list: Node<'_>) {
    for (_, parameter) in fields(list) {
        if parameter.kind() != "parameter" {
            visit(x, parameter);
            continue;
        }
        if let Some(name) = parameter.child_by_field_name("name") {
            let ty = parameter
                .child_by_field_name("type")
                .map_or("", |ty| x.text_of(ty));
            x.param(decl, x.text_of(name), ty);
        }
        walk(x, parameter);
    }
}

/// `private int a, b;`: a field each.
fn fields_of(x: &mut Extractor<'_>, node: Node<'_>, kind: DeclKind) {
    let parts = fields(node);
    let Some(&(_, declaration)) = parts
        .iter()
        .find(|(_, child)| child.kind() == "variable_declaration")
    else {
        return walk(x, node);
    };
    let ty = declaration.child_by_field_name("type");
    if let Some(ty) = ty {
        type_ref(x, ty, NameUse::Type);
    }
    for (_, declarator) in fields(declaration) {
        if declarator.kind() != "variable_declarator" {
            continue;
        }
        let Some(name) = declarator.child_by_field_name("name") else {
            continue;
        };
        let decl = x.declare(kind, x.text_of(name), node);
        modifiers(x, decl, node);
        x.decl_mut(decl).returns = ty.map(|ty| squash(x.text_of(ty)));
        x.inside(decl, Binds::Locals, |x| {
            for (field, child) in fields(declarator) {
                if field != Some("name") {
                    visit(x, child);
                }
            }
        });
    }
}

/// The modifiers and attributes written before a declaration: `public`, `static`,
/// `[Obsolete]`.
fn modifiers(x: &mut Extractor<'_>, decl: DeclIx, node: Node<'_>) {
    let mut written = Vec::new();
    for (_, child) in fields(node) {
        match child.kind() {
            "modifier" => written.push(x.text_of(child).to_owned()),
            "attribute_list" => {
                for (_, attribute) in fields(child) {
                    if let Some(name) = attribute.child_by_field_name("name") {
                        let name = squash(x.text_of(name));
                        attribute_arguments(x, decl, &name, attribute);
                        written.push(format!("[{name}]"));
                    }
                }
            }
            _ => {}
        }
    }
    x.decl_mut(decl).modifiers.extend(written);
}

/// The named arguments of the attribute `name` of `decl`: `Skip` in
/// `[Fact(Skip = "…")]`.
fn attribute_arguments(x: &mut Extractor<'_>, decl: DeclIx, name: &str, attribute: Node<'_>) {
    let arguments = children(attribute)
        .into_iter()
        .filter(|child| child.kind() == "attribute_argument_list")
        .flat_map(children)
        .filter(|argument| argument.kind() == "attribute_argument");
    for argument in arguments {
        if let Some(label) = argument.child_by_field_name("name") {
            let label = x.text_of(label).to_owned();
            x.summary.arguments.push(anvil_lang::summary::Argument {
                scope: Some(decl),
                callee: name.to_owned(),
                label,
                line: Extractor::line(attribute),
            });
        }
    }
}

/// The names a type is written with: `System.Collections.Generic.List` in
/// `System.Collections.Generic.List<int>`.
fn type_path(x: &Extractor<'_>, node: Node<'_>) -> Vec<String> {
    match node.kind() {
        "identifier" => vec![x.text_of(node).to_owned()],
        "generic_name" => fields(node)
            .into_iter()
            .find(|(_, child)| child.kind() == "identifier")
            .map_or_else(Vec::new, |(_, name)| vec![x.text_of(name).to_owned()]),
        "qualified_name" => {
            let mut path = node
                .child_by_field_name("qualifier")
                .map_or_else(Vec::new, |qualifier| type_path(x, qualifier));
            if let Some(name) = node.child_by_field_name("name") {
                path.extend(type_path(x, name));
            }
            path
        }
        "alias_qualified_name" => node
            .child_by_field_name("name")
            .map_or_else(Vec::new, |name| type_path(x, name)),
        _ => Vec::new(),
    }
}

/// A type written at `node`, and those in its arguments: `Dictionary<string, User>`
/// names both of the project's it could.
fn type_ref(x: &mut Extractor<'_>, node: Node<'_>, kind: NameUse) {
    match node.kind() {
        "identifier" | "qualified_name" | "generic_name" | "alias_qualified_name" => {
            let path = type_path(x, node);
            if path.len() == 1 && path[0] == "dynamic" {
                x.site("dynamic", node, Vec::new());
            } else if !(path.len() == 1 && x.is_local(&path[0])) {
                x.name_ref(path, kind, Unknown::Outside, node);
            }
            for (_, child) in fields(node) {
                if child.kind() == "type_argument_list" {
                    visit(x, child);
                } else if child.kind() != "identifier" {
                    type_ref(x, child, NameUse::Type);
                }
            }
        }
        "nullable_type" | "array_type" | "pointer_type" | "ref_type" | "scoped_type"
        | "tuple_type" | "tuple_element" => {
            for (_, child) in fields(node) {
                type_ref(x, child, NameUse::Type);
            }
        }
        "predefined_type" | "implicit_type" => {}
        _ => visit(x, node),
    }
}

/// Where a chain of names starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Root {
    /// A name: `Console` in `Console.WriteLine`.
    Name,
    /// `this` or `base`.
    This,
}

/// A callee or a value written as a chain of names: `this.store.Save`.
struct Chain {
    root: Root,
    /// `[store, Save]`.
    path: Vec<String>,
}

impl Chain {
    /// The chain as written.
    fn written(&self) -> String {
        match self.root {
            Root::Name => self.path.join("."),
            Root::This => format!("this.{}", self.path.join(".")),
        }
    }
}

/// The chain of names `node` is written with, if it's one.
fn chain(x: &Extractor<'_>, node: Node<'_>) -> Option<Chain> {
    let name = |path| {
        Some(Chain {
            root: Root::Name,
            path,
        })
    };
    match node.kind() {
        "identifier" | "generic_name" | "predefined_type" => name(vec![
            type_path(x, node)
                .pop()
                .unwrap_or_else(|| x.text_of(node).to_owned()),
        ]),
        "qualified_name" => name(type_path(x, node)),
        "this_expression" | "base_expression" | "this" | "base" => Some(Chain {
            root: Root::This,
            path: Vec::new(),
        }),
        "member_access_expression" => {
            let mut chain = chain(x, node.child_by_field_name("expression")?)?;
            chain
                .path
                .extend(type_path(x, node.child_by_field_name("name")?));
            Some(chain)
        }
        _ => None,
    }
}

/// `F(x)`, `Console.WriteLine(…)`, `this.Save()`, `_store.SaveAsync(…)`.
fn invocation(x: &mut Extractor<'_>, node: Node<'_>) {
    let Some(function) = node.child_by_field_name("function") else {
        return walk(x, node);
    };
    if let Some(chain) = chain(x, function) {
        if matches!(
            chain.path.last().map(String::as_str),
            Some("Wait" | "GetResult")
        ) {
            x.site("sync_over_async", node, Vec::new());
        }
        let written = chain.written();
        named_arguments(x, &written, node);
        x.callee(written, sitter::arguments(node), node);
        named_call(x, chain, node);
        type_arguments(x, function);
    } else if let Some(name) = (function.kind() == "member_access_expression")
        .then(|| function.child_by_field_name("name"))
        .flatten()
    {
        // `Make().Save()`: a method of a value that isn't a name.
        let name = type_path(x, name).pop().unwrap_or_default();
        if matches!(name.as_str(), "Wait" | "GetResult") {
            x.site("sync_over_async", node, Vec::new());
        }
        named_arguments(x, &format!(".{name}"), node);
        x.callee(format!(".{name}"), sitter::arguments(node), node);
        x.member_call(&name, node);
        for (field, child) in fields(function) {
            if field == Some("expression") {
                visit(x, child);
            }
        }
        type_arguments(x, function);
    } else {
        visit(x, function);
    }
    for (field, child) in fields(node) {
        if field != Some("function") {
            visit(x, child);
        }
    }
}

/// The type arguments of a callee's generic name: `Get<User>()` names `User`.
fn type_arguments(x: &mut Extractor<'_>, callee: Node<'_>) {
    let generic = match callee.kind() {
        "generic_name" => Some(callee),
        "member_access_expression" => callee
            .child_by_field_name("name")
            .filter(|name| name.kind() == "generic_name"),
        _ => None,
    };
    let lists = generic.into_iter().flat_map(fields);
    for (_, list) in lists {
        if list.kind() == "type_argument_list" {
            visit(x, list);
        }
    }
}

/// A call whose callee is a chain of names: of a project's declaration if it names one,
/// else of something outside it (`Console.WriteLine`), or of a method of a value.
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
            let unknown = if path.len() == 1 || is_capitalized(first) || is_keyword_type(first) {
                Unknown::Outside
            } else {
                Unknown::Member
            };
            x.name_ref(path, NameUse::Call, unknown, node);
        }
    }
}

/// `string.Join`: C#'s names for its types are types too.
fn is_keyword_type(name: &str) -> bool {
    matches!(
        name,
        "string"
            | "object"
            | "int"
            | "long"
            | "double"
            | "float"
            | "decimal"
            | "bool"
            | "char"
            | "byte"
    )
}

/// `Kind.A`, `Console.Out`: a value named through a type. `task.Result` blocks.
fn member_access(x: &mut Extractor<'_>, node: Node<'_>) {
    let is_result = node
        .child_by_field_name("name")
        .is_some_and(|name| x.text_of(name) == "Result");
    let on_call = node
        .child_by_field_name("expression")
        .is_some_and(|on| on.kind() == "invocation_expression");
    if is_result && on_call {
        x.site("sync_over_async", node, Vec::new());
    }
    match chain(x, node) {
        Some(Chain {
            root: Root::Name,
            path,
        }) if !x.is_local(&path[0]) => {
            let unknown = if is_capitalized(&path[0]) || is_keyword_type(&path[0]) {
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

/// `catch { }` is empty; `catch` and `catch (Exception)` catch everything.
fn catch_sites(x: &mut Extractor<'_>, node: Node<'_>) {
    let empty = node.child_by_field_name("body").is_some_and(|body| {
        fields(body)
            .iter()
            .all(|(_, child)| child.kind() == "comment")
    });
    if empty {
        x.site("empty_catch", node, Vec::new());
    }
    let declaration = fields(node)
        .into_iter()
        .find(|(_, child)| child.kind() == "catch_declaration");
    let filtered = fields(node)
        .iter()
        .any(|(_, child)| child.kind() == "catch_filter_clause");
    let caught = declaration
        .and_then(|(_, declaration)| declaration.child_by_field_name("type"))
        .map(|ty| x.text_of(ty));
    let all = matches!(caught, None | Some("Exception" | "System.Exception"));
    if all && !filtered {
        x.site("catch_all", node, Vec::new());
    }
    let name = declaration
        .and_then(|(_, declaration)| declaration.child_by_field_name("name"))
        .map(|name| x.text_of(name));
    if let (Some(name), Some(body)) = (name, node.child_by_field_name("body")) {
        rethrows(x, body, name);
    }
}

/// Whether the lock statement `text` locks `this`.
fn is_lock_this(text: &str) -> bool {
    let written: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    written.starts_with("lock(this)")
}

/// Notes each `throw name;` in `node`: a catch's variable thrown again.
fn rethrows(x: &mut Extractor<'_>, node: Node<'_>, name: &str) {
    for child in children(node) {
        if child.kind() == "throw_statement" {
            let thrown = fields(child)
                .into_iter()
                .map(|(_, thrown)| thrown)
                .find(Node::is_named);
            if thrown
                .is_some_and(|thrown| thrown.kind() == "identifier" && x.text_of(thrown) == name)
            {
                x.site("rethrow_variable", child, Vec::new());
            }
        } else if !matches!(
            child.kind(),
            "lambda_expression" | "local_function_statement"
        ) {
            rethrows(x, child, name);
        }
    }
}

/// The named arguments of a call of `callee`: `timeout` in `Run(timeout: 5)`. Each is on
/// the call's line, so a rule can join them.
fn named_arguments(x: &mut Extractor<'_>, callee: &str, node: Node<'_>) {
    let Some(list) = node.child_by_field_name("arguments") else {
        return;
    };
    for argument in children(list) {
        if argument.kind() == "argument"
            && let Some(name) = argument.child_by_field_name("name")
        {
            let name = x.text_of(name).to_owned();
            x.argument(callee, &name, node);
        }
    }
}
