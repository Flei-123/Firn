// SPDX-License-Identifier: MPL-2.0
//! The allocator behind everything the compiler builds: small blocks from the
//! pool, the rest from the system.

use super::{cache, classes, glibc};
use std::alloc::{GlobalAlloc, Layout, System};

pub struct Pool;

/// Elsewhere the thread-local cache would itself allocate when it is first used.
const POOLED: bool = cfg!(all(target_os = "linux", target_env = "gnu"));

#[inline]
fn class_of(layout: Layout) -> Option<usize> {
    if POOLED { classes::of(layout) } else { None }
}

/// A block of the system: from this size on it has its own mapping, and huge
/// pages save it hundreds of page faults per 2 MB.
const BIG: usize = 4 << 20;

#[inline]
fn big(block: *mut u8, bytes: usize) -> *mut u8 {
    if POOLED && bytes >= BIG && !block.is_null() {
        glibc::prefer_huge_pages(block, bytes);
    }
    block
}

// SAFETY: a block is at least as big and as aligned as its layout, and the
// layout alone decides whether the pool or the system owns it.
unsafe impl GlobalAlloc for Pool {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match class_of(layout) {
            Some(class) => cache::alloc(class),
            None => big(System.alloc(layout), layout.size()),
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let Some(class) = class_of(layout) else { return big(System.alloc_zeroed(layout), layout.size()) };
        let block = cache::alloc(class);
        if !block.is_null() {
            block.write_bytes(0, layout.size());
        }
        block
    }

    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        match class_of(layout) {
            Some(class) => cache::free(class, block),
            None => System.dealloc(block, layout),
        }
    }

    unsafe fn realloc(&self, block: *mut u8, old: Layout, bytes: usize) -> *mut u8 {
        let new = Layout::from_size_align_unchecked(bytes, old.align());
        match (class_of(old), class_of(new)) {
            (None, None) => return big(System.realloc(block, old, bytes), bytes),
            (Some(a), Some(b)) if a == b => return block,
            _ => {}
        }
        let moved = self.alloc(new);
        if !moved.is_null() {
            moved.copy_from_nonoverlapping(block, old.size().min(bytes));
            self.dealloc(block, old);
        }
        moved
    }
}
