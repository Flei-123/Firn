// SPDX-License-Identifier: MPL-2.0
//! Registration of error sets and error unions at the type context, and the
//! enum views through which `match` and `drop` read them.

use super::{
    in_struct_phase, set_by_name, union_by_struct, ErrSet, UnionInfo, CODE_SIZE, REG, TY_PREFIX,
};
use crate::ast::TypeExpr;
use crate::sema::Checker;
use crate::sema_match::{enum_by_name, EnumDef, VariantDef};
use crate::types::{round_up, Field, Type};

/// `// HOOK fehlerunionen` in `sema::run` (after `declare_enums`, before
/// `collect_structs`): a set without data is a struct `{ __err: u32 }`; a set
/// with data is declared by `declare_enums` already.
pub(crate) fn declare_error_sets(ck: &mut Checker) {
    let sets: Vec<ErrSet> = REG.with(|r| r.borrow().sets.clone());
    for (i, set) in sets.iter().enumerate() {
        let idx = if set.has_data {
            ck.tcx.lookup(&set.name)
        } else {
            declare_plain_set(ck, set)
        };
        let Some(idx) = idx else { continue };
        REG.with(|r| {
            let mut reg = r.borrow_mut();
            if let Some(s) = reg.sets.get_mut(i) {
                s.struct_idx = idx;
            }
            reg.set_by_struct.insert(idx, i);
        });
    }
}

fn declare_plain_set(ck: &mut Checker, set: &ErrSet) -> Option<usize> {
    if ck.tcx.lookup(&set.name).is_some() {
        ck.dg
            .error(set.span, format!("type '{}' is already declared", set.name));
        return None;
    }
    let idx = ck.tcx.declare(&set.name);
    ck.tcx.set_fields(idx, vec![("__err".to_string(), Type::U32)]);
    Some(idx)
}

/// `// HOOK fehlerunionen` in `sema::resolve_ty_d`: resolves `E!T` and
/// creates the struct of the error union when needed.
pub(crate) fn hook_resolve_ty(ck: &mut Checker, te: &TypeExpr) -> Option<Type> {
    let (name, span) = match te {
        TypeExpr::Named(n, s) => (n.clone(), *s),
        _ => return None,
    };
    let idx: usize = name.strip_prefix(TY_PREFIX)?.parse().ok()?;
    let (set, set_span, inner) = REG.with(|r| r.borrow().pending.get(idx).cloned())?;
    let Some(info) = set_by_name(&set) else {
        ck.dg.error_note(
            set_span,
            format!("unknown error set '{}'", set),
            "an error set is declared with 'error Name { A, B }'",
        );
        return Some(Type::Error);
    };
    let val_ty = match &inner {
        TypeExpr::Tuple(elems, _) if elems.is_empty() => Type::Void,
        other => ck.resolve_ty(other),
    };
    if val_ty.is_error() {
        return Some(Type::Error);
    }
    // While `collect_structs` runs, neither struct nor enum layouts are
    // settled; the union would get a wrong size. Better a clear error than a
    // silent wrong layout (SPEC §14.1.fehlerunionen F10).
    if in_struct_phase() && (contains_struct(&val_ty) || info.has_data) {
        ck.dg.error_note(
            span,
            format!(
                "an error union over the success type '{}' cannot be the field type of a struct",
                ck.tcx.name_of(&val_ty)
            ),
            "as return, variable and parameter type it is allowed; inside a struct a pointer helps",
        );
        return Some(Type::Error);
    }
    Some(union_type(ck, &set, &val_ty).unwrap_or(Type::Error))
}

/// Does `t` contain a struct by value (pointers interrupt)?
fn contains_struct(t: &Type) -> bool {
    match t {
        Type::Struct(_) => true,
        Type::Array(e, _) => contains_struct(e),
        _ => false,
    }
}

