use super::state::{Cause, Entry};
use super::Finding;
use crate::diag::Span;

fn at(sp: Span) -> String {
    format!("{}:{}", sp.line, sp.col)
}

fn root(en: &Entry) -> &str {
    en.origin.owner.split('.').next().unwrap_or(&en.origin.owner)
}

fn after_inout(en: &Entry, noun: &str, span: Span, lent: Span) -> Finding {
    let (p, a) = (&en.name, root(en));
    Finding {
        span,
        msg: format!("the {noun} '{p}' is used after '{a}' was passed as 'inout'"),
        note: format!(
            "'{p}' points into '{a}' ('&{a}' at {}); 'inout {a}' at {} lets the callee change or reuse it, so the pointer may be stale",
            at(en.origin.take),
            at(lent)
        ),
        help: format!("finish with '{p}' before 'inout {a}', or take the address again after the call"),
    }
}

/// A pointer or view is used although its target may be gone (B1, B5).
/// A closure of `std.thread.spawn` captured a view.
pub(super) fn sent_view(en: &Entry, span: Span) -> Finding {
    let (p, a) = (&en.name, root(en));
    Finding {
        span,
        msg: format!("'{p}' looks into '{a}' and cannot be sent to another thread"),
        note: format!("the thread may outlive '{a}' (the view was taken at {})", at(en.origin.take)),
        help: "give the thread a value of its own, or borrow inside 'thread.scope'".to_string(),
    }
}

pub(super) fn stale_use(en: &Entry, span: Span, ended: Span, cause: Cause, is_view: bool) -> Finding {
    let noun = if is_view { "view" } else { "raw pointer" };
    let (what, why) = match cause {
        Cause::Inout => return after_inout(en, noun, span, ended),
        Cause::Freed => ("was freed", "gives the buffer back"),
        Cause::Grown => ("could grow", "can move the buffer to a new address"),
        Cause::Moved => ("was moved", "hands the buffer to a new owner, who can free or move it"),
    };
    let (p, a) = (&en.name, &en.origin.owner);
    Finding {
        span,
        msg: format!("the {noun} '{p}' is used after '{a}' {what}"),
        note: format!("'{p}' points into the buffer of '{a}' (taken at {}); line {} {why}", at(en.origin.take), at(ended)),
        help: format!("finish with '{p}' first, take it again afterwards, or copy the data"),
    }
}

pub(super) fn pointer_beside_inout(en: &Entry, span: Span, lent: Span) -> Finding {
    let (p, a) = (&en.name, root(en));
    Finding {
        span,
        msg: format!("the raw pointer '{p}' points into '{a}', which is also passed as 'inout' in this call"),
        note: format!(
            "'{p}' was taken from '&{a}' at {}; 'inout {a}' at {} must be the only way to reach it",
            at(en.origin.take),
            at(lent)
        ),
        help: "pass only the pointer, or only 'inout', not both".to_string(),
    }
}
