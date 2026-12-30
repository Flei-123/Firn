// SPDX-License-Identifier: MPL-2.0
//! **Round 80 — the target machine.**
//!
//! Up to round 79 there was exactly ONE machine: x86-64. It was not written
//! anywhere, because it did not have to be — every place that produced
//! machine code produced that one. That is precisely what made Firn a
//! one-machine language: the boundary between the intermediate
//! representation and the machine was not drawn, it was only *believed*.
//!
//! This file draws it. It holds
//!
//!   * which machine the current compilation is for (`--target=`),
//!   * the two names of the assembler and the linker that belong to it,
//!   * the small handful of assembler directives whose MEANING differs
//!     between the two ports of GNU as (`.align` counts bytes on x86 and
//!     powers of two on AArch64 — the same line would mean something else).
//!
//! Everything else about a machine lives in its code generator
//! (`codegen_x86.rs`, `codegen_a64.rs`) and in `syscalls.rs`.
//!
//! **The x86-64 path must not change.** Every function here answers for
//! `Target::X86_64` exactly what stood in the source before, character for
//! character; the aarch64 answers are the additions.
//!
//! **ROUND WASM** adds a third target that is no machine at all:
//! `wasm32-browser`, a WebAssembly module for a web page
//! (`codegen_wasm.rs`). It has no assembler and no linker -- the code
//! generator writes the binary module itself -- so the two tool names are
//! empty for it and `main.rs` never asks for them.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    Aarch64,
    Wasm32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Linux,
    None,
    Browser,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    X86_64,
    Aarch64,
    X86_64None,
    Aarch64None,
    /// ROUND WASM: WebAssembly 1.0 (plus sign extension, non-trapping
    /// float-to-int and bulk memory), 32-bit linear memory, a browser host.
    Wasm32Browser,
}

impl Target {
    /// The name as it is written on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Target::X86_64 if windows() => "x86_64-windows",
            Target::X86_64 if macos() => "x86_64-macos",
            Target::Aarch64 if macos() => "aarch64-macos",
            Target::X86_64 => "x86_64-linux",
            Target::Aarch64 => "aarch64-linux",
            Target::Wasm32Browser => "wasm32-browser",
            Target::X86_64None => "x86_64-none",
            Target::Aarch64None => "aarch64-none",
        }
    }
    pub fn arch(self) -> Arch {
        match self {
            Target::X86_64 | Target::X86_64None => Arch::X86_64,
            Target::Aarch64 | Target::Aarch64None => Arch::Aarch64,
            Target::Wasm32Browser => Arch::Wasm32,
        }
    }
    pub fn os(self) -> Os {
        match self {
            Target::X86_64 | Target::Aarch64 => Os::Linux,
            Target::X86_64None | Target::Aarch64None => Os::None,
            Target::Wasm32Browser => Os::Browser,
        }
    }
    pub fn is_freestanding(self) -> bool {
        self.os() == Os::None
    }
    /// Does this target produce a WebAssembly module instead of machine
    /// code through `as`/`ld`?
    pub fn is_wasm(self) -> bool {
        self == Target::Wasm32Browser
    }
    /// The assembler for this machine.
    pub fn assembler(self) -> &'static str {
        match self {
            // ROUND WINDOWS: the same instruction set, but `as` writes ELF
            // and a PE image cannot be built out of ELF objects -- the COFF
            // port of the same binutils does the job (compiler/src/win.rs).
            Target::X86_64 if windows() => "x86_64-w64-mingw32-as",
            Target::X86_64 | Target::Aarch64 if macos() => "clang",
            Target::X86_64 | Target::X86_64None => "as",
            Target::Aarch64 | Target::Aarch64None => "aarch64-linux-gnu-as",
            Target::Wasm32Browser => "",
        }
    }
    /// The arguments the assembler needs in front of `-o`.
    pub fn as_flags(self) -> &'static [&'static str] {
        match self {
            Target::X86_64 if windows() => &[],
            Target::X86_64 | Target::X86_64None => &["--64"],
            Target::Aarch64 | Target::Aarch64None | Target::Wasm32Browser => &[],
        }
    }
    /// The linker for this machine.
    pub fn linker(self) -> &'static str {
        match self {
            Target::X86_64 if windows() => "x86_64-w64-mingw32-ld",
            Target::X86_64 | Target::Aarch64 if macos() => "ld64.lld",
            Target::X86_64 | Target::X86_64None => "ld",
            Target::Aarch64 | Target::Aarch64None => "aarch64-linux-gnu-ld",
            Target::Wasm32Browser => "",
        }
    }
    /// `.align N` counts BYTES in the x86 port of GNU as and POWERS OF TWO
    /// in the AArch64 port. `.balign` counts bytes in both — but writing it
    /// on x86 too would change the emitted text of the existing path, and
    /// round 80 promised not to. So the directive is asked for, not written.
    pub fn align_directive(self, bytes: u64) -> String {
        match self {
            Target::X86_64 | Target::X86_64None => format!(".align {}", bytes),
            // The data texts of gc.rs, iface.rs and fnval.rs are READ by
            // codegen_wasm.rs; `.balign` says bytes without ambiguity.
            Target::Aarch64 | Target::Aarch64None | Target::Wasm32Browser => {
                format!(".balign {}", bytes)
            }
        }
    }
}

