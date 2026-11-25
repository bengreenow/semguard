//! Every identifier as it's written, for rules about names.
//!
//! - `ts:identifier(Name, Role, File, Line)`: each identifier, by its role: `binding`
//!   (it declares `Name`), `reference` (to a value or a type), `member` (`b` in `a.b`
//!   and `#b` in `a.#b`: a member another value owns), `name` (a key, a specifier's
//!   name, the right of `A.B` in a type), `label`, `private` (a class's own `#b`) or
//!   `jsx`. A private name is without its `#`.

use oxc_ast::AstKind;
use oxc_span::Span;

use crate::cx::Cx;

/// The fact of a node that's an identifier.
pub(crate) fn node(cx: &mut Cx<'_, '_>, kind: AstKind<'_>) {
    let (name, span, role): (&str, Span, &str) = match kind {
        AstKind::IdentifierReference(id) => (&id.name, id.span, "reference"),
        AstKind::BindingIdentifier(id) => (&id.name, id.span, "binding"),
        AstKind::LabelIdentifier(id) => (&id.name, id.span, "label"),
        AstKind::IdentifierName(id) => {
            let member = matches!(
                cx.nodes.parent_kind(id.node_id()),
                AstKind::StaticMemberExpression(_)
            );
            (&id.name, id.span, if member { "member" } else { "name" })
        }
        AstKind::PrivateIdentifier(id) => {
            let member = matches!(
                cx.nodes.parent_kind(id.node_id()),
                AstKind::PrivateFieldExpression(_)
            );
            (&id.name, id.span, if member { "member" } else { "private" })
        }
        AstKind::JSXIdentifier(id) => (&id.name, id.span, "jsx"),
        _ => return,
    };
    cx.put_at("ts:identifier", &[name, role], span);
}
