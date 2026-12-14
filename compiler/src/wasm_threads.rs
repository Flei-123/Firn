// SPDX-License-Identifier: MPL-2.0
//! WebAssembly threads & atomics configuration and runtime builders.
//!
//! Keeps shared-memory layout constants, CLI flag parsing (`--wasm-threads`,
//! `--wasm-max-memory`), and the `0xFE`-based runtime helpers (`futex`,
//! `arch_prctl`, `thread_spawn`, `__thread_start_wasm`, passive-data init)
//! separate from the core instruction selector in `codegen_wasm.rs`.

use crate::wasm_enc::{self as w, Ins, VT};

/// Default upper limit for shared WebAssembly linear memory: 1024 MiB (16384 pages).
/// Shared memories must declare an explicit maximum so engines can reserve virtual
/// address space up front without relocating the backing `SharedArrayBuffer`.
pub const DEFAULT_MAX_MEMORY_PAGES: u32 = 16_384;
/// Hard WebAssembly 32-bit architectural ceiling: 4096 MiB (65536 pages).
pub const MAX_MEMORY_PAGES: u32 = 65_536;

/// Custom section carrying `[initial_pages, max_pages, flags]` (3x LE u32) so
/// streaming browser loaders (`WebAssembly.compileStreaming`) can allocate the
/// imported shared `WebAssembly.Memory` without re-fetching or parsing bytes.
pub const MEMORY_CUSTOM_SECTION: &str = "firn.memory";

// Shared runtime control block placed at `rt_ctrl` in linear memory (32 bytes,
// 16-byte aligned, outside all passive data segments so `memory.init` never
// overwrites it).
pub const CTRL_INIT_STATE: u32 = 0; // u32: 0 uninitialized, 1 initializing, 2 ready
pub const CTRL_ALLOC_LOCK: u32 = 4; // u32: 0 unlocked, 1 locked
pub const CTRL_HEAP_TOP: u32 = 8; // u32: next unallocated bump address
pub const CTRL_FREE_LIST: u32 = 12; // u32: head of munmap free list
pub const CTRL_NEXT_TID: u32 = 16; // u32: monotonic thread ID counter (main = 1)
pub const CTRL_SIZE: u32 = 32;

/// Controls whether `--target=wasm32-browser` emits shared memory + `0xFE` atomics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadsMode {
    /// Emit threaded WASM automatically when reachable code spawns threads
    /// or touches thread-local state (`arch_prctl`); single-threaded programs
    /// keep plain unshared memory for hosts without `SharedArrayBuffer`.
    Auto,
    /// Always emit shared memory, passive data, and `0xFE` atomic instructions.
    On,
    /// Never emit threaded WASM (refuse `Op::ThreadSpawn` at compile time).
    Off,
}

impl Default for ThreadsMode {
    fn default() -> Self {
        ThreadsMode::Auto
    }
}

/// Codegen options for `--target=wasm32-browser`.
#[derive(Clone, Copy, Debug)]
pub struct WasmOptions {
    pub names: bool,
    pub threads: ThreadsMode,
    pub max_memory_pages: u32,
}

impl Default for WasmOptions {
    fn default() -> Self {
        Self {
            names: false,
            threads: ThreadsMode::Auto,
            max_memory_pages: DEFAULT_MAX_MEMORY_PAGES,
        }
    }
}

pub fn parse_threads_mode(v: &str) -> Result<ThreadsMode, String> {
    match v {
        "auto" => Ok(ThreadsMode::Auto),
        "on" | "1" | "true" => Ok(ThreadsMode::On),
        "off" | "0" | "false" => Ok(ThreadsMode::Off),
        _ => Err(format!("unknown --wasm-threads mode '{}' (allowed: auto, on, off)", v)),
    }
}

pub fn parse_max_memory_mib(v: &str) -> Result<u32, String> {
    let mib: u32 = v
        .parse()
        .map_err(|_| format!("invalid --wasm-max-memory value '{}' (expected MiB, 1..=4096)", v))?;
    if mib == 0 || mib > 4096 {
        return Err(format!("--wasm-max-memory={} out of range (allowed: 1..=4096 MiB)", mib));
    }
    Ok(mib.saturating_mul(16).min(MAX_MEMORY_PAGES))
}

