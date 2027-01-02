use crate::target;
use std::cell::Cell;

thread_local! {
    static MODE: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn set(v: bool) {
    MODE.with(|c| c.set(Some(v)));
}

fn default_on() -> bool {
    target::active() == target::Target::X86_64
        && !target::windows()
        && !target::macos()
        && std::env::var_os("FIRN_USE_AS").is_none()
}

pub fn get() -> bool {
    MODE.with(|c| c.get()).unwrap_or_else(default_on)
}

/// A Windows executable or DLL is written by `pe_image.rs`, without `as` and `ld`,
/// unless `--asm-as` or FIRN_USE_AS asks for binutils. Object files (`-c`) still need `as`.
pub fn pe_direct() -> bool {
    target::windows()
        && !crate::prof::is_kernel()
        && MODE.with(|c| c.get()).unwrap_or_else(|| std::env::var_os("FIRN_USE_AS").is_none())
}