thread_local! {
    static ACTIVE: Cell<Target> = const { Cell::new(Target::X86_64) };
    /// ROUND TEMPO 2 -- `--cpu=avx`. Off until someone switches it on: a
    /// program that is translated with AVX does not run at all on a machine without
    /// AVX, and the baseline of x86-64 is SSE2.
    static AVX: Cell<bool> = const { Cell::new(false) };
    /// ROUND MOBIL (Certus): position independent code for a shared
    /// library (`.so`). Default OFF — the path for programmes and for
    /// Osum stays character for character the one it was.
    static PIC: Cell<bool> = const { Cell::new(false) };
    /// `--shared`: the output is a shared object; a program without `fn main`
    /// is fine (the exports are the entry points).
    static SHARED: Cell<bool> = const { Cell::new(false) };
    /// FIRN r64: the program runs as an Android app. On x86_64 that
    /// changes the SYSTEM CALLS: Android's seccomp filter for apps kills a
    /// process on the legacy calls bionic itself never makes (measured in
    /// the emulator: dup2 = 33 and chmod = 90 end in SIGSYS), so they are
    /// written as their `*at`/`3` forms -- what the aarch64 table has
    /// always done, because aarch64 never had the legacy calls.
    static ANDROID: Cell<bool> = const { Cell::new(false) };
    /// ROUND WINDOWS (r33): the program runs on Windows. The instruction set
    /// is x86-64 and every instruction the code generators write stays the
    /// same; what changes is the binary format (PE/COFF), the calling
    /// convention at the outer boundary (win.rs) and the system calls,
    /// which go to the seam written in Firn (win_seam.rs).
    static WINDOWS: Cell<bool> = const { Cell::new(false) };
    static MACOS: Cell<bool> = const { Cell::new(false) };
}

pub fn macos() -> bool {
    MACOS.with(|m| m.get())
}

/// Is this a Windows build (`--target=x86_64-windows`)?
pub fn windows() -> bool {
    WINDOWS.with(|w| w.get())
}

/// `--cpu=<baseline|avx>`. `Err` = unbekannter Name.
pub fn cpu_set(name: &str) -> Result<(), String> {
    let on = match name {
        "baseline" | "x86-64" | "sse2" => false,
        "avx" | "x86-64-v3" | "avx2" => true,
        other => {
            return Err(format!(
                "unknown CPU level '{}' (allowed: baseline, avx)",
                other
            ))
        }
    };
    AVX.with(|a| a.set(on));
    Ok(())
}

