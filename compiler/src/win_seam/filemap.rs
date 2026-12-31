//! File mappings of the Windows seam (Firn source, appended to the seam text): `mmap` of a descriptor becomes
//! a section view, `munmap` of such a view unmaps it.

pub const SOURCE: &str = r####"
extern fn CreateFileMappingW(h: i64, sa: i64, page: i64, hi: i64, lo: i64, name: u64) -> i64;
extern fn MapViewOfFile(m: i64, access: i64, hi: i64, lo: i64, n: i64) -> u64;
extern fn UnmapViewOfFile(a: u64) -> i32;

// Read-only or private (copy on write) views only. A shared writable mapping has no caller and is refused.
// WHY no section handle is kept: the view holds the section alive, and while it lives Windows refuses to
// truncate the file (ERROR_USER_MAPPED_FILE), so a reader of the view cannot fault because the file shrank.
fn __win_map_file(fd: i64, len: i64, prot: i64, flags: i64, off: i64) -> i64 {
    var page: i64 = 2       // PAGE_READONLY
    var access: i64 = 4     // FILE_MAP_READ
    if (prot & 2) != 0 {
        if (flags & 1) != 0 {
            return 0 - 38
        }
        page = 8            // PAGE_WRITECOPY
        access = 1          // FILE_MAP_COPY
    }
    let section: i64 = CreateFileMappingW(__win_handle(fd), 0, page, 0, 0, 0)
    if section == 0 {
        return __win_errno()
    }
    let view: u64 = MapViewOfFile(section, access, off >> 32, off & 4294967295, len)
    var r: i64 = view as i64
    if view == 0 {
        r = __win_errno()   // before CloseHandle, which may change the last error
    }
    CloseHandle(section)
    return r
}

// -1 = `addr` is not inside a view (the caller frees it as memory). A view goes as a whole, from its base.
fn __win_unmap_view(addr: i64) -> i64 {
    var mbi: [i64; 8] = [0; 8]
    if VirtualQuery(addr as u64, (&mbi[0]) as u64, 48) == 0 {
        return 0 - 1
    }
    if (mbi[5] & 4294967295) != 262144 {    // MEM_MAPPED
        return 0 - 1
    }
    if addr != mbi[1] {                     // AllocationBase
        return 0 - 22
    }
    if UnmapViewOfFile(addr as u64) == 0 {
        return __win_errno()
    }
    return 0
}
"####;
