// SPDX-License-Identifier: MPL-2.0
//! The inline contexts of the stack table, `.Lstk_ctx`: one variable-length
//! entry per distinct inlined level (`README.md` has the format).

use crate::fx::HashMap;

/// One inlined level: where the call stood and in which function.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Context {
    pub(super) line: u32,
    pub(super) name: u64,
    pub(super) file: u64,
    /// Id of the enclosing level, 0 = the function itself.
    pub(super) parent: u64,
}

#[derive(Default)]
pub(super) struct Contexts {
    pub(super) bytes: Vec<u8>,
    ids: HashMap<Context, u64>,
}

impl Contexts {
    /// The id of `ctx`: its offset in `bytes` plus 1, so that 0 can mean none.
    pub(super) fn id(&mut self, ctx: Context) -> u64 {
        let next = self.bytes.len() as u64 + 1;
        let id = *self.ids.entry(ctx.clone()).or_insert(next);
        if id == next {
            // A parent is always added before its children, so the distance is positive.
            let distance = if ctx.parent == 0 { 0 } else { id - ctx.parent };
            for value in [u64::from(ctx.line), ctx.name, ctx.file, distance] {
                push_uleb(&mut self.bytes, value);
            }
        }
        id
    }
}

fn push_uleb(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_points_back_at_its_parent() {
        let mut c = Contexts::default();
        let parent = c.id(Context { line: 200, name: 9, file: 8, parent: 0 });
        let child = c.id(Context { line: 3, name: 10, file: 8, parent });
        assert_eq!((parent, child), (1, 6));
        assert_eq!(c.bytes, [0xc8, 0x01, 9, 8, 0, 3, 10, 8, 5]);
        assert_eq!(c.id(Context { line: 3, name: 10, file: 8, parent }), child);
        assert_eq!(c.bytes.len(), 9);
    }
}