/// May the three-operand form (VEX) be used?
///
/// The environment variable `FIRN_CPU=avx` acts like the switch position -- with it
/// the full test series can be run once in every stage without touching every
/// tool in the tree.
pub fn avx() -> bool {
    if AVX.with(|a| a.get()) {
        return true;
    }
    matches!(std::env::var("FIRN_CPU"), Ok(v) if v == "avx" || v == "x86-64-v3" || v == "avx2")
}

/// Is this an Android build (`--target=x86_64-android|aarch64-android`)?
pub fn android() -> bool {
    ANDROID.with(|a| a.get())
}

/// `--pic`. Moves the tables that hold ABSOLUTE addresses out of the
/// read-only `.rodata` into `.data.rel.ro`, which is writable while the
/// loader relocates and read-only afterwards.
///
/// WHY THIS IS NEEDED, measured and not guessed: a `.so` in which a
/// relocation points into a read-only section carries `TEXTREL` in its
/// dynamic section. Android's loader refuses such a library outright
/// from API 23 on. Measured on `lib/paint/b3_main.fi` for aarch64: 135
/// `R_AARCH64_ABS64` in `.rodata`, all of them jump tables of dense
/// `switch` expressions, plus the tables of the collector, of the
/// interfaces and of the function values.
pub fn pic_set(on: bool) {
    PIC.with(|p| p.set(on));
}

/// `--shared`: build a shared object (see `main.rs::link_shared`).
pub fn shared_set(on: bool) {
    SHARED.with(|p| p.set(on));
}

/// Is a shared object being built?
pub fn shared() -> bool {
    SHARED.with(|p| p.get())
}

/// Does the thread pointer register belong to the HOST (a `.so`, or bionic on Android)?
/// Then the runtime never writes it and finds its thread block by stack range.
pub fn host_tp() -> bool {
    shared() || android()
}

/// Is this compilation position independent?
pub fn pic() -> bool {
    PIC.with(|p| p.get())
}

/// The read-only data section. A Windows PE gets `"dr"`, otherwise mingw `as`
/// makes `.rodata` read+write (0xC0000040).
pub fn rodata() -> &'static str {
    if windows() {
        ".section .rodata,\"dr\""
    } else {
        ".section .rodata"
    }
}

/// The zero-filled writable section. PE has its own flag letters: the ELF form does not assemble
/// for a Windows build.
pub fn bss() -> &'static str {
    if windows() {
        ".section .bss,\"bw\""
    } else {
        ".section .bss,\"aw\",@nobits"
    }
}

/// The section for a table that holds addresses. Without `--pic`
/// exactly what stood there before.
pub fn reloc_rodata() -> &'static str {
    if pic() {
        ".section .data.rel.ro"
    } else {
        rodata()
    }
}

/// `--target=<name>`. `Err` = unknown name.
pub fn flag_set(name: &str) -> Result<(), String> {
    let mut on_android = false;
    let mut on_windows = false;
    let mut on_macos = false;
    let t = match name {
        "x86_64-linux" | "x86-64-linux" | "x86_64" => Target::X86_64,
        "aarch64-linux" | "arm64-linux" | "aarch64" => Target::Aarch64,
        // FIRN r64: the same machines as an Android app (see `android`).
        "x86_64-android" => {
            on_android = true;
            Target::X86_64
        }
        "aarch64-android" => {
            on_android = true;
            Target::Aarch64
        }
        "wasm32-browser" | "wasm32" => Target::Wasm32Browser,
        "x86_64-none" | "x86-64-none" | "x86_64-unknown-none" | "x86_64-none-elf" => {
            Target::X86_64None
        }
        "aarch64-none" | "arm64-none" | "aarch64-unknown-none" | "aarch64-none-elf" => {
            Target::Aarch64None
        }
        // ROUND WINDOWS (r33): x86-64 with Windows underneath (see `windows`).
        "x86_64-windows" | "x86_64-pc-windows" | "x86_64-w64-mingw32" => {
            on_windows = true;
            Target::X86_64
        }
        "aarch64-macos" | "arm64-macos" | "aarch64-apple-darwin" => {
            on_macos = true;
            Target::Aarch64
        }
        "x86_64-macos" | "x86_64-apple-darwin" => {
            on_macos = true;
            Target::X86_64
        }
        other => {
            return Err(format!(
                "unknown target '{}' (allowed: x86_64-linux, aarch64-linux, wasm32-browser, x86_64-android, aarch64-android, x86_64-windows, x86_64-none, aarch64-none, aarch64-macos, x86_64-macos)",
                other
            ))
        }
    };
    ACTIVE.with(|a| a.set(t));
    ANDROID.with(|a| a.set(on_android));
    WINDOWS.with(|w| w.set(on_windows));
    MACOS.with(|m| m.set(on_macos));
    Ok(())
}

