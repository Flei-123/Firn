// SPDX-License-Identifier: MPL-2.0
//! The one exhaustiveness check (SPEC 6.3). A pattern matrix: one row per
//! unguarded arm, one column per value still to decide. A missing case is a
//! hard error.
//!
//! Twin: lib/firnc1/matchcover.fi.

use crate::diag::{Diag, Span};
use crate::match_pattern::{Pattern, NONE, SOME};
use crate::match_shape::{shape_of_column, TagSlot};
use crate::sema_match::{EnumDef, VariantDef};
use crate::types::{Type, TypeCtx};

type Rows = Vec<Vec<Pattern>>;

/// Splits `A | B` in the first column into one row each and drops the name of `n @ p`.
fn normalize(rows: Rows) -> Rows {
    let mut out = Vec::new();
    for mut row in rows {
        match &row[0] {
            Pattern::Or(alts, _) => {
                for alt in alts {
                    let mut r = vec![alt.clone()];
                    r.extend_from_slice(&row[1..]);
                    out.extend(normalize(vec![r]));
                }
            }
            Pattern::At { sub, .. } => {
                row[0] = (**sub).clone();
                out.extend(normalize(vec![row]));
            }
            _ => out.push(row),
        }
    }
    out
}

/// The rows that accept a value built by `v`, its fields unfolded into columns.
fn specialize(rows: &Rows, v: &VariantDef) -> Rows {
    let arity = v.fields.len();
    let mut out = Vec::new();
    for row in rows {
        let mut head = match &row[0] {
            Pattern::Variant { vname, subs, .. } if *vname == v.name => subs.clone(),
            p if p.is_irrefutable() && !matches!(p, Pattern::Variant { .. }) => Vec::new(),
            _ => continue,
        };
        head.resize(arity, Pattern::Wild(Span::none()));
        head.extend_from_slice(&row[1..]);
        out.push(head);
    }
    out
}

/// The rows that accept any value the earlier columns have not named.
fn default_rows(rows: &Rows, accepts: impl Fn(&Pattern) -> bool) -> Rows {
    rows.iter().filter(|row| accepts(&row[0])).map(|row| row[1..].to_vec()).collect()
}

pub(crate) fn covers_all(tcx: &TypeCtx, rows: Rows, tys: &[Type]) -> bool {
    let Some((first, rest)) = tys.split_first() else {
        return !rows.is_empty();
    };
    if rows.is_empty() {
        return false;
    }
    if rows.iter().any(|row| row.iter().all(Pattern::is_irrefutable)) {
        return true;
    }
    let rows = normalize(rows);
    if let Some(covered) = crate::match_seq::covers(tcx, &rows, rest) {
        return covered;
    }
    if let Some(def) = shape_of_column(tcx, first, rows.iter().map(|r| &r[0])) {
        return def.variants.iter().all(|v| variant_covered(tcx, &rows, v, rest));
    }
    if matches!(first, Type::Bool) {
        return [true, false].iter().all(|want| {
            let fits = |p: &Pattern| matches!(p, Pattern::Bool(x, _) if x == want) || p.is_irrefutable();
            covers_all(tcx, default_rows(&rows, fits), rest)
        });
    }
    covers_all(tcx, default_rows(&rows, Pattern::is_irrefutable), rest)
}

fn variant_covered(tcx: &TypeCtx, rows: &Rows, v: &VariantDef, rest: &[Type]) -> bool {
    let mut tys = v.fields.clone();
    tys.extend_from_slice(rest);
    covers_all(tcx, specialize(rows, v), &tys)
}

fn error(span: Span, msg: String, note: String) -> Diag {
    Diag { msg, span, label: "here".to_string(), note: Some(note), help: None }
}

/// The constructors of `def` that no row covers, as they are written.
fn missing_variants(tcx: &TypeCtx, rows: &Rows, def: &EnumDef) -> Vec<String> {
    let option = matches!(&def.tag_slot, Some(TagSlot { ty: Type::Bool, .. }));
    def.variants
        .iter()
        .filter(|v| !variant_covered(tcx, rows, v, &[]))
        .map(|v| match v.name.as_str() {
            SOME if option => "Some(..)".to_string(),
            NONE if option => NONE.to_string(),
            name => crate::errors::pattern::variant_label(&def.name, name),
        })
        .collect()
}

fn missing_variant_error(span: Span, missing: &[String]) -> Diag {
    let list = missing.join(", ");
    let what = if missing.len() == 1 {
        format!("the variant {} is", list)
    } else {
        format!("the variants {} are", list)
    };
    error(
        span,
        format!("'match' is not exhaustive: {} not covered", what),
        format!("add an arm '{} => {{ }}' or '_ => {{ }}'", missing[0]),
    )
}

/// The message for a value of type `ty` that the rows do not cover completely.
fn report(tcx: &TypeCtx, rows: &Rows, ty: &Type, span: Span) -> Diag {
    let catch_all = "add '_ => { }'".to_string();
    let heads = rows.iter().map(|r| &r[0]);
    let enum_def = match ty {
        Type::Struct(i) => crate::sema_match::enum_by_struct(*i),
        _ => None,
    };
    if let Some(def) = enum_def.or_else(|| shape_of_column(tcx, ty, heads).filter(|d| d.tag_slot.is_some())) {
        return missing_variant_error(span, &missing_variants(tcx, rows, &def));
    }
    if *ty == Type::Bool {
        let missing: Vec<&str> = [true, false]
            .iter()
            .filter(|want| !rows.iter().any(|r| r[0].alternatives().iter().any(|p| matches!(p, Pattern::Bool(x, _) if x == *want))))
            .map(|want| if *want { "true" } else { "false" })
            .collect();
        let msg = format!("'match' is not exhaustive: the arm {} is missing", missing.join(" and "));
        return error(span, msg, "add the missing arm or '_ => { }'".to_string());
    }
    let msg = if crate::value_eq::tuple_fields(tcx, ty).is_some() {
        "'match' over a tuple is not exhaustive: some combination of values is not covered".to_string()
    } else if ty.is_concrete_int() || *ty == Type::Char || crate::strtype::is_str_like(ty) {
        format!("'match' over {} is not exhaustive: an arm for all remaining values is missing", tcx.name_of(ty))
    } else {
        format!("'match' over {} is not exhaustive: some values are not covered", tcx.name_of(ty))
    };
    error(span, msg, catch_all)
}

/// Do the patterns cover every value of `ty`? `Err` names what is missing.
pub(crate) fn check_exhaustive(tcx: &TypeCtx, ty: &Type, patterns: Vec<&Pattern>, span: Span) -> Result<(), Diag> {
    let rows: Rows = normalize(patterns.into_iter().map(|p| vec![p.clone()]).collect());
    if covers_all(tcx, rows.clone(), std::slice::from_ref(ty)) {
        return Ok(());
    }
    Err(report(tcx, &rows, ty, span))
}
