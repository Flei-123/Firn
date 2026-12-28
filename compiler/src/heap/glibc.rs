// SPDX-License-Identifier: MPL-2.0
//! What the compiler asks of glibc and Linux for blocks the pool does not
//! hold. glibc keeps freed memory back per thread arena, so what one phase
//! frees is no use to the next one and the process grows to about twice the
//! live heap. Other C libraries and systems keep their defaults.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod sys {
    use std::ffi::c_void;

    /// `M_MMAP_THRESHOLD` of <malloc.h>.
    pub const MMAP_THRESHOLD: i32 = -3;
    pub const MMAP_THRESHOLD_BYTES: i32 = 128 * 1024;
    pub const PAGE: usize = 4096;
    /// `MADV_HUGEPAGE` of <sys/mman.h>.
    pub const HUGE_PAGES: i32 = 14;

    extern "C" {
        pub fn mallopt(param: i32, value: i32) -> i32;
        pub fn malloc_trim(pad: usize) -> i32;
        pub fn madvise(start: *mut c_void, bytes: usize, advice: i32) -> i32;
    }
}

/// Call once, before the first thread starts. Blocks above the threshold go
/// back to the system when they are freed. Setting the value, even to the
/// default, stops glibc from raising it to 32 MB after the first large free.
pub fn setup() {
    // SAFETY: mallopt only changes parameters of the allocator.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        sys::mallopt(sys::MMAP_THRESHOLD, sys::MMAP_THRESHOLD_BYTES);
    }
}

/// Call between phases: gives the free pages of all arenas back.
pub fn release_free_pages() {
    // SAFETY: malloc_trim takes the arena locks itself and moves no block.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        sys::malloc_trim(0);
    }
}

/// Asks for huge pages behind the whole pages of the range; a system without
/// them ignores it.
#[allow(unused_variables)]
pub(super) fn prefer_huge_pages(start: *mut u8, bytes: usize) {
    // SAFETY: the advice changes how the range is backed, not what it holds.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        let skipped = start.align_offset(sys::PAGE);
        sys::madvise(start.add(skipped).cast(), bytes - skipped, sys::HUGE_PAGES);
    }
}
