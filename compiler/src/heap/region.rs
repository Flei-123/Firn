// SPDX-License-Identifier: MPL-2.0
//! Where the pool takes its memory from: big stretches of address space on
//! huge pages. One page fault then brings 2 MB instead of 4 KB; a build that
//! touches 400 MB in small pages spends a second in the kernel.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ptr::null_mut;

const HUGE_PAGE: usize = 2 << 20;
/// Only address space: a page counts once it is touched.
const REGION: usize = 32 << 20;

pub(super) struct Region {
    next: *mut u8,
    left: usize,
}

impl Region {
    pub(super) const fn empty() -> Region {
        Region { next: null_mut(), left: 0 }
    }

    /// The next `bytes`; what is left of a used up region stays unused.
    pub(super) fn cut(&mut self, bytes: usize) -> *mut u8 {
        if self.left < bytes && !self.renew() {
            return null_mut();
        }
        let start = self.next;
        // SAFETY: `left` says that the region still has `bytes` behind `next`.
        self.next = unsafe { start.add(bytes) };
        self.left -= bytes;
        start
    }

    fn renew(&mut self) -> bool {
        let Ok(layout) = Layout::from_size_align(REGION, HUGE_PAGE) else { return false };
        // SAFETY: the size is not zero; the region is never given back.
        let start = unsafe { System.alloc(layout) };
        if start.is_null() {
            return false;
        }
        super::glibc::prefer_huge_pages(start, REGION);
        self.next = start;
        self.left = REGION;
        true
    }
}