/// The PLATFORM DIRECTORY of this compilation (fUi app layer, 29.09.2026).
///
/// `import` looks into `<search dir>/@<platform>/` before `<search dir>/`
/// for `$FIRNLIB` and the installed `lib/` (see `modules::resolve`, step
/// 5a). That is how ONE source file -- `import fui.app` -- gets the X11
/// window loop natively and the canvas host in the browser, without a
/// symlink next to the program and without the program knowing either.
/// The names are directories, not identifiers: `@` cannot start a module
/// name, so no `import` can reach one by accident.
pub fn platform_dir() -> &'static str {
    if active().is_wasm() {
        "@web"
    } else if android() {
        "@android"
    } else if macos() {
        "@macos"
    } else if windows() {
        // Round PACK: a window program for Windows needs the Win32 back end
        // and a font from C:\Windows\Fonts, not the X11 pair that "@linux"
        // holds (lib/@windows/ has the two files that differ; everything
        // else a program imports is found in the library directory itself).
        "@windows"
    } else {
        "@linux"
    }
}

/// The machine of this compilation unit.
pub fn active() -> Target {
    ACTIVE.with(|a| a.get())
}

pub fn arch() -> Arch {
    active().arch()
}

// Optimizer passes pick by CPU, never by `Target`: `<arch>-none` is the same switch as a kernel
// build and has to give the same code (tools/freestanding/none.sh).
/// The 64-bit register machines. Late passes that only rewrite FIR ask this.
pub fn native_machine() -> bool {
    matches!(arch(), Arch::X86_64 | Arch::Aarch64)
}

/// x86-64 with or without an operating system under it.
pub fn x86_64_machine() -> bool {
    arch() == Arch::X86_64
}

pub fn freestanding() -> bool {
    active().is_freestanding()
}

/// `.align`/`.balign` of the active machine (see `Target::align_directive`).
pub fn align(bytes: u64) -> String {
    active().align_directive(bytes)
}

/// Copy of every per-compilation switch of this module, for threads that
/// work on behalf of the compiling thread (`parfn.rs`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    active: Target,
    avx: bool,
    pic: bool,
    shared: bool,
    android: bool,
    windows: bool,
    macos: bool,
}

/// The switches of the calling thread.
pub(crate) fn state() -> State {
    State {
        active: ACTIVE.with(|a| a.get()),
        avx: AVX.with(|a| a.get()),
        pic: PIC.with(|a| a.get()),
        shared: SHARED.with(|a| a.get()),
        android: ANDROID.with(|a| a.get()),
        windows: WINDOWS.with(|a| a.get()),
        macos: MACOS.with(|a| a.get()),
    }
}

/// Make the calling thread see the switches of `s`.
pub(crate) fn set_state(s: State) {
    ACTIVE.with(|a| a.set(s.active));
    AVX.with(|a| a.set(s.avx));
    PIC.with(|a| a.set(s.pic));
    SHARED.with(|a| a.set(s.shared));
    ANDROID.with(|a| a.set(s.android));
    WINDOWS.with(|a| a.set(s.windows));
    MACOS.with(|a| a.set(s.macos));
}

