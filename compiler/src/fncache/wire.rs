// SPDX-License-Identifier: MPL-2.0
//! Compact binary form of the values the function cache stores. `wire_struct!`
//! and `wire_enum!` generate both directions from one list, so a new field or
//! variant fails to compile until it is listed.

/// Reader over an entry. Every read is bounds checked: a damaged entry decodes
/// to `None`, never to a panic.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data }
    }

    pub(crate) fn done(&self) -> bool {
        self.data.is_empty()
    }

    /// How many bytes are left?
    pub(crate) fn rest(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        let (b, rest) = self.data.split_first()?;
        self.data = rest;
        Some(*b)
    }

    pub(crate) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if n > self.data.len() {
            return None;
        }
        let (head, rest) = self.data.split_at(n);
        self.data = rest;
        Some(head)
    }
}

pub(crate) trait Wire: Sized {
    fn put(&self, out: &mut Vec<u8>);
    fn get(r: &mut Reader) -> Option<Self>;
}

/// LEB128: most numbers in FIR (value ids, block ids) fit one byte.
fn put_varint(mut v: u128, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn get_varint(r: &mut Reader) -> Option<u128> {
    let mut v = 0u128;
    for shift in (0..128).step_by(7) {
        let b = r.byte()?;
        v |= u128::from(b & 0x7f) << shift;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

macro_rules! wire_unsigned {
    ($($t:ty),*) => {$(
        impl Wire for $t {
            fn put(&self, out: &mut Vec<u8>) {
                put_varint(*self as u128, out);
            }
            fn get(r: &mut Reader) -> Option<$t> {
                <$t>::try_from(get_varint(r)?).ok()
            }
        }
    )*};
}
wire_unsigned!(u8, u32, u64, usize);

impl Wire for i128 {
    fn put(&self, out: &mut Vec<u8>) {
        put_varint(((self << 1) ^ (self >> 127)) as u128, out);
    }
    fn get(r: &mut Reader) -> Option<i128> {
        let z = get_varint(r)?;
        Some(((z >> 1) as i128) ^ -((z & 1) as i128))
    }
}

/// Zigzag: small negative numbers stay short.
impl Wire for i64 {
    fn put(&self, out: &mut Vec<u8>) {
        (((self << 1) ^ (self >> 63)) as u64).put(out);
    }
    fn get(r: &mut Reader) -> Option<i64> {
        let v = u64::get(r)?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }
}

impl<T: Wire> Wire for Box<T> {
    fn put(&self, out: &mut Vec<u8>) {
        (**self).put(out);
    }
    fn get(r: &mut Reader) -> Option<Box<T>> {
        T::get(r).map(Box::new)
    }
}

impl Wire for bool {
    fn put(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
    fn get(r: &mut Reader) -> Option<bool> {
        match r.byte()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Wire for String {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        out.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut Reader) -> Option<String> {
        let n = usize::get(r)?;
        String::from_utf8(r.take(n)?.to_vec()).ok()
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            None => out.push(0),
            Some(v) => {
                out.push(1);
                v.put(out);
            }
        }
    }
    fn get(r: &mut Reader) -> Option<Option<T>> {
        match r.byte()? {
            0 => Some(None),
            1 => Some(Some(T::get(r)?)),
            _ => None,
        }
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, out: &mut Vec<u8>) {
        self.len().put(out);
        for v in self {
            v.put(out);
        }
    }
    fn get(r: &mut Reader) -> Option<Vec<T>> {
        let n = usize::get(r)?;
        // Every element takes at least one byte: a damaged length cannot make
        // us reserve more than the entry holds.
        let mut v = Vec::with_capacity(n.min(r.data.len()));
        for _ in 0..n {
            v.push(T::get(r)?);
        }
        Some(v)
    }
}

impl<A: Wire, B: Wire> Wire for (A, B) {
    fn put(&self, out: &mut Vec<u8>) {
        self.0.put(out);
        self.1.put(out);
    }
    fn get(r: &mut Reader) -> Option<(A, B)> {
        Some((A::get(r)?, B::get(r)?))
    }
}

/// Sets are written sorted: the bytes (and so the key) must not depend on the
/// hash table's iteration order.
impl<T: Wire + Ord + Copy + std::hash::Hash> Wire for crate::fx::HashSet<T> {
    fn put(&self, out: &mut Vec<u8>) {
        let mut v: Vec<T> = self.iter().copied().collect();
        v.sort_unstable();
        v.put(out);
    }
    fn get(r: &mut Reader) -> Option<Self> {
        Some(Vec::<T>::get(r)?.into_iter().collect())
    }
}

macro_rules! wire_struct {
    ($name:ty { $($field:ident),* $(,)? }) => {
        impl $crate::fncache::wire::Wire for $name {
            fn put(&self, out: &mut Vec<u8>) {
                let Self { $($field),* } = self;
                $( $crate::fncache::wire::Wire::put($field, out); )*
            }
            fn get(r: &mut $crate::fncache::wire::Reader) -> Option<Self> {
                Some(Self { $($field: $crate::fncache::wire::Wire::get(r)?),* })
            }
        }
    };
}

/// Variants are listed as `tag => Name`, `tag => Name(a, b)` or
/// `tag => Name { x, y }`.
macro_rules! wire_enum {
    ($name:ident { $($tag:literal => $variant:ident $( ( $($t:ident),* ) )? $( { $($f:ident),* } )?),* $(,)? }) => {
        impl $crate::fncache::wire::Wire for $name {
            fn put(&self, out: &mut Vec<u8>) {
                match self {
                    $( $name::$variant $( ( $($t),* ) )? $( { $($f),* } )? => {
                        out.push($tag);
                        $( $( $crate::fncache::wire::Wire::put($t, out); )* )?
                        $( $( $crate::fncache::wire::Wire::put($f, out); )* )?
                    } )*
                }
            }
            fn get(r: &mut $crate::fncache::wire::Reader) -> Option<Self> {
                Some(match r.byte()? {
                    $( $tag => {
                        $( $( let $t = $crate::fncache::wire::Wire::get(r)?; )* )?
                        $( $( let $f = $crate::fncache::wire::Wire::get(r)?; )* )?
                        $name::$variant $( ( $($t),* ) )? $( { $($f),* } )?
                    } )*
                    _ => return None,
                })
            }
        }
    };
}

pub(crate) use {wire_enum, wire_struct};
