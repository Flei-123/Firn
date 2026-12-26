// SPDX-License-Identifier: MPL-2.0
//! The constructor view of a type: what a pattern can take apart. Enums,
//! tuples, structs and options all look like an enum here, so that checking,
//! coverage and lowering know one case only. A new kind of constructed value
//! (an error union with data) is one more branch of `shape_for`.
//!
//! Twin: the `shape_*` functions of lib/firnc1.

use crate::diag::Span;
use crate::match_pattern::{Pattern, NONE, PLAIN, SOME};
use crate::sema_match::{enum_by_struct, EnumDef, VariantDef};
use crate::types::{Type, TypeCtx};

/// Where the constructor number of a value lies; `None` = only one constructor.
#[derive(Clone, Debug)]
pub(crate) struct TagSlot {
    pub(crate) offset: u64,
    pub(crate) ty: Type,
}

fn variant(name: &str, tag: i128, fields: Vec<(Type, u64)>) -> VariantDef {
    VariantDef {
        name: name.to_string(),
        tag,
        field_tys: Vec::new(),
        offsets: fields.iter().map(|f| f.1).collect(),
        fields: fields.into_iter().map(|f| f.0).collect(),
    }
}

/// The view of `t` in which a constructor called `vname` is looked up.
/// `Some`/`None` see a struct with `has: bool` and `val` as an option, every
/// other constructor sees the struct itself.
pub(crate) fn shape_for(tcx: &TypeCtx, t: &Type, vname: &str) -> Option<EnumDef> {
    let Type::Struct(idx) = t else { return None };
    if let Some(def) = enum_by_struct(*idx) {
        return Some(def);
    }
    if crate::strtype::is_str_like(t) {
        return None;
    }
    let decl = tcx.structs.get(*idx)?;
    let (tag_slot, variants) = if vname == SOME || vname == NONE {
        let has = decl.fields.iter().find(|f| f.name == "has" && f.ty == Type::Bool)?;
        let val = decl.fields.iter().find(|f| f.name == "val")?;
        let slot = TagSlot { offset: has.offset, ty: Type::Bool };
        let some = variant(SOME, 1, vec![(val.ty.clone(), val.offset)]);
        (Some(slot), vec![variant(NONE, 0, Vec::new()), some])
    } else {
        let fields = decl.fields.iter().map(|f| (f.ty.clone(), f.offset)).collect();
        (None, vec![variant(PLAIN, 0, fields)])
    };
    Some(EnumDef {
        name: decl.name.clone(),
        base: None,
        span: Span::none(),
        variants,
        struct_idx: *idx,
        size: decl.size,
        align: decl.align,
        tag_slot,
    })
}

/// The view of `t` that a column of patterns asks for; `None` if no pattern
/// of the column takes the value apart.
pub(crate) fn shape_of_column<'a>(tcx: &TypeCtx, t: &Type, heads: impl Iterator<Item = &'a Pattern>) -> Option<EnumDef> {
    shape_for(tcx, t, first_constructor(heads)?)
}

fn first_constructor<'a>(heads: impl Iterator<Item = &'a Pattern>) -> Option<&'a str> {
    heads.flat_map(|p| p.alternatives()).find_map(|p| match p {
        Pattern::Variant { vname, .. } => Some(vname.as_str()),
        Pattern::At { sub, .. } => first_constructor(std::iter::once(&**sub)),
        _ => None,
    })
}