/// Reset — only for the module tests, which compile several programs in one
/// process (the same reason `prof::reset` exists).
#[cfg(test)]
pub fn reset() {
    ACTIVE.with(|a| a.set(Target::X86_64));
    PIC.with(|p| p.set(false));
    SHARED.with(|p| p.set(false));
    ANDROID.with(|a| a.set(false));
    WINDOWS.with(|w| w.set(false));
    MACOS.with(|w| w.set(false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_dir_follows_the_target() {
        reset();
        assert_eq!(platform_dir(), "@linux");
        flag_set("aarch64-linux").unwrap();
        assert_eq!(platform_dir(), "@linux");
        flag_set("x86_64-android").unwrap();
        assert_eq!(platform_dir(), "@android");
        flag_set("wasm32-browser").unwrap();
        assert_eq!(platform_dir(), "@web");
        flag_set("x86_64-windows").unwrap();
        assert_eq!(platform_dir(), "@windows");
        reset();
    }

    #[test]
    fn default_is_x86_and_align_stays_byte_counted() {
        reset();
        assert_eq!(active(), Target::X86_64);
        assert_eq!(align(8), ".align 8");
        flag_set("aarch64-linux").unwrap();
        assert_eq!(active(), Target::Aarch64);
        assert_eq!(align(8), ".balign 8");
        reset();
    }

    #[test]
    fn macos_targets_are_known_and_use_the_llvm_tools() {
        reset();
        flag_set("aarch64-macos").unwrap();
        assert_eq!(active(), Target::Aarch64);
        assert!(macos());
        assert_eq!(active().name(), "aarch64-macos");
        assert_eq!(active().linker(), "ld64.lld");
        assert_eq!(platform_dir(), "@macos");
        flag_set("x86_64-macos").unwrap();
        assert_eq!(active().name(), "x86_64-macos");
        flag_set("x86_64-linux").unwrap();
        assert!(!macos());
        reset();
    }

    #[test]
    fn unknown_target_is_refused() {
        assert!(flag_set("sparc").is_err());
    }

    #[test]
    fn the_browser_is_a_target_without_tools() {
        reset();
        flag_set("wasm32-browser").unwrap();
        assert!(active().is_wasm());
        assert_eq!(active().name(), "wasm32-browser");
        assert_eq!(active().assembler(), "");
        assert_eq!(align(8), ".balign 8");
        reset();
        assert!(!active().is_wasm());
    }

    #[test]
    fn the_two_axes_are_really_independent() {
        reset();
        for (name, arch, os) in [
            ("x86_64-linux", Arch::X86_64, Os::Linux),
            ("x86_64-none", Arch::X86_64, Os::None),
            ("aarch64-linux", Arch::Aarch64, Os::Linux),
            ("aarch64-none", Arch::Aarch64, Os::None),
        ] {
            flag_set(name).unwrap();
            assert_eq!(active().arch(), arch, "{}", name);
            assert_eq!(active().os(), os, "{}", name);
            assert_eq!(active().name(), name, "{}", name);
        }
        reset();
    }

    #[test]
    fn a_freestanding_target_uses_the_same_binutils_as_its_arch() {
        reset();
        flag_set("x86_64-none").unwrap();
        assert_eq!(active().assembler(), "as");
        assert_eq!(active().as_flags(), &["--64"]);
        assert_eq!(align(8), ".align 8");
        flag_set("aarch64-none").unwrap();
        assert_eq!(active().assembler(), "aarch64-linux-gnu-as");
        assert!(active().as_flags().is_empty());
        assert_eq!(align(8), ".balign 8");
        reset();
    }

    #[test]
    fn the_long_triple_names_mean_the_same_thing() {
        reset();
        for n in ["aarch64-none", "aarch64-none-elf", "aarch64-unknown-none", "arm64-none"] {
            flag_set(n).unwrap();
            assert_eq!(active(), Target::Aarch64None, "{}", n);
        }
        reset();
    }

    #[test]
    fn only_the_none_targets_are_freestanding() {
        reset();
        assert!(!freestanding());
        flag_set("aarch64-linux").unwrap();
        assert!(!freestanding());
        flag_set("x86_64-none").unwrap();
        assert!(freestanding());
        flag_set("aarch64-none").unwrap();
        assert!(freestanding());
        reset();
    }
}
