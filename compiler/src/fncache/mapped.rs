// SPDX-License-Identifier: MPL-2.0
//! A file as bytes without copying it: the pack of a kernel holds hundreds of
//! megabytes, and a build after a small edit reads a part of them.

use std::ops::Deref;
use std::path::Path;

pub(super) enum FileBytes {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    Mapped(linux::Mapping),
    Read(Vec<u8>),
}

impl FileBytes {
    /// Empty if the file cannot be read. Only for files that are never
    /// shortened in place: a pack is replaced as a whole or appended to.
    pub(super) fn open(path: &Path) -> FileBytes {
        #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
        if let Some(mapping) = linux::Mapping::open(path) {
            return FileBytes::Mapped(mapping);
        }
        FileBytes::Read(std::fs::read(path).unwrap_or_default())
    }
}

impl Deref for FileBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
            FileBytes::Mapped(m) => m.bytes(),
            FileBytes::Read(v) => v,
        }
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod linux {
    use std::ffi::c_void;
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::path::Path;

    /// `PROT_READ`, `MAP_PRIVATE` and `MAP_FAILED` of <sys/mman.h>.
    const READ: i32 = 1;
    const PRIVATE: i32 = 2;
    const FAILED: usize = usize::MAX;

    extern "C" {
        fn mmap(at: *mut c_void, bytes: usize, access: i32, flags: i32, file: i32, offset: i64) -> *mut c_void;
        fn munmap(at: *mut c_void, bytes: usize) -> i32;
    }

    pub(crate) struct Mapping {
        start: *const u8,
        len: usize,
    }

    // SAFETY: the mapping is read only and lives until `drop`.
    unsafe impl Send for Mapping {}
    unsafe impl Sync for Mapping {}

    impl Mapping {
        pub(super) fn open(path: &Path) -> Option<Mapping> {
            let file = File::open(path).ok()?;
            let len = usize::try_from(file.metadata().ok()?.len()).ok().filter(|n| *n > 0)?;
            // SAFETY: a fresh private mapping; it outlives the descriptor.
            let start = unsafe { mmap(std::ptr::null_mut(), len, READ, PRIVATE, file.as_raw_fd(), 0) };
            (start as usize != FAILED).then_some(Mapping { start: start.cast(), len })
        }

        pub(super) fn bytes(&self) -> &[u8] {
            // SAFETY: `open` mapped `len` readable bytes at `start`.
            unsafe { std::slice::from_raw_parts(self.start, self.len) }
        }
    }

    impl Drop for Mapping {
        fn drop(&mut self) {
            // SAFETY: the range of `open`, unmapped once.
            unsafe {
                munmap(self.start as *mut c_void, self.len);
            }
        }
    }
}
