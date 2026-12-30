// SPDX-License-Identifier: MPL-2.0
//! One Firn function `__prop_gen<i>() -> T` per type a property needs, built
//! from the generators of `lib/std/prop/values.fi`.

use std::fmt::Write;

use super::library::Library;
use crate::ast::{StructDecl, TypeExpr};
use crate::fx::HashMap;

/// Longer arrays would turn into giant literals.
const MAX_ARRAY: u64 = 256;

pub(super) struct Generators<'a> {
    structs: &'a [StructDecl],
    lib: &'a Library,
    by_type: HashMap<String, usize>,
    out: Vec<String>,
}

/// The type as it is written in Firn.
pub(super) fn spell(ty: &TypeExpr) -> Result<String, String> {
    match ty {
        TypeExpr::Named(n, _) => match crate::sema_generic::instantiation(n) {
            Some(inst) if !inst.is_fn => {
                let args = inst.args.iter().map(spell).collect::<Result<Vec<_>, _>>()?;
                Ok(format!("{}[{}]", inst.base, args.join(", ")))
            }
            _ => Ok(n.clone()),
        },
        TypeExpr::Array { elem, len, .. } => Ok(format!("[{}; {len}]", spell(elem)?)),
        TypeExpr::Tuple(elems, _) => {
            let elems = elems.iter().map(spell).collect::<Result<Vec<_>, _>>()?;
            Ok(format!("({})", elems.join(", ")))
        }
        TypeExpr::Ptr { .. } => Err("a pointer cannot be generated".to_string()),
        TypeExpr::Fn { .. } => Err("a function value cannot be generated".to_string()),
    }
}

/// The last part of a `module__name`, as the reader knows it.
fn display(name: &str) -> &str {
    name.rsplit("__").next().unwrap_or(name)
}