/// Encodes the 12-byte `firn.memory` custom section payload.
pub fn memory_section_payload(initial_pages: u32, max_pages: u32, shared: bool) -> Vec<u8> {
    let flags: u32 = if shared { 1 } else { 0 };
    let mut out = Vec::with_capacity(12);
    out.extend_from_slice(&initial_pages.to_le_bytes());
    out.extend_from_slice(&max_pages.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out
}

fn push_func(
    wm: &mut w::Module,
    want: u32,
    params: &[VT],
    results: &[VT],
    locals: &[VT],
    body: Vec<Ins>,
    sym: &str,
) -> Result<(), String> {
    let at = wm.func_index(wm.funcs.len());
    if at != want {
        return Err(format!("internal error: wasm32 runtime '{}' at index {} instead of {}", sym, at, want));
    }
    let ty = wm.type_index(w::FuncType { params: params.to_vec(), results: results.to_vec() });
    wm.funcs.push(w::Func { ty, locals: locals.to_vec(), body, sym: sym.to_string() });
    Ok(())
}

/// Emits one-time atomic initialization of passive data segments and `rt_ctrl`
/// at the start of `_start`.
///
/// Why passive segments + atomic guard: every worker instantiates the same module
/// against the same shared memory. Active segments would overwrite live statics
/// on every worker spawn.
pub fn emit_init_passive_data(
    b: &mut Vec<Ins>,
    rt_ctrl: u32,
    heap_base: u32,
    passive_segs: &[(u32, u32)],
) {
    use Ins::*;
    b.extend([
        I32Const((rt_ctrl + CTRL_INIT_STATE) as i32),
        I32Const(0),
        I32Const(1),
        AtomicMem(w::I32_ATOMIC_RMW_CMPXCHG, 0),
        Num(w::I32_EQZ),
        If,
    ]);
    for (idx, &(addr, len)) in passive_segs.iter().enumerate() {
        b.extend([
            I32Const(addr as i32),
            I32Const(0),
            I32Const(len as i32),
            MemoryInit(idx as u32),
            DataDrop(idx as u32),
        ]);
    }
    b.extend([
        I32Const((rt_ctrl + CTRL_HEAP_TOP) as i32),
        I32Const(heap_base as i32),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        I32Const((rt_ctrl + CTRL_FREE_LIST) as i32),
        I32Const(0),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        I32Const((rt_ctrl + CTRL_NEXT_TID) as i32),
        I32Const(2),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        AtomicFence,
        I32Const((rt_ctrl + CTRL_INIT_STATE) as i32),
        I32Const(2),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        I32Const((rt_ctrl + CTRL_INIT_STATE) as i32),
        I32Const(i32::MAX),
        AtomicMem(w::MEMORY_ATOMIC_NOTIFY, 0),
        Drop,
        Else,
        // Pure spin rather than `memory.atomic.wait32` so a browser main thread
        // never traps if `_start` is re-entered while initialization completes.
        Loop,
        I32Const((rt_ctrl + CTRL_INIT_STATE) as i32),
        AtomicMem(w::I32_ATOMIC_LOAD, 0),
        I32Const(2),
        Num(w::I32_NE),
        BrIf(0),
        End,
        End,
    ]);
}

/// Acquires a short-held spinlock in shared linear memory without calling
/// `memory.atomic.wait32` (browser main threads forbid blocking waits).
pub fn emit_spin_lock(b: &mut Vec<Ins>, lock_addr: u32) {
    use Ins::*;
    b.extend([
        Loop,
        I32Const(lock_addr as i32),
        I32Const(0),
        I32Const(1),
        AtomicMem(w::I32_ATOMIC_RMW_CMPXCHG, 0),
        BrIf(0),
        End,
    ]);
}

/// Releases a spinlock with a full fence before clearing the lock word.
pub fn emit_spin_unlock(b: &mut Vec<Ins>, lock_addr: u32) {
    use Ins::*;
    b.extend([
        AtomicFence,
        I32Const(lock_addr as i32),
        I32Const(0),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
    ]);
}

/// Threaded `futex(uaddr, op, val, timeout)` lowered directly onto
/// `memory.atomic.wait32` and `memory.atomic.notify`.
///
/// Params: 0 addr, 1 op, 2 val, 3 timeout (timespec* or 0).
/// Locals: 4 timeout_ns (i64), 5 wait_res (i32).
pub fn futex_threaded(wm: &mut w::Module, func_idx: u32) -> Result<(), String> {
    use Ins::*;
    let mut b = Vec::new();
    // FUTEX_WAKE (op & 127 == 1) -> memory.atomic.notify(addr, count)
    b.extend([
        LocalGet(1),
        I64Const(127),
        Num(w::I64_AND),
        I64Const(1),
        Num(w::I64_EQ),
        If,
        LocalGet(0),
        Num(w::I32_WRAP_I64),
        LocalGet(2),
        Num(w::I32_WRAP_I64),
        AtomicMem(w::MEMORY_ATOMIC_NOTIFY, 0),
        Num(w::I64_EXTEND_I32_U),
        Return,
        End,
    ]);
    // FUTEX_WAIT (op & 127 == 0) -> memory.atomic.wait32(addr, expected, timeout_ns)
    b.extend([
        LocalGet(1),
        I64Const(127),
        Num(w::I64_AND),
        Num(w::I64_EQZ),
        If,
        LocalGet(3),
        Num(w::I64_EQZ),
        If,
        I64Const(-1),
        LocalSet(4),
        Else,
        LocalGet(3),
        Num(w::I32_WRAP_I64),
        Load(w::I64_LOAD, 0),
        I64Const(1_000_000_000),
        Num(w::I64_MUL),
        LocalGet(3),
        Num(w::I32_WRAP_I64),
        Load(w::I64_LOAD, 8),
        Num(w::I64_ADD),
        LocalSet(4),
        End,
        LocalGet(0),
        Num(w::I32_WRAP_I64),
        LocalGet(2),
        Num(w::I32_WRAP_I64),
        LocalGet(4),
        AtomicMem(w::MEMORY_ATOMIC_WAIT32, 0),
        LocalTee(5),
        Num(w::I32_EQZ),
        If,
        I64Const(0),
        Return,
        End,
        LocalGet(5),
        I32Const(1),
        Num(w::I32_EQ),
        If,
        I64Const(-11), // EAGAIN: value did not match
        Return,
        End,
        I64Const(-110), // ETIMEDOUT
        Return,
        End,
    ]);
    b.push(I64Const(-38)); // ENOSYS
    push_func(
        wm,
        func_idx,
        &[VT::I64, VT::I64, VT::I64, VT::I64],
        &[VT::I64],
        &[VT::I64, VT::I32],
        b,
        "__firn_futex",
    )
}

/// `arch_prctl(code, addr)` on per-instance global `$tp` (Wasm globals are
/// thread-local per instance, matching x86-64 `fs_base` / aarch64 `tpidr_el0`).
pub fn arch_prctl(wm: &mut w::Module, func_idx: u32, g_tp: u32) -> Result<(), String> {
    use Ins::*;
    const ARCH_SET_FS: i64 = 4098;
    const ARCH_GET_FS: i64 = 4099;
    const ARCH_GET_TCB: i64 = 7937;
    let b = vec![
        LocalGet(0),
        I64Const(ARCH_SET_FS),
        Num(w::I64_EQ),
        If,
        LocalGet(1),
        GlobalSet(g_tp),
        I64Const(0),
        Return,
        End,
        LocalGet(0),
        I64Const(ARCH_GET_FS),
        Num(w::I64_EQ),
        LocalGet(0),
        I64Const(ARCH_GET_TCB),
        Num(w::I64_EQ),
        Num(w::I32_OR),
        If,
        LocalGet(1),
        Num(w::I32_WRAP_I64),
        GlobalGet(g_tp),
        Store(w::I64_STORE, 0),
        I64Const(0),
        Return,
        End,
        I64Const(-22), // EINVAL
    ];
    push_func(wm, func_idx, &[VT::I64, VT::I64], &[VT::I64], &[], b, "__firn_arch_prctl")
}

/// Spawns a worker via `firn.thread_spawn(arg, stack_top, ctid) -> i32`.
///
/// Atomically reserves a unique TID and publishes it to `*ctid` *before*
/// invoking the host, matching Linux `CLONE_PARENT_SETTID` so an immediate
/// `thread_wait` in the parent never mistakes a freshly started thread for an
/// already-exited one.
///
/// Params: 0 arg, 1 stack, 2 ctid (all i64).
/// Locals: 3 tid (i32), 4 ctid32 (i32), 5 rc (i32).
pub fn thread_spawn_rt(
    wm: &mut w::Module,
    func_idx: u32,
    h_thread_spawn: u32,
    rt_ctrl: u32,
) -> Result<(), String> {
    use Ins::*;
    let b = vec![
        LocalGet(2),
        Num(w::I32_WRAP_I64),
        LocalSet(4),
        I32Const((rt_ctrl + CTRL_NEXT_TID) as i32),
        I32Const(1),
        AtomicMem(w::I32_ATOMIC_RMW_ADD, 0),
        LocalSet(3),
        LocalGet(4),
        If,
        LocalGet(4),
        LocalGet(3),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        End,
        AtomicFence,
        LocalGet(0),
        Num(w::I32_WRAP_I64),
        LocalGet(1),
        Num(w::I32_WRAP_I64),
        LocalGet(4),
        Call(h_thread_spawn),
        LocalTee(5),
        I32Const(0),
        Num(w::I32_LE_S),
        If,
        LocalGet(4),
        If,
        LocalGet(4),
        I32Const(0),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        End,
        LocalGet(5),
        I32Const(0),
        Num(w::I32_LT_S),
        If,
        LocalGet(5),
        Num(w::I64_EXTEND_I32_S),
        Return,
        End,
        I64Const(-11), // EAGAIN
        Return,
        End,
        LocalGet(3),
        Num(w::I64_EXTEND_I32_U),
    ];
    push_func(
        wm,
        func_idx,
        &[VT::I64, VT::I64, VT::I64],
        &[VT::I64],
        &[VT::I32, VT::I32, VT::I32],
        b,
        "__firn_thread_spawn",
    )
}

/// Exported worker entry point `__thread_start_wasm(arg, stack_top, ctid)`.
///
/// The host instantiates the same module with the shared memory and calls this
/// function on the new worker/OS thread. On return it performs the
/// `CLONE_CHILD_CLEARTID` store-zero + `memory.atomic.notify` so `thread_wait`
/// wakes deterministically across both browsers and OrientOS `wasm-host`.
pub fn thread_start_wasm(
    wm: &mut w::Module,
    func_idx: u32,
    thread_entry: u32,
    thread_entry_has_ret: bool,
    g_sp: u32,
    g_tp: u32,
    g_tid: u32,
) -> Result<(), String> {
    use Ins::*;
    let mut b = vec![
        LocalGet(1),
        GlobalSet(g_sp),
        I64Const(0),
        GlobalSet(g_tp),
        LocalGet(2),
        If,
        LocalGet(2),
        AtomicMem(w::I32_ATOMIC_LOAD, 0),
        GlobalSet(g_tid),
        Else,
        I32Const(0),
        GlobalSet(g_tid),
        End,
        LocalGet(0),
        Num(w::I64_EXTEND_I32_U),
        Call(thread_entry),
    ];
    if thread_entry_has_ret {
        b.push(Drop);
    }
    b.extend([
        AtomicFence,
        LocalGet(2),
        If,
        LocalGet(2),
        I32Const(0),
        AtomicMem(w::I32_ATOMIC_STORE, 0),
        LocalGet(2),
        I32Const(i32::MAX),
        AtomicMem(w::MEMORY_ATOMIC_NOTIFY, 0),
        Drop,
        End,
    ]);
    push_func(
        wm,
        func_idx,
        &[VT::I32, VT::I32, VT::I32],
        &[],
        &[],
        b,
        "__thread_start_wasm",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_threads_mode_and_memory_limit() {
        assert_eq!(parse_threads_mode("auto").unwrap(), ThreadsMode::Auto);
        assert_eq!(parse_threads_mode("on").unwrap(), ThreadsMode::On);
        assert_eq!(parse_threads_mode("off").unwrap(), ThreadsMode::Off);
        assert!(parse_threads_mode("maybe").is_err());

        assert_eq!(parse_max_memory_mib("256").unwrap(), 4096);
        assert_eq!(parse_max_memory_mib("4096").unwrap(), MAX_MEMORY_PAGES);
        assert!(parse_max_memory_mib("0").is_err());
        assert!(parse_max_memory_mib("4097").is_err());
    }

    #[test]
    fn encodes_memory_custom_section_payload() {
        let p = memory_section_payload(130, 16384, true);
        assert_eq!(p.len(), 12);
        assert_eq!(u32::from_le_bytes(p[0..4].try_into().unwrap()), 130);
        assert_eq!(u32::from_le_bytes(p[4..8].try_into().unwrap()), 16384);
        assert_eq!(u32::from_le_bytes(p[8..12].try_into().unwrap()), 1);
    }
}
