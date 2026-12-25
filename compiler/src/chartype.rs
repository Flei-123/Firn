// SPDX-License-Identifier: MPL-2.0
//! The type rules of `char`: how a character literal is typed and which casts exist.

use crate::ast::Expr;
use crate::diag::Span;
use crate::sema::Checker;
use crate::types::Type;

/// Is the integer expression at `span` a `char` here? A character literal takes an integer
/// type when the context asks for one, otherwise it is a `char`.
pub(crate) fn literal_is_char(span: Span, hint: Option<&Type>) -> bool {
    let context_decides = matches!(hint, Some(t) if t.is_concrete_int() || matches!(t, Type::Bool | Type::Error));
    !context_decides && crate::charlit::is_noted(span)
}

/// The context type of the operand of `x as char`: a plain number literal is an octet.
pub(crate) fn cast_source_hint(inner: &Expr) -> Option<Type> {
    if crate::charlit::is_noted(inner.span) {
        None
    } else {
        Some(Type::U8)
    }
}

/// `x as char` and `c as T`. Returns the result type.
pub(crate) fn check_cast(ck: &mut Checker, span: Span, src: &Type, dst: &Type) -> Type {
    let allowed = match (src, dst) {
        (Type::Char | Type::U8, Type::Char) => true,
        (Type::Char, d) => d.is_concrete_int(),
        _ => false,
    };
    if allowed {
        return dst.clone();
    }
    let message = format!(
        "conversion from {} to {} is not allowed",
        ck.tcx.name_of(src),
        ck.tcx.name_of(dst)
    );
    if *dst == Type::Char && src.is_concrete_int() {
        ck.dg.error_note(span, message, "not every number is a character; use 'char.from_u32(n)', which returns Option[char]");
    } else {
        ck.dg.error(span, message);
    }
    Type::Error
}