/// Create or reuse the error union `set!val_ty` — also for modules that
/// produce one without it standing in the source text (`gc.rs`: `gc C{…}`
/// yields `AllocError!Gc[C]`). `None` when the error set does not exist or
/// has no layout yet.
pub(crate) fn union_type(ck: &mut Checker, set: &str, val_ty: &Type) -> Option<Type> {
    let info = set_by_name(set)?;
    let name = format!("{}!{}", set, ck.tcx.name_of(val_ty));
    if let Some(idx) = ck.tcx.lookup(&name) {
        return Some(Type::Struct(idx));
    }
    let data = match info.has_data {
        true => Some(enum_by_name(set).filter(|d| d.size > 0)?),
        false => None,
    };
    let idx = ck.tcx.declare(&name);
    let mut fields = vec![("__err".to_string(), Type::U32)];
    if *val_ty != Type::Void {
        fields.push(("__val".to_string(), val_ty.clone()));
    }
    ck.tcx.set_fields(idx, fields);
    if let Some(def) = &data {
        overlay_payload(ck, idx, def);
    }
    let def = ck.tcx.structs.get_mut(idx)?;
    // A union is implicitly `#[must_consume]` (SPEC §5.1).
    def.must_consume = true;
    let val_off = def.field("__val").map(|f| f.offset).unwrap_or(CODE_SIZE);
    let union = UnionInfo {
        set: set.to_string(),
        struct_idx: idx,
        val_ty: val_ty.clone(),
        val_off,
        size: def.size,
        align: def.align,
        err_size: data.map(|d| d.size).unwrap_or(CODE_SIZE),
    };
    REG.with(|r| {
        let mut reg = r.borrow_mut();
        let n = reg.unions.len();
        reg.unions.push(union);
        reg.by_struct.insert(idx, n);
    });
    Some(Type::Struct(idx))
}

/// Lays the payload fields of the set over the success value: both start
/// behind the code, and only the one the code names is alive.
fn overlay_payload(ck: &mut Checker, idx: usize, set: &EnumDef) {
    let payload: Vec<Field> = match ck.tcx.structs.get(set.struct_idx) {
        Some(sd) => sd.fields.iter().filter(|f| f.name != "__tag").cloned().collect(),
        None => return,
    };
    let Some(sd) = ck.tcx.structs.get_mut(idx) else { return };
    sd.align = sd.align.max(set.align);
    sd.size = round_up(sd.size.max(set.size), sd.align);
    sd.fields.extend(payload);
}

// ---------------------------------------------------------------- Enum views

/// A set without data seen as an enum, so that `match` works on its values.
fn plain_view(set: &ErrSet) -> EnumDef {
    let variants = set
        .variants
        .iter()
        .enumerate()
        .map(|(i, name)| VariantDef {
            name: name.clone(),
            tag: i as i128 + 1,
            field_tys: Vec::new(),
            fields: Vec::new(),
            offsets: Vec::new(),
        })
        .collect();
    EnumDef {
        name: set.name.clone(),
        base: None,
        span: set.span,
        variants,
        struct_idx: set.struct_idx,
        size: CODE_SIZE,
        align: CODE_SIZE,
        tag_slot: super::code_tag(),
    }
}

pub(crate) fn set_view_by_name(name: &str) -> Option<EnumDef> {
    let set = set_by_name(name)?;
    (!set.has_data && set.struct_idx != usize::MAX).then(|| plain_view(&set))
}

/// A union seen as an enum: tag 0 is the success value, the others are the
/// variants of the set. `drop` needs this — only the live part may die.
fn union_view(u: &UnionInfo) -> Option<EnumDef> {
    let set = set_by_name(&u.set)?;
    let errors = match set.has_data {
        true => enum_by_name(&u.set)?.variants,
        false => plain_view(&set).variants,
    };
    let fields = match u.val_ty {
        Type::Void => Vec::new(),
        ref t => vec![t.clone()],
    };
    let success = VariantDef {
        name: super::pattern::OK.to_string(),
        tag: 0,
        field_tys: Vec::new(),
        offsets: fields.iter().map(|_| u.val_off).collect(),
        fields,
    };
    Some(EnumDef {
        name: format!("{}!", u.set),
        base: None,
        span: set.span,
        variants: std::iter::once(success).chain(errors).collect(),
        struct_idx: u.struct_idx,
        size: u.size,
        align: u.align,
        tag_slot: super::code_tag(),
    })
}

/// `// HOOK fehlerunionen` in `sema_match::enum_by_struct`.
pub(crate) fn enum_view(struct_idx: usize) -> Option<EnumDef> {
    let set = REG.with(|r| {
        let reg = r.borrow();
        reg.set_by_struct
            .get(&struct_idx)
            .and_then(|i| reg.sets.get(*i))
            .cloned()
    });
    match set {
        Some(set) => (!set.has_data).then(|| plain_view(&set)),
        None => union_view(&union_by_struct(struct_idx)?),
    }
}
