// SPDX-License-Identifier: MPL-2.0
//! The free blocks one thread keeps for itself. Nearly every allocation and
//! release ends here, without a lock.
//!
//! Per size class there are up to two batches: `active` is used, `spare` is
//! full and waits. That way a thread that allocates and frees around a batch
//! boundary does not go to the shared lists each time.

use super::shared::{self, Block};
use super::classes;
use std::cell::UnsafeCell;
use std::ptr::null_mut;

/// What a thread takes from the shared region at once.
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy)]
struct Shelf {
    active: *mut Block,
    /// Blocks in `active`; an upper bound after a batch came from a finished thread.
    count: usize,
    spare: *mut Block,
}

struct Cache {
    shelves: [Shelf; classes::COUNT],
    chunk: *mut u8,
    chunk_left: usize,
}

struct Local(UnsafeCell<Cache>);

thread_local! {
    static LOCAL: Local = const {
        Local(UnsafeCell::new(Cache {
            shelves: [Shelf { active: null_mut(), count: 0, spare: null_mut() }; classes::COUNT],
            chunk: null_mut(),
            chunk_left: 0,
        }))
    };
}

/// A block of `class`, null = out of memory.
#[inline]
pub(super) fn alloc(class: usize) -> *mut u8 {
    // SAFETY: the cache belongs to this thread and `Cache::alloc` never comes back here.
    LOCAL.try_with(|c| unsafe { (*c.0.get()).alloc(class) }).unwrap_or_else(|_| alloc_after_exit(class))
}

/// # Safety
/// `block` came from `alloc(class)`, of any thread, and is no longer used.
#[inline]
pub(super) unsafe fn free(class: usize, block: *mut u8) {
    let block = block.cast::<Block>();
    if LOCAL.try_with(|c| (*c.0.get()).free(class, block)).is_err() {
        (*block).next = null_mut();
        shared::give(class, block);
    }
}

/// For destructors that run after the cache of their thread is gone.
#[cold]
fn alloc_after_exit(class: usize) -> *mut u8 {
    let first = shared::take(class);
    if first.is_null() {
        return shared::fresh(classes::size(class));
    }
    // SAFETY: the batch is ours; its rest is a list of free blocks again.
    unsafe {
        if !(*first).next.is_null() {
            shared::give(class, (*first).next);
        }
    }
    first.cast()
}

impl Cache {
    #[inline]
    fn alloc(&mut self, class: usize) -> *mut u8 {
        let shelf = &mut self.shelves[class];
        let block = shelf.active;
        if block.is_null() {
            return self.refill(class);
        }
        // SAFETY: a block on a shelf is free and holds its link.
        shelf.active = unsafe { (*block).next };
        shelf.count -= 1;
        block.cast()
    }

    #[inline]
    unsafe fn free(&mut self, class: usize, block: *mut Block) {
        let shelf = &mut self.shelves[class];
        if shelf.count >= classes::batch(class) {
            if !shelf.spare.is_null() {
                shared::give(class, shelf.spare);
            }
            shelf.spare = shelf.active;
            shelf.active = null_mut();
            shelf.count = 0;
        }
        (*block).next = shelf.active;
        shelf.active = block;
        shelf.count += 1;
    }

    #[cold]
    fn refill(&mut self, class: usize) -> *mut u8 {
        let shelf = &mut self.shelves[class];
        let mut first = std::mem::replace(&mut shelf.spare, null_mut());
        if first.is_null() {
            first = shared::take(class);
        }
        if first.is_null() {
            shelf.count = 0;
            return self.carve(class);
        }
        // SAFETY: a batch is a list of free blocks.
        shelf.active = unsafe { (*first).next };
        shelf.count = classes::batch(class) - 1;
        first.cast()
    }

    fn carve(&mut self, class: usize) -> *mut u8 {
        let size = classes::size(class);
        if self.chunk_left < size {
            let chunk = shared::fresh(CHUNK);
            if chunk.is_null() {
                return chunk;
            }
            self.shelve_rest_of_chunk();
            self.chunk = chunk;
            self.chunk_left = CHUNK;
        }
        let block = self.chunk;
        // SAFETY: `chunk_left` says that the chunk still has `size` bytes.
        self.chunk = unsafe { block.add(size) };
        self.chunk_left -= size;
        block
    }

    /// Cuts what is left of the chunk into the largest blocks that fit.
    fn shelve_rest_of_chunk(&mut self) {
        while self.chunk_left >= classes::ALIGN {
            let class = (0..classes::COUNT).rev().find(|&c| classes::size(c) <= self.chunk_left).unwrap_or(0);
            // SAFETY: the block lies inside the chunk and was never handed out.
            unsafe {
                self.free(class, self.chunk.cast());
                self.chunk = self.chunk.add(classes::size(class));
            }
            self.chunk_left -= classes::size(class);
        }
    }
}

impl Drop for Local {
    /// The threads of a phase are short-lived: the next phase gets their blocks.
    fn drop(&mut self) {
        let cache = self.0.get_mut();
        cache.shelve_rest_of_chunk();
        for (class, shelf) in cache.shelves.iter_mut().enumerate() {
            for list in [&mut shelf.active, &mut shelf.spare] {
                let first = std::mem::replace(list, null_mut());
                if !first.is_null() {
                    // SAFETY: the blocks were only reachable through this cache.
                    unsafe { shared::give(class, first) };
                }
            }
        }
    }
}
