// SPDX-License-Identifier: MPL-2.0
use crate::ast::{Expr, ExprKind};

const PARSE_TYPES: [&str; 7] = ["i32", "i64", "u32", "u64", "f32", "f64", "bool"];
const PLAIN_NAME: &str = "method parse";
const CHECKED_NAME: &str = "method parse_checked";

pub(crate) fn is_parse_type(name: &str) -> bool {
    PARSE_TYPES.contains(&crate::types::canon_name(name))
}

pub(crate) fn route_checked(mut e: Expr) -> Expr {
    if let ExprKind::Call(name, args, _) = &mut e.kind {
        let on_type = matches!(args.first(), Some(Expr { kind: ExprKind::Ident(ty), .. }) if is_parse_type(ty));
        if name == PLAIN_NAME && on_type {
            *name = CHECKED_NAME.to_string();
        }
    }
    e
}

const PARSE_MEMBERS: [&str; 3] = ["parse", "parse_checked", "try_parse"];
pub(crate) const PARSE_MODULE: &str = "parse";

pub(crate) fn calls_type_parse(b: &[u8]) -> bool {
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'.' {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < b.len() && crate::prelude::is_ident_byte(b[end]) {
            end += 1;
        }
        let member_ok = crate::prelude::next_non_space(b, end) == Some(b'(') && PARSE_MEMBERS.iter().any(|m| m.as_bytes() == &b[start..end]);
        if member_ok && receiver_is_parse_type(b, i) {
            return true;
        }
        i = end.max(i + 1);
    }
    false
}

fn receiver_is_parse_type(b: &[u8], dot: usize) -> bool {
    let mut start = dot;
    while start > 0 && crate::prelude::is_ident_byte(b[start - 1]) {
        start -= 1;
    }
    std::str::from_utf8(&b[start..dot]).is_ok_and(is_parse_type)
}
