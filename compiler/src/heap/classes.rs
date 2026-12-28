// SPDX-License-Identifier: MPL-2.0
//! The block sizes of the pool: steps of 16 up to 128 bytes, then four sizes
//! per doubling, so a block wastes a fifth at most.

use std::alloc::Layout;

pub(super) const COUNT: usize = 40;
pub(super) const LARGEST: usize = 32 * 1024;
/// Every block size is a multiple of it.
pub(super) const ALIGN: usize = 16;

const FINE_STEPS: usize = 8;
const FINE_LIMIT: usize = FINE_STEPS * ALIGN;

/// The class that holds `layout`, `None` = too big or too strictly aligned for the pool.
#[inline]
pub(super) fn of(layout: Layout) -> Option<usize> {
    let size = layout.size();
    if size > LARGEST || layout.align() > ALIGN || size == 0 {
        return None;
    }
    if size <= FINE_LIMIT {
        return Some((size - 1) / ALIGN);
    }
    let last = size - 1;
    let doubling = last.ilog2() as usize;
    let quarter = (last >> (doubling - 2)) & 3;
    Some(FINE_STEPS + (doubling - FINE_LIMIT.ilog2() as usize) * 4 + quarter)
}

#[inline]
pub(super) const fn size(class: usize) -> usize {
    if class < FINE_STEPS {
        return (class + 1) * ALIGN;
    }
    let step = class - FINE_STEPS;
    let doubling = FINE_LIMIT.ilog2() as usize + step / 4;
    (5 + step % 4) << (doubling - 2)
}

/// How many blocks of a class move between a thread and the shared lists at once.
#[inline]
pub(super) const fn batch(class: usize) -> usize {
    const BATCH_BYTES: usize = 16 * 1024;
    let n = BATCH_BYTES / size(class);
    if n < 1 {
        1
    } else if n > 128 {
        128
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_fits_its_class_and_no_smaller_one() {
        for bytes in 1..=LARGEST {
            let class = of(Layout::from_size_align(bytes, 8).unwrap()).unwrap();
            assert!(size(class) >= bytes);
            assert_eq!(size(class) % ALIGN, 0);
            assert!(class == 0 || size(class - 1) < bytes);
        }
        assert_eq!(size(COUNT - 1), LARGEST);
    }

    #[test]
    fn big_or_strictly_aligned_blocks_are_not_pooled() {
        assert_eq!(of(Layout::from_size_align(LARGEST + 1, 8).unwrap()), None);
        assert_eq!(of(Layout::from_size_align(64, 64).unwrap()), None);
    }
}
