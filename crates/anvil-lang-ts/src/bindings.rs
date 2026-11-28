//! What's declared, and functions.
//!
//! - `ts:binding(B, In, Kind, Name, File, Line)`: every declared name but imports (which
//!   `ts:import` has), with `ts:binding_type(B, T)` and `ts:binding_init(B, E)`; a name
//!   a declarator's pattern binds has `ts:destructures(B, E)`, `E` its whole value.
//! - `ts:function(F, In, Kind, File, Line)`: every function, method, signature and
//!   function type, with `ts:param(F, I, B)`, `ts:rest_param(F, B)` (its `...xs`, also
//!   its last `ts:param`), `ts:this_param(F, B)` (its `this: T`, a binding of kind
//!   `this`), `ts:returns(F, T)` (its declared type) and `ts:return(F, E)` (what it
//!   returns).
//! - `ts:syntax(Site, S, Kind, File, Line)`: `non_null_assertion` (`x!`) and `catch`,
//!   in the innermost function or the file `S`, with its parts in `ts:syntax_part`.

use oxc_ast::AstKind;
use oxc_ast::ast::{
    AccessorProperty, ArrowFunctionExpression, BindingIdentifier, BindingPattern, Expression,
    FormalParameters, MethodDefinition, PropertyDefinition, TSThisParameter, TSTypeAnnotation,
    VariableDeclarator,
};
use oxc_span::{GetSpan, Span};
use oxc_syntax::node::NodeId;

use crate::cx::Cx;
use crate::ids::Kind;
use crate::values::key_name;

/// A binding for every symbol of the file but its imports.
pub(crate) fn symbols(cx: &mut Cx<'_, '_>) {
    let scoping = cx.scoping;
    for symbol in scoping.symbol_ids() {
        let Some(binding) = cx.ids.binding(symbol).map(str::to_owned) else {
            continue;
        };
        let declaration = scoping.symbol_declaration(symbol);
        let kind = binding_kind(cx, declaration);
        let within = cx.within(declaration);
        let name = scoping.symbol_name(symbol);
        let span = scoping.symbol_span(symbol);
        cx.put_at("ts:binding", &[&binding, &within, kind, name], span);
    }
}

fn binding_kind(cx: &Cx<'_, '_>, declaration: NodeId) -> &'static str {
    match cx.nodes.kind(declaration) {
        AstKind::VariableDeclarator(_) => match cx.nodes.parent_kind(declaration) {
            AstKind::VariableDeclaration(declaration) => declaration.kind.as_str(),
            _ => "var",
        },
        AstKind::FormalParameter(_) | AstKind::FormalParameterRest(_) => "param",
        AstKind::CatchParameter(_) => "catch",
        AstKind::Function(_) => "function",
        AstKind::Class(_) => "class",
        AstKind::TSTypeAliasDeclaration(_) => "type",
        AstKind::TSInterfaceDeclaration(_) => "interface",
        AstKind::TSEnumDeclaration(_) => "enum",
        AstKind::TSEnumMember(_) => "enum_member",
        AstKind::TSNamespaceDeclaration(_) | AstKind::TSExternalModuleDeclaration(_) => "namespace",
        AstKind::TSTypeParameter(_) => "type_param",
        _ => "other",
    }
}

/// The facts of a node that declares, or is a function, or returns.
pub(crate) fn node(cx: &mut Cx<'_, '_>, kind: AstKind<'_>) {
    match kind {
        AstKind::VariableDeclarator(declarator) => variable(cx, declarator),
        AstKind::MethodDefinition(method) => method_definition(cx, method),
        AstKind::PropertyDefinition(property) => property_definition(cx, property),
        AstKind::AccessorProperty(property) => accessor(cx, property),
        AstKind::ReturnStatement(statement) => {
            if let Some(value) = &statement.argument {
                let within = cx.within(statement.node_id());
                let value = cx.expression(value);
                cx.put("ts:return", &[&within, &value]);
            }
        }
        AstKind::SwitchStatement(statement) => {
            let on = cx.expression(&statement.discriminant);
            cx.put("ts:switch", &[&on]);
        }
        AstKind::TSNonNullExpression(expression) => {
            syntax(
                cx,
                expression.node_id(),
                NON_NULL_ASSERTION,
                expression.span,
                &[],
            );
        }
        AstKind::CatchClause(clause) => {
            let statements = u32::try_from(clause.body.body.len()).unwrap_or(u32::MAX);
            let body = ("body", "block", clause.body.span, statements);
            syntax(cx, clause.node_id(), CATCH, clause.span, &[body]);
        }
        AstKind::TSThisParameter(this) => this_parameter(cx, this),
        kind => function_node(cx, kind),
    }
}

