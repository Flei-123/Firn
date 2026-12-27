// SPDX-License-Identifier: MPL-2.0
//! Instances of generics as bytes, so that a partial check can make one again whose
//! template changed. The functions that use it take part without their bodies, so
//! nothing else would ask for it.

use super::codec::{Reader, Writer};
use crate::ast::TypeExpr;
use crate::diag::Span;
use crate::sema_generic::Instantiation;

const NAMED: u8 = 0;
const POINTER: u8 = 1;
const ARRAY: u8 = 2;
const FUNCTION: u8 = 3;
const TUPLE: u8 = 4;

/// `mangled` is the name `mono.rs` gives the instance: a function, or a type with all its methods.
pub(super) fn as_bytes(mangled: &str, inst: &Instantiation) -> Vec<u8> {
    let mut out = Writer::default();
    out.text(mangled);
    out.byte(u8::from(inst.is_fn));
    out.text(&inst.base);
    write_types(&inst.args, &mut out);
    out.bytes
}

pub(super) fn from_bytes(bytes: &[u8]) -> Option<(String, Instantiation)> {
    let mut r = Reader::new(bytes);
    let mangled = r.text()?.to_string();
    let is_fn = r.byte()? != 0;
    let base = r.text()?.to_string();
    let args = r.list(read_type)?;
    Some((mangled, Instantiation { base, args, span: Span::none(), is_abstract: false, is_fn }))
}

fn write_types(types: &[TypeExpr], out: &mut Writer) {
    out.length(types.len());
    types.iter().for_each(|t| write_type(t, out));
}

fn write_type(ty: &TypeExpr, out: &mut Writer) {
    match ty {
        TypeExpr::Named(name, _) => {
            out.byte(NAMED);
            out.text(name);
        }
        TypeExpr::Ptr { mutable, reference, inner, .. } => {
            out.byte(POINTER);
            out.byte(u8::from(*mutable));
            out.byte(u8::from(*reference));
            write_type(inner, out);
        }
        TypeExpr::Array { elem, len, .. } => {
            out.byte(ARRAY);
            write_type(elem, out);
            out.number(*len);
        }
        TypeExpr::Fn { params, ret, .. } => {
            out.byte(FUNCTION);
            write_types(params, out);
            write_types(ret.as_deref().map_or(&[], std::slice::from_ref), out);
        }
        TypeExpr::Tuple(parts, _) => {
            out.byte(TUPLE);
            write_types(parts, out);
        }
    }
}

fn read_type(r: &mut Reader) -> Option<TypeExpr> {
    let span = Span::none();
    Some(match r.byte()? {
        NAMED => TypeExpr::Named(r.text()?.to_string(), span),
        POINTER => {
            let (mutable, reference) = (r.byte()? != 0, r.byte()? != 0);
            TypeExpr::Ptr { mutable, reference, inner: Box::new(read_type(r)?), span }
        }
        ARRAY => TypeExpr::Array { elem: Box::new(read_type(r)?), len: r.number()?, span },
        FUNCTION => {
            let params = r.list(read_type)?;
            TypeExpr::Fn { params, ret: r.list(read_type)?.pop().map(Box::new), span }
        }
        TUPLE => TypeExpr::Tuple(r.list(read_type)?, span),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_comes_back() {
        let span = Span::none();
        let named = |n: &str| TypeExpr::Named(n.to_string(), span);
        let pair = TypeExpr::Tuple(vec![named("a"), named("b")], span);
        let args = vec![
            TypeExpr::Ptr { mutable: true, reference: false, inner: Box::new(named("Node")), span },
            TypeExpr::Array { elem: Box::new(named("u8")), len: 300, span },
            TypeExpr::Fn { params: vec![named("i32")], ret: Some(Box::new(pair)), span },
            TypeExpr::Fn { params: vec![], ret: None, span },
        ];
        let inst = Instantiation { base: "Map".to_string(), args, span, is_abstract: false, is_fn: false };
        let (mangled, back) = from_bytes(&as_bytes("Map__x", &inst)).unwrap();
        assert_eq!((mangled.as_str(), back.base.as_str(), back.is_fn), ("Map__x", "Map", false));
        assert_eq!(format!("{:?}", back.args), format!("{:?}", inst.args));
    }
}
