//! How some code is written, for rules about style (`rust:syntax`): what `extract` asks
//! of the nodes it visits.

use syn::{Expr, Pat, Stmt};

use crate::summary::SyntaxKind;

/// How a struct expression's rest is filled: from its type's default, or another value.
pub fn base(rest: &Expr) -> SyntaxKind {
    if is_default_call(rest) {
        SyntaxKind::DefaultBase
    } else {
        SyntaxKind::StructBase
    }
}

/// `Default::default()`, `T::default()` or `<T>::default()`.
fn is_default_call(expr: &Expr) -> bool {
    let Expr::Call(call) = expr else {
        return false;
    };
    let Expr::Path(path) = &*call.func else {
        return false;
    };
    call.args.is_empty()
        && path
            .path
            .segments
            .last()
            .is_some_and(|s| s.ident == "default")
}

/// An `if let` whose body is only another `if let`, neither with an `else`: a chain
/// (`if let A = a && let B = b`) written as two.
pub fn nested_if_let(expr: &syn::ExprIf) -> bool {
    if expr.else_branch.is_some() || !matches!(&*expr.cond, Expr::Let(_)) {
        return false;
    }
    let [only] = expr.then_branch.stmts.as_slice() else {
        return false;
    };
    let Stmt::Expr(Expr::If(inner), _) = only else {
        return false;
    };
    inner.else_branch.is_none() && matches!(&*inner.cond, Expr::Let(_))
}

/// What a `let` is like: annotated with its type, with an `else`, both or neither.
pub fn local(local: &syn::Local) -> impl Iterator<Item = SyntaxKind> {
    let typed = matches!(local.pat, Pat::Type(_)).then_some(SyntaxKind::LetType);
    let diverges = local
        .init
        .as_ref()
        .and_then(|init| init.diverge.as_ref())
        .map(|_| SyntaxKind::LetElse);
    typed.into_iter().chain(diverges)
}
