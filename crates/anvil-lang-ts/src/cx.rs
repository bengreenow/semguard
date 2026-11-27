//! What reading a file's syntax into facts needs: where to write them, the names of
//! what's in it, and its semantic model.

use anvil_graph::FactValue;
use oxc_ast::AstKind;
use oxc_ast::ast::{ChainElement, Comment, Expression, TSType};
use oxc_semantic::{AstNodes, Scoping};
use oxc_span::{GetSpan, Span};
use oxc_syntax::node::NodeId;
use rustc_hash::FxHashMap;

use crate::ids::{Ids, Kind, is_function};
use crate::out::Out;

pub(crate) struct Cx<'s, 'a> {
    pub(crate) out: &'s mut Out,
    pub(crate) ids: Ids,
    pub(crate) scoping: &'s Scoping,
    pub(crate) nodes: &'s AstNodes<'a>,
    source: &'a str,
    /// Each comment that leads a token, by where the token starts: where it starts, and
    /// its text.
    leading: FxHashMap<u32, Vec<(u32, &'a str)>>,
}

impl<'s, 'a> Cx<'s, 'a> {
    pub(crate) fn new(
        out: &'s mut Out,
        ids: Ids,
        scoping: &'s Scoping,
        nodes: &'s AstNodes<'a>,
    ) -> Self {
        let program = nodes.program();
        let source = program.source_text;
        let mut leading: FxHashMap<u32, Vec<(u32, &'a str)>> = FxHashMap::default();
        for comment in program.comments.iter().filter(|c| c.is_leading()) {
            leading
                .entry(comment.attached_to)
                .or_default()
                .push((comment.span.start, content(source, comment)));
        }
        Self {
            out,
            ids,
            scoping,
            nodes,
            source,
            leading,
        }
    }

    pub(crate) fn id(&mut self, node: NodeId, kind: Kind) -> String {
        self.ids.node(self.nodes, node, kind)
    }

    /// The name of an expression, through parentheses, `!` and `?.`, which change
    /// nothing a rule asks of it.
    pub(crate) fn expression(&mut self, expression: &Expression<'_>) -> String {
        let node = expression_node(expression);
        let kind = if is_function(self.nodes.kind(node)) {
            Kind::Function
        } else {
            Kind::Expression
        };
        self.id(node, kind)
    }

    /// The name of a type, through parentheses.
    pub(crate) fn ty(&mut self, ty: &TSType<'_>) -> String {
        self.id(type_node(ty), Kind::Type)
    }

    /// The function a node is written in, or the file.
    pub(crate) fn within(&mut self, node: NodeId) -> String {
        self.ids.within(self.nodes, node)
    }

    pub(crate) fn line(&self, span: Span) -> u32 {
        self.out.line_of(span.start)
    }

    pub(crate) fn text(&self, span: Span) -> &'a str {
        span.source_text(self.source)
    }

    /// The comments that lead a node, or a node it starts, up to its statement.
    pub(crate) fn comments_before(&self, node: NodeId) -> Vec<&'a str> {
        let mut starts = vec![self.nodes.kind(node).span().start];
        for ancestor in self.nodes.ancestor_ids(node) {
            let kind = self.nodes.kind(ancestor);
            if matches!(kind, AstKind::Program(_)) {
                break;
            }
            starts.push(kind.span().start);
            if owns_comments(kind) {
                let parent = self.nodes.parent_kind(ancestor);
                if matches!(
                    parent,
                    AstKind::ExportDeclaration(_) | AstKind::ExportNamedDeclaration(_)
                ) {
                    starts.push(parent.span().start);
                }
                break;
            }
        }
        starts.dedup();
        starts
            .iter()
            .filter_map(|start| self.leading.get(start))
            .flatten()
            .map(|(_, text)| *text)
            .collect()
    }

    /// Where each comment that leads what starts at `start` starts.
    pub(crate) fn leading_at(&self, start: u32) -> impl Iterator<Item = u32> + '_ {
        self.leading
            .get(&start)
            .into_iter()
            .flatten()
            .map(|(at, _)| *at)
    }

    pub(crate) fn source(&self) -> &'a str {
        self.source
    }

    /// A row of strings.
    pub(crate) fn put(&mut self, relation: &'static str, columns: &[&str]) {
        let tuple = columns.iter().map(|c| self.out.str(c)).collect();
        self.out.row(relation, tuple);
    }

    /// A row of strings, then the file and line of `span`.
    pub(crate) fn put_at(&mut self, relation: &'static str, columns: &[&str], span: Span) {
        let line = self.line(span);
        self.put_line(relation, columns, line);
    }

    /// A row of strings, then the file and `line`.
    pub(crate) fn put_line(&mut self, relation: &'static str, columns: &[&str], line: u32) {
        let mut tuple: Vec<FactValue> = columns.iter().map(|c| self.out.str(c)).collect();
        tuple.push(self.out.path());
        tuple.push(line.into());
        self.out.row(relation, tuple);
    }

    pub(crate) fn number(&mut self, relation: &'static str, a: &str, n: usize, b: &str) {
        let n = u32::try_from(n).unwrap_or(u32::MAX);
        let tuple = vec![self.out.str(a), n.into(), self.out.str(b)];
        self.out.row(relation, tuple);
    }
}

/// The statements a comment written before them documents, as anti-slop's
/// `require-safety-comment-for-type-assertion` has them.
fn owns_comments(kind: AstKind<'_>) -> bool {
    matches!(
        kind,
        AstKind::ExpressionStatement(_)
            | AstKind::PropertyDefinition(_)
            | AstKind::ReturnStatement(_)
            | AstKind::ThrowStatement(_)
            | AstKind::VariableDeclaration(_)
    )
}

fn content<'a>(source: &'a str, comment: &Comment) -> &'a str {
    comment.content_span().source_text(source)
}

pub(crate) fn expression_node(expression: &Expression<'_>) -> NodeId {
    match expression {
        Expression::ParenthesizedExpression(inner) => expression_node(&inner.expression),
        Expression::TSNonNullExpression(inner) => expression_node(&inner.expression),
        Expression::ChainExpression(chain) => chain_node(&chain.expression),
        expression => expression.node_id(),
    }
}

pub(crate) fn chain_node(element: &ChainElement<'_>) -> NodeId {
    match element {
        ChainElement::CallExpression(call) => call.node_id(),
        ChainElement::TSNonNullExpression(inner) => expression_node(&inner.expression),
        ChainElement::ComputedMemberExpression(member) => member.node_id(),
        ChainElement::StaticMemberExpression(member) => member.node_id(),
        ChainElement::PrivateFieldExpression(member) => member.node_id(),
    }
}

pub(crate) fn type_node(ty: &TSType<'_>) -> NodeId {
    match ty {
        TSType::TSParenthesizedType(inner) => type_node(&inner.type_annotation),
        ty => ty.node_id(),
    }
}