impl<'a> Generators<'a> {
    pub(super) fn new(structs: &'a [StructDecl], lib: &'a Library) -> Generators<'a> {
        Generators { structs, lib, by_type: HashMap::default(), out: Vec::new() }
    }

    pub(super) fn source(&self) -> String {
        self.out.concat()
    }

    pub(super) fn snapshot(&self) -> usize {
        self.out.len()
    }

    /// Drops what a type that turned out impossible had started to write.
    pub(super) fn rollback(&mut self, snapshot: usize) {
        self.out.truncate(snapshot);
        self.by_type.retain(|_, i| *i < snapshot);
    }

    /// The index of the generator of `ty`, writing it and those it needs.
    pub(super) fn of(&mut self, ty: &TypeExpr) -> Result<usize, String> {
        let spelled = spell(ty)?;
        if let Some(i) = self.by_type.get(&spelled) {
            return Ok(*i);
        }
        // Registered before the body is written: recursive types find themselves.
        let i = self.out.len();
        self.out.push(String::new());
        self.by_type.insert(spelled.clone(), i);
        let body = self.body(ty, &spelled)?;
        self.out[i] = format!("fn __prop_gen{i}() -> {spelled} {{\n{body}}}\n");
        Ok(i)
    }

    fn body(&mut self, ty: &TypeExpr, spelled: &str) -> Result<String, String> {
        match ty {
            TypeExpr::Named(n, _) => self.named(n, spelled),
            TypeExpr::Array { elem, len, .. } => self.array(elem, *len, spelled),
            TypeExpr::Tuple(elems, _) => self.tuple(elems),
            TypeExpr::Ptr { .. } | TypeExpr::Fn { .. } => spell(ty),
        }
    }

    fn named(&mut self, name: &str, spelled: &str) -> Result<String, String> {
        if let Some(body) = self.scalar(name) {
            return Ok(body);
        }
        if let Some(inst) = crate::sema_generic::instantiation(name) {
            return match (inst.base.as_str(), inst.args.as_slice()) {
                ("Vec", [elem]) => self.vec(elem, spelled),
                _ => Err(format!("the generic type '{spelled}' cannot be generated")),
            };
        }
        if let Some(def) = crate::sema_match::enum_by_name(name) {
            return self.enumeration(&def);
        }
        if self.structs.iter().any(|s| s.name == name) {
            return self.structure(name);
        }
        Err(format!("the type '{spelled}' cannot be generated"))
    }

    fn scalar(&self, name: &str) -> Option<String> {
        let int = |lo: i64, hi: i64| format!("    return {}({lo}, {hi}) as {name}\n", self.lib.name("prop_int"));
        let uint = |hi: u64| format!("    return {}({hi}) as {name}\n", self.lib.name("prop_uint"));
        let plain = |f: &str| format!("    return {}()\n", self.lib.name(f));
        Some(match name {
            "i8" => int(i8::MIN.into(), i8::MAX.into()),
            "i16" => int(i16::MIN.into(), i16::MAX.into()),
            "i32" => int(i32::MIN.into(), i32::MAX.into()),
            "i64" | "isize" => int(i64::MIN, i64::MAX),
            "u8" => uint(u8::MAX.into()),
            "u16" => uint(u16::MAX.into()),
            "u32" => uint(u32::MAX.into()),
            "u64" | "usize" => uint(u64::MAX),
            "bool" => plain("prop_bool"),
            "f32" => plain("prop_f32"),
            "f64" => plain("prop_f64"),
            "char" => plain("prop_char"),
            "str" => plain("prop_str"),
            _ => return None,
        })
    }

    /// The statement that adds fixed text to the description of the input.
    fn text(&self, text: &str) -> String {
        format!("    {}({})\n", self.lib.name("prop_text"), crate::testrun::literal(text).0)
    }

    fn vec(&mut self, elem: &TypeExpr, spelled: &str) -> Result<String, String> {
        let (of, gen) = (spell(elem)?, self.of(elem)?);
        let (begin, more) = (self.lib.name("prop_list_begin"), self.lib.name("prop_list_more"));
        Ok(format!(
            "    var v: {spelled} = vec_new[{of}]()\n    let n: u64 = {begin}()\n    var i: u64 = 0\n    \
             while {more}(i, n) {{\n        v.push(__prop_gen{gen}())\n        i = i + 1\n    }}\n    return v\n"
        ))
    }

    fn array(&mut self, elem: &TypeExpr, len: u64, spelled: &str) -> Result<String, String> {
        if len == 0 || len > MAX_ARRAY {
            return Err(format!("arrays of 1 to {MAX_ARRAY} elements can be generated, not '{spelled}'"));
        }
        let parts = vec![elem.clone(); len as usize];
        let (mut body, names) = self.parts("[", "]", &parts, |_| String::new())?;
        let _ = write!(body, "    let out: {spelled} = [{}]\n    return out\n", names.join(", "));
        Ok(body)
    }

    fn tuple(&mut self, elems: &[TypeExpr]) -> Result<String, String> {
        let (mut body, names) = self.parts("(", ")", elems, |_| String::new())?;
        let _ = writeln!(body, "    return ({})", names.join(", "));
        Ok(body)
    }

    /// `let x0 = ..` for each type, described as `open a, b close`.
    fn parts(
        &mut self,
        open: &str,
        close: &str,
        types: &[TypeExpr],
        label: impl Fn(usize) -> String,
    ) -> Result<(String, Vec<String>), String> {
        let mut body = self.text(open);
        let mut names = Vec::with_capacity(types.len());
        for (i, ty) in types.iter().enumerate() {
            let lead = if i > 0 { ", " } else { "" };
            let before = format!("{lead}{}", label(i));
            if !before.is_empty() {
                body.push_str(&self.text(&before));
            }
            let gen = self.of(ty)?;
            let _ = writeln!(body, "    let x{i}: {} = __prop_gen{gen}()", spell(ty)?);
            names.push(format!("x{i}"));
        }
        body.push_str(&self.text(close));
        Ok((body, names))
    }

    fn structure(&mut self, name: &str) -> Result<String, String> {
        let decl = self.structs.iter().find(|s| s.name == name).ok_or("unknown struct")?;
        let fields: Vec<String> = decl.fields.iter().map(|f| f.0.clone()).collect();
        let types: Vec<TypeExpr> = decl.fields.iter().map(|f| f.1.clone()).collect();
        let open = format!("{} {{ ", display(name));
        let (mut body, names) = self
            .parts(&open, " }", &types, |i| format!("{}: ", fields[i]))
            .map_err(|why| format!("struct '{}': {why}", display(name)))?;
        let inits: Vec<String> = fields.iter().zip(&names).map(|(f, v)| format!("{f}: {v}")).collect();
        let _ = writeln!(body, "    return {name} {{ {} }}", inits.join(", "));
        Ok(body)
    }

    /// The first variant is the fall through, the one shrinking ends at.
    fn enumeration(&mut self, def: &crate::sema_match::EnumDef) -> Result<String, String> {
        let Some((first, rest)) = def.variants.split_first() else {
            return Err(format!("enum '{}' has no variant", display(&def.name)));
        };
        let pick = self.lib.name("prop_variant");
        let mut body = format!("    let which: u64 = {pick}({})\n", def.variants.len());
        for (i, v) in rest.iter().enumerate() {
            let arm = self.variant(&def.name, &v.name, &v.field_tys)?;
            let _ = write!(body, "    if which == {} {{\n{arm}    }}\n", i + 1);
        }
        body.push_str(&self.variant(&def.name, &first.name, &first.field_tys)?);
        Ok(body)
    }

    fn variant(&mut self, of: &str, name: &str, types: &[TypeExpr]) -> Result<String, String> {
        let shown = format!("{}::{name}", display(of));
        if types.is_empty() {
            return Ok(format!("{}    return {of}::{name}\n", self.text(&shown)));
        }
        let (mut body, names) = self.parts(&format!("{shown}("), ")", types, |_| String::new())?;
        let _ = writeln!(body, "    return {of}::{name}({})", names.join(", "));
        Ok(body)
    }
}
