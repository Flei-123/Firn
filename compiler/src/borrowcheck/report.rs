use super::path::ELEMENT;
use super::state::{Cause, Entry};
use super::Finding;
use crate::diag::Span;

fn at(sp: Span) -> String {
    format!("{}:{}", sp.line, sp.col)
}

/// `names.[].s` as the program spells it.
pub(super) fn display(name: &str) -> String {
    name.replace(ELEMENT, "")
}

fn root(owner: &str) -> &str {
    owner.split('.').next().unwrap_or(owner)
}

fn after_inout(p: &str, a: &str, noun: &str, span: Span, take: Span, lent: Span) -> Finding {
    let a = root(a);
    Finding {
        span,
        msg: format!("the {noun} '{p}' is used after '{a}' was passed as 'inout'"),
        note: format!(
            "'{p}' points into '{a}' ('&{a}' at {}); 'inout {a}' at {} lets the callee change or reuse it, so the pointer may be stale",
            at(take),
            at(lent)
        ),
        help: format!("finish with '{p}' before 'inout {a}', or take the address again after the call"),
    }
}

/// What happened to the owner, and what that does to a view into it.
fn what_happened(cause: Cause) -> (&'static str, &'static str) {
    match cause {
        Cause::Inout => ("was passed as 'inout'", "lets the callee change or reuse it"),
        Cause::Freed => ("was freed", "gives the buffer back"),
        Cause::Grown => ("could grow", "can move the buffer to a new address"),
        Cause::Moved => ("was moved", "hands the buffer to a new owner, who can free or move it"),
        Cause::Left => ("left its scope", "ends its life"),
    }
}

/// A closure of `std.thread.spawn` captured a view.
pub(super) fn sent_view(en: &Entry, owner: &str, span: Span) -> Finding {
    let p = display(&en.name);
    Finding {
        span,
        msg: format!("'{p}' looks into '{owner}' and cannot be sent to another thread"),
        note: format!("the thread may outlive '{owner}' (the view was taken at {})", at(en.origin.take)),
        help: "give the thread a value of its own, or borrow inside 'thread.scope'".to_string(),
    }
}

/// A pointer or view is used although its target may be gone (B1, B5).
pub(super) fn stale_use(en: &Entry, owner: &str, span: Span, ended: Span, cause: Cause, noun: &str) -> Finding {
    let p = display(&en.name);
    if p.starts_with(crate::forloop::ITERATOR) {
        return walked(owner, en.origin.take, ended, cause);
    }
    if cause == Cause::Inout {
        return after_inout(&p, owner, noun, span, en.origin.take, ended);
    }
    let (what, why) = what_happened(cause);
    Finding {
        span,
        msg: format!("the {noun} '{p}' is used after '{owner}' {what}"),
        note: format!("'{p}' points into '{owner}' (taken at {}); line {} {why}", at(en.origin.take), at(ended)),
        help: format!("finish with '{p}' first, take it again afterwards, or copy the data"),
    }
}

/// A `for` over a collection looks into it until the loop ends.
pub(super) fn walked(owner: &str, start: Span, ended: Span, cause: Cause) -> Finding {
    let (what, why) = what_happened(cause);
    Finding {
        span: ended,
        msg: format!("'{owner}' {what} while the loop walks it"),
        note: format!("the loop looks into '{owner}' (started at {}); this {why}", at(start)),
        help: "collect the new elements in a second list, or walk indices and read the length each time".to_string(),
    }
}

/// A view leaves the block or function that owns what it looks into.
pub(super) fn value_outlives(owner: &str, span: Span, ended: Span, cause: Cause) -> Finding {
    let (what, why) = what_happened(cause);
    Finding {
        span,
        msg: format!("the value given out here is used after '{owner}' {what}"),
        note: format!("it looks into '{owner}', which escapes its owner: line {} {why}", at(ended)),
        help: "give out a copy of the data, or let the caller own what it looks into".to_string(),
    }
}

/// Something that outlives the function holds a view of an owner that does not.
pub(super) fn stored_outlives(place: &str, owner: &str, span: Span, ended: Span, cause: Cause) -> Finding {
    let (what, why) = what_happened(cause);
    Finding {
        span,
        msg: format!("'{place}' is used after '{owner}' {what}"),
        note: format!("'{place}' keeps a view of '{owner}' beyond this function; line {} {why}", at(ended)),
        help: "store a copy of the data, or keep the owner as long as the place that looks into it".to_string(),
    }
}

pub(super) fn pointer_beside_inout(en: &Entry, span: Span, lent: Span) -> Finding {
    let (p, a) = (display(&en.name), root(&en.origin.owner));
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
