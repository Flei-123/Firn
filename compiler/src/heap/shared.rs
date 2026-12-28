// SPDX-License-Identifier: MPL-2.0
//! What all threads share: per size class a stack of batches of free blocks,
//! and the region fresh memory is cut from.
//!
//! A free block holds two pointers: `next` inside its batch and, in the first
//! block of a batch, `next_batch`. The smallest block (16 bytes) has room for both.

use super::{classes, region};
use std::cell::UnsafeCell;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) struct Block {
    pub(super) next: *mut Block,
    next_batch: *mut Block,
}

/// A lock that never allocates, which `std::sync::Mutex` does not promise.
struct Locked<T> {
    taken: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: `with` hands `value` to one thread at a time.
unsafe impl<T> Sync for Locked<T> {}

impl<T> Locked<T> {
    const fn new(value: T) -> Locked<T> {
        Locked { taken: AtomicBool::new(false), value: UnsafeCell::new(value) }
    }

    fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> R {
        const SPINS_BEFORE_YIELD: usize = 64;
        let mut spins = 0;
        while self.taken.compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            spins += 1;
            // the holder may have lost its core on a busy machine
            if spins % SPINS_BEFORE_YIELD == 0 {
                std::thread::yield_now();
            } else {
                std::hint::spin_loop();
            }
        }
        // SAFETY: `taken` is ours until the store below.
        let result = work(unsafe { &mut *self.value.get() });
        self.taken.store(false, Ordering::Release);
        result
    }
}

static FREE: [Locked<*mut Block>; classes::COUNT] = [const { Locked::new(null_mut()) }; classes::COUNT];
static FRESH: Locked<region::Region> = Locked::new(region::Region::empty());

/// Takes over a list of free blocks of `class`.
///
/// # Safety
/// The list ends in null and nobody else uses its blocks.
pub(super) unsafe fn give(class: usize, first: *mut Block) {
    FREE[class].with(|top| {
        (*first).next_batch = *top;
        *top = first;
    });
}

/// A list of free blocks of `class`, null = there is none.
pub(super) fn take(class: usize) -> *mut Block {
    FREE[class].with(|top| {
        let first = *top;
        if !first.is_null() {
            // SAFETY: `give` wrote the first block of every batch in the stack.
            *top = unsafe { (*first).next_batch };
        }
        first
    })
}

/// `bytes` of memory nobody has used yet, null = the system has no more.
pub(super) fn fresh(bytes: usize) -> *mut u8 {
    FRESH.with(|region| region.cut(bytes))
}
