//! Generated functions that free an object together with its linked children.
use super::flow::Flow;
use super::registry::Drop;
use crate::fir::{CmpOp, FTy, Func, Module, Op, Term};
use std::collections::BTreeMap;

const PREFIX: &str = "__own_drop_with";

#[derive(PartialEq)]
pub(crate) struct Glue {
    kind: Drop,
    children: Vec<(i128, Glue)>,
}

impl Glue {
    /// `None` if two children that share a field need different frees: the one
    /// load of the glue cannot tell them apart.
    pub fn of_site(fl: &Flow, site: usize) -> Option<Glue> {
        let mut children: Vec<(i128, Glue)> = Vec::new();
        for l in fl.links.of(site) {
            let child = Glue::of_site(fl, l.child)?;
            match children.iter().find(|(off, _)| *off == l.off) {
                Some((_, known)) if *known != child => return None,
                Some(_) => {}
                None => children.push((l.off, child)),
            }
        }
        children.sort_by_key(|c| c.0);
        Some(Glue { kind: if children.is_empty() { fl.drops[site] } else { Drop::Linked }, children })
    }

    fn name(&self, drop_fn: &dyn Fn(Drop) -> &'static str) -> String {
        if self.children.is_empty() {
            return drop_fn(self.kind).to_string();
        }
        format!("{}{}", PREFIX, self.layout())
    }

    fn layout(&self) -> String {
        let part = |(off, g): &(i128, Glue)| match g.kind {
            Drop::Block => format!("_{off}b"),
            Drop::SlotsOwner => format!("_{off}s"),
            Drop::Tree => format!("_{off}t"),
            Drop::Linked => format!("_{off}n{}_e", g.layout()),
        };
        self.children.iter().map(part).collect()
    }

    /// Adds the function for this layout and the nested ones. Returns the name.
    pub fn emit(&self, drop_fn: &dyn Fn(Drop) -> &'static str, out: &mut BTreeMap<String, Func>) -> String {
        let name = self.name(drop_fn);
        if self.children.is_empty() || out.contains_key(&name) {
            return name;
        }
        let kids: Vec<(i128, String)> = self.children.iter().map(|(off, g)| (*off, g.emit(drop_fn, out))).collect();
        out.insert(name.clone(), body(&name, &kids, drop_fn(Drop::Block)));
        name
    }
}

/// `if p != null { load the children; free p; free the children }`
fn body(name: &str, kids: &[(i128, String)], free: &str) -> Func {
    let mut f = Func::new(name, vec![FTy::Ptr], FTy::Void);
    let p = f.param_val(0);
    let (work, end) = (f.add_block(), f.add_block());
    let null = f.push(0, FTy::Ptr, Op::Const(0));
    let cond = f.push(0, FTy::Bool, Op::Cmp { op: CmpOp::Ne, ty: FTy::Ptr, a: p, b: null });
    f.blocks[0].term = Term::BrCond { cond, then_bb: work, else_bb: end };
    let mut loaded = Vec::new();
    for (off, _) in kids {
        let off = f.push(work, FTy::I64, Op::Const(*off));
        let addr = f.push(work, FTy::Ptr, Op::PtrAdd { base: p, off });
        loaded.push(f.push(work, FTy::Ptr, Op::Load { addr }));
    }
    f.push_void(work, FTy::Void, Op::Call { name: free.to_string(), args: vec![p] });
    for ((_, drop), child) in kids.iter().zip(loaded) {
        f.push_void(work, FTy::Void, Op::Call { name: drop.clone(), args: vec![child] });
    }
    f.blocks[work as usize].term = Term::Br(end);
    f.blocks[end as usize].term = Term::Ret(None);
    f
}

pub(crate) fn add_to(m: &mut Module, funcs: BTreeMap<String, Func>) {
    m.funcs.extend(funcs.into_values());
}
