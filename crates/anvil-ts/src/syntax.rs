//! A file's syntax as facts: its expressions (`values`, `repeated`), what it declares
//! and its functions (`bindings`), its types (`types`), its statements (`statements`)
//! its identifiers (`identifiers`) and its comments (`comments`), each named as `ids`
//! has it.

use oxc_ast::AstKind;
use oxc_ast::ast::{Expression, Program, SimpleAssignmentTarget, TSType};
use oxc_ast_visit::Visit;
use oxc_ast_visit::walk::{walk_expression, walk_simple_assignment_target, walk_ts_type};
use oxc_semantic::{AstNodes, Scoping};
use oxc_span::GetSpan;

use crate::cx::Cx;
use crate::ids::{Ids, Known};
use crate::out::Out;
use crate::repeated::Repeats;
use crate::statements::Blocks;
use crate::types::Expansions;
use crate::{bindings, comments, identifiers, statements, types, values};

/// The syntax facts of the file at `path`, given what its extraction already named.
pub(crate) fn extract(
    out: &mut Out,
    known: Known,
    scoping: &Scoping,
    nodes: &AstNodes<'_>,
    program: &Program<'_>,
) {
    let path = out.path.to_string();
    let ids = Ids::new(known, &path, nodes, scoping);
    let mut cx = Cx::new(out, ids, scoping, nodes);
    bindings::symbols(&mut cx);
    comments::file(&mut cx);
    let mut walker = Walker {
        cx,
        expansions: Expansions::default(),
        blocks: Blocks::default(),
        repeats: Repeats::default(),
    };
    walker.visit_program(program);
    let Walker {
        mut cx, repeats, ..
    } = walker;
    repeats.put(&mut cx);
}

struct Walker<'s, 'a> {
    cx: Cx<'s, 'a>,
    expansions: Expansions,
    blocks: Blocks,
    repeats: Repeats<'a>,
}

impl<'a> Visit<'a> for Walker<'_, '_> {
    fn enter_node(&mut self, kind: AstKind<'a>) {
        bindings::node(&mut self.cx, kind);
        types::node(&mut self.cx, kind);
        statements::node(&mut self.cx, &mut self.blocks, kind);
        identifiers::node(&mut self.cx, kind);
    }

    fn visit_expression(&mut self, expression: &Expression<'a>) {
        if let Some(written) = values::expression(&mut self.cx, expression) {
            let text = self.cx.text(written.span);
            self.repeats
                .note(written.id, written.kind, text, written.span);
        }
        walk_expression(self, expression);
    }

    fn visit_simple_assignment_target(&mut self, target: &SimpleAssignmentTarget<'a>) {
        values::assertion_target(&mut self.cx, target);
        walk_simple_assignment_target(self, target);
    }

    fn visit_ts_type(&mut self, ty: &TSType<'a>) {
        if let Some(id) = types::ty(&mut self.cx, &mut self.expansions, ty) {
            let text = self.cx.text(ty.span());
            self.repeats.note_type(id, text, ty.span());
        }
        walk_ts_type(self, ty);
    }
}
