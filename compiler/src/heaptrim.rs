// SPDX-License-Identifier: MPL-2.0
//! Keeps the resident memory of the compiler close to its live heap. glibc
//! holds freed memory back per thread arena, so what one phase frees on 64
//! threads is no use to the next phase and the process grows to about twice
//! the live heap. Other C libraries and systems keep their defaults.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod glibc {
    /// `M_MMAP_THRESHOLD` of <malloc.h>.
    pub const MMAP_THRESHOLD: i32 = -3;
    pub const MMAP_THRESHOLD_BYTES: i32 = 128 * 1024;

    extern "C" {
        pub fn mallopt(param: i32, value: i32) -> i32;
        pub fn malloc_trim(pad: usize) -> i32;
    }
}

/// Call once, before the first thread starts. Blocks above the threshold go
/// back to the system when they are freed. Setting the value, even to the
/// default, stops glibc from raising it to 32 MB after the first large free.
pub fn setup() {
    // SAFETY: mallopt only changes parameters of the allocator.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        glibc::mallopt(glibc::MMAP_THRESHOLD, glibc::MMAP_THRESHOLD_BYTES);
    }
}

/// Call between phases: gives the free pages of all arenas back.
pub fn release_free_pages() {
    // SAFETY: malloc_trim takes the arena locks itself and moves no block.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        glibc::malloc_trim(0);
    }
}