/// `x!`, a `ts:syntax` kind.
pub(crate) const NON_NULL_ASSERTION: &str = "non_null_assertion";
/// `catch (e) { ... }`, a `ts:syntax` kind: its `body`, by its statements.
pub(crate) const CATCH: &str = "catch";

/// `ts:syntax(Site, S, Kind, File, Line)`: a construct no other fact has, in the
/// innermost function or the file `S`, and each of its `parts` (role, node, span, how
/// many it holds) in `ts:syntax_part` (RFD0018).
fn syntax(
    cx: &mut Cx<'_, '_>,
    node: NodeId,
    kind: &str,
    span: Span,
    parts: &[(&str, &str, Span, u32)],
) {
    let site = cx.id(node, Kind::Construct);
    let within = cx.within(node);
    cx.put_at("ts:syntax", &[&site, &within, kind], span);
    for &(role, node, at, children) in parts {
        let written = cx.text(at).trim_end();
        let text = if written.contains('\n') {
            String::new()
        } else {
            written.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let mut tuple = vec![cx.out.str(&site), cx.out.str(role), cx.out.str(node)];
        tuple.push(cx.out.str(&text));
        tuple.push(children.into());
        cx.out.row("ts:syntax_part", tuple);
    }
}

fn function_node(cx: &mut Cx<'_, '_>, kind: AstKind<'_>) {
    let (node, span) = (kind.node_id(), kind.span());
    match kind {
        AstKind::Function(f) => {
            let kind = match cx.nodes.parent_kind(node) {
                AstKind::MethodDefinition(method) => method_kind(method),
                _ => "function",
            };
            let returns = f.return_type.as_deref();
            function(cx, node, kind, &f.params, returns, span);
        }
        AstKind::ArrowFunctionExpression(arrow) => arrow_function(cx, arrow),
        AstKind::TSMethodSignature(m) => {
            function(
                cx,
                node,
                "signature",
                &m.params,
                m.return_type.as_deref(),
                span,
            );
        }
        AstKind::TSCallSignatureDeclaration(c) => {
            function(
                cx,
                node,
                "signature",
                &c.params,
                c.return_type.as_deref(),
                span,
            );
        }
        AstKind::TSConstructSignatureDeclaration(c) => {
            function(
                cx,
                node,
                "signature",
                &c.params,
                c.return_type.as_deref(),
                span,
            );
        }
        AstKind::TSFunctionType(f) => {
            function(cx, node, "signature", &f.params, Some(&f.return_type), span);
        }
        AstKind::TSConstructorType(c) => {
            function(cx, node, "signature", &c.params, Some(&c.return_type), span);
        }
        _ => {}
    }
}

fn arrow_function(cx: &mut Cx<'_, '_>, arrow: &ArrowFunctionExpression<'_>) {
    let node = arrow.node_id();
    let returns = arrow.return_type.as_deref();
    let id = function(cx, node, "arrow", &arrow.params, returns, arrow.span);
    if let Some(value) = arrow.get_expression() {
        let value = cx.expression(value);
        cx.put("ts:return", &[&id, &value]);
    }
}

fn method_kind(method: &MethodDefinition<'_>) -> &'static str {
    use oxc_ast::ast::MethodDefinitionKind;
    match method.kind {
        MethodDefinitionKind::Constructor => "constructor",
        MethodDefinitionKind::Method => "method",
        MethodDefinitionKind::Get => "getter",
        MethodDefinitionKind::Set => "setter",
    }
}

/// A function: where it is, its parameters and its declared return type.
fn function(
    cx: &mut Cx<'_, '_>,
    node: NodeId,
    kind: &str,
    params: &FormalParameters<'_>,
    returns: Option<&TSTypeAnnotation<'_>>,
    span: Span,
) -> String {
    let id = cx.id(node, Kind::Function);
    let within = cx.within(node);
    cx.put_at("ts:function", &[&id, &within, kind], span);
    for (at, param) in params.items.iter().enumerate() {
        let ty = param.type_annotation.as_deref();
        let init = param.initializer.as_deref();
        parameter(cx, &id, at, &param.pattern, ty, init);
    }
    if let Some(rest) = &params.rest {
        let ty = rest.type_annotation.as_deref();
        let binding = parameter(cx, &id, params.items.len(), &rest.rest.argument, ty, None);
        cx.put("ts:rest_param", &[&id, &binding]);
    }
    if let Some(returns) = returns {
        let ty = cx.ty(&returns.type_annotation);
        cx.put("ts:returns", &[&id, &ty]);
    }
    id
}

/// Parameter `at` of `function`, and its binding: its own, or, for a pattern (or a
/// signature's name, which binds nothing), one named by the function and its place.
fn parameter(
    cx: &mut Cx<'_, '_>,
    function: &str,
    at: usize,
    pattern: &BindingPattern<'_>,
    ty: Option<&TSTypeAnnotation<'_>>,
    init: Option<&Expression<'_>>,
) -> String {
    let (named, default) = match pattern {
        BindingPattern::AssignmentPattern(assigned) => (&assigned.left, Some(&assigned.right)),
        pattern => (pattern, None),
    };
    let bound = match named {
        BindingPattern::BindingIdentifier(id) => bound(cx, id),
        _ => None,
    };
    let binding = bound.unwrap_or_else(|| {
        let binding = format!("{function}~({at})");
        let name = cx.text(named.span());
        cx.put_at(
            "ts:binding",
            &[&binding, function, "param", name],
            named.span(),
        );
        binding
    });
    cx.number("ts:param", function, at, &binding);
    typed(cx, &binding, ty, init.or(default));
    binding
}

/// A function's `this: T`: a binding of its own, apart from its parameters' positions.
fn this_parameter(cx: &mut Cx<'_, '_>, this: &TSThisParameter<'_>) {
    let function = cx.id(cx.nodes.parent_id(this.node_id()), Kind::Function);
    let binding = format!("{function}~this");
    cx.put_at(
        "ts:binding",
        &[&binding, &function, "this", "this"],
        this.this_span,
    );
    cx.put("ts:this_param", &[&function, &binding]);
    typed(cx, &binding, this.type_annotation.as_deref(), None);
}

fn bound(cx: &Cx<'_, '_>, id: &BindingIdentifier<'_>) -> Option<String> {
    let symbol = id.symbol_id.get()?;
    cx.ids.binding(symbol).map(str::to_owned)
}

/// A binding's declared type and its value.
fn typed(
    cx: &mut Cx<'_, '_>,
    binding: &str,
    ty: Option<&TSTypeAnnotation<'_>>,
    init: Option<&Expression<'_>>,
) {
    if let Some(ty) = ty {
        let ty = cx.ty(&ty.type_annotation);
        cx.put("ts:binding_type", &[binding, &ty]);
    }
    if let Some(init) = init {
        let init = cx.expression(init);
        cx.put("ts:binding_init", &[binding, &init]);
    }
}

fn variable(cx: &mut Cx<'_, '_>, declarator: &VariableDeclarator<'_>) {
    let BindingPattern::BindingIdentifier(id) = &declarator.id else {
        if let Some(init) = &declarator.init {
            let init = cx.expression(init);
            for id in declarator.id.get_binding_identifiers() {
                if let Some(binding) = bound(cx, id) {
                    cx.put("ts:destructures", &[&binding, &init]);
                }
            }
        }
        return;
    };
    if let Some(binding) = bound(cx, id) {
        let ty = declarator.type_annotation.as_deref();
        typed(cx, &binding, ty, declarator.init.as_ref());
    }
}

/// A class member: a binding named as its declaration is.
fn member(cx: &mut Cx<'_, '_>, node: NodeId, kind: &str, name: &str, span: Span) -> String {
    let id = cx.id(node, Kind::Expression);
    let within = cx.within(node);
    cx.put_at("ts:binding", &[&id, &within, kind, name], span);
    id
}

fn method_definition(cx: &mut Cx<'_, '_>, method: &MethodDefinition<'_>) {
    let name = key_name(cx, &method.key);
    member(
        cx,
        method.node_id(),
        method_kind(method),
        &name,
        method.span,
    );
}

fn property_definition(cx: &mut Cx<'_, '_>, property: &PropertyDefinition<'_>) {
    let name = key_name(cx, &property.key);
    let id = member(cx, property.node_id(), "field", &name, property.span);
    let ty = property.type_annotation.as_deref();
    typed(cx, &id, ty, property.value.as_ref());
}

fn accessor(cx: &mut Cx<'_, '_>, property: &AccessorProperty<'_>) {
    let name = key_name(cx, &property.key);
    let id = member(cx, property.node_id(), "accessor", &name, property.span);
    let ty = property.type_annotation.as_deref();
    typed(cx, &id, ty, property.value.as_ref());
}
