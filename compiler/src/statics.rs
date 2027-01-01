// SPDX-License-Identifier: MPL-2.0
//! **ROUND 89** — global variables: `static` and `static mut` (SPEC §14.1
//! item 5).
//!
//! INTERFACE (fixed):
//!   `pub fn reset()`
//!   `pub fn register(name: &str, mutable: bool, bytes: Vec<u8>, align: u64)`
//!   `pub fn label_of(name: &str) -> String`
//!   `pub fn any() -> bool`
//!   `pub fn data_asm() -> String`
//!
//! ## Why this file exists at all
//!
//! Until this round Firn had `const` and nothing else. SPEC §14.1 item 5
//! named the three questions that had to be answered before a data section
//! could exist, and this round answers them:
//!
//! * **Initialisation order.** There is none, because there is nothing to
//!   order: the initialiser of a `static` must be evaluable AT COMPILE TIME.
//!   What lands in the object file is a finished sequence of octets, not a
//!   program that has to run before `main`. That removes the whole class of
//!   "static initialisation order fiasco" bugs by construction rather than
//!   by discipline. `comptime` (round 12, SPEC §6.4) is what makes this
//!   affordable — the language already had the evaluator.
//! * **The collector.** A `static Gc[T]` is **refused**, with a message that
//!   says why (`sema.rs::check_statics`). The root set of the collector is
//!   the stack plus the callee-saved registers (SPEC §3.5.3); a data section
//!   entry is neither, and making it one means teaching the collector to walk
//!   a second, differently shaped root list. Claiming to support it while the
//!   collector cannot see it would produce a use-after-free that no test
//!   would catch reliably. The honest answer is the refusal, and it costs the
//!   kernel nothing: the `kernel` profile has no collector at all (SPEC §2).
//! * **Threads.** A `static mut` is shared mutable state, and Firn has had
//!   real threads since round 49. The rule chosen here is the one a kernel
//!   can live with, because a kernel is the reason this round exists:
//!   **access is not protected and the compiler does not pretend otherwise**
//!   (SPEC §14.1.statics). Reading is plain; writing is plain too. What
//!   Firn gives you to make it safe are the atomic primitives of rounds
//!   47/49 (`atomic_add`, `atomic_cas`) and `Mutex` — used by hand, at the
//!   place where the sharing actually happens. Forbidding the plain write
//!   would have made `static mut` useless for exactly the code that needs
//!   it (an interrupt table, a scheduler's run queue, a page allocator's
//!   free list), all of which serialise access with their own lock or with
//!   interrupts disabled, and none of which can express that to a compiler
//!   that has no ownership system yet.
//!
//! ## Which section
//!
//! | `static` | contents | section |
//! |---|---|---|
//! | `mut` | all octets zero | `.bss` (`.zero n`, no space in the file) |
//! | `mut` | anything else | `.data` |
//! | not `mut` | anything | `.rodata` (the loader maps it read-only) |
//!
//! An immutable all-zero `static` deliberately does NOT go to `.bss`:
//! `.bss` is writable, and putting a value there that the program promised
//! not to change would give away the one guarantee the missing `mut` buys.
//!
//! ## The name in the object file
//!
//! `.Lstatic_<name>`, where `<name>` is the name AFTER the module system has
//! mangled it (`modules.rs::mangle`, `vec__COUNT`). A local label is enough
//! because every module of one program is merged into ONE `fir::Module` and
//! therefore into one object file (SPEC §14.1 item 15) — there is no second
//! translation unit that could need to resolve it.

use std::cell::RefCell;

/// One global variable, ready to be written out.
#[derive(Clone)]
pub struct StaticInfo {
    /// Name after module mangling.
    pub name: String,
    pub mutable: bool,
    /// The finished initial value, little endian, exactly `size_of(ty)` long.
    pub bytes: Vec<u8>,
    pub align: u64,
    /// r679: (offset, label): eight octets that take the address of `label`
    pub relocs: Vec<(u64, String)>,
    /// Round GAPS: the octets of a `str` literal (`intern_text`), not a
    /// declared `static`. They go to `.rodata` like an immutable static but
    /// do not change how the program is linked (see `any`).
    pub text: bool,
}

thread_local! {
    static TABLE: RefCell<Vec<StaticInfo>> = const { RefCell::new(Vec::new()) };
    /// Worker threads of the parallel optimizer (`parfn.rs`) do not own the
    /// table; they carry this read-only copy of the sizes of the immutable
    /// statics instead. `None` on the compiling thread.
    static SIZES: RefCell<Option<std::sync::Arc<crate::fx::HashMap<String, u64>>>> = const { RefCell::new(None) };
}

/// Name -> size of every immutable static, the same answer `rodata_size`
/// gives from the table (first immutable entry of a name wins).
pub(crate) fn rodata_sizes() -> std::sync::Arc<crate::fx::HashMap<String, u64>> {
    let mut m: crate::fx::HashMap<String, u64> = crate::fx::HashMap::default();
    TABLE.with(|t| {
        for s in t.borrow().iter() {
            if !s.mutable {
                m.entry(s.name.clone()).or_insert(s.bytes.len() as u64);
            }
        }
    });
    std::sync::Arc::new(m)
}

/// Install the copy made by `rodata_sizes` on the calling (worker) thread.
pub(crate) fn rodata_sizes_install(m: std::sync::Arc<crate::fx::HashMap<String, u64>>) {
    SIZES.with(|s| *s.borrow_mut() = Some(m));
}

/// Empties the table — between compilations of the SAME process (module
/// tests, `--package`), exactly like `panic_rt::reset`.
pub fn reset() {
    TABLE.with(|t| t.borrow_mut().clear());
}

/// Records one `static`. The order of the calls is the order of the
/// declarations, and that is the order the data section comes out in — two
/// runs of the same compiler on the same source produce the same octets.
pub fn register(name: &str, mutable: bool, bytes: Vec<u8>, align: u64) {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        if t.iter().any(|s| s.name == name) {
            return;
        }
        t.push(StaticInfo {
            name: name.to_string(),
            mutable,
            bytes,
            align: align.max(1),
            relocs: Vec::new(),
            text: false,
        });
    });
}

/// r679: the address fields of the `static` `name` (registered before).
pub fn relocate(name: &str, relocs: Vec<(u64, String)>) {
    TABLE.with(|t| {
        if let Some(s) = t.borrow_mut().iter_mut().find(|s| s.name == name) {
            s.relocs = relocs;
        }
    });
}

/// Round GAPS: the place of a `str` literal's octets -- one `.rodata`
/// entry per distinct octet sequence, shared by every literal that spells
/// it. Returns the name for `Op::GlobalAddr`.
///
/// Until this round the octets were written into the frame of the function
/// that spelled the literal (round 70, "the honest price"), which made
/// `fn f() -> str { return "x" }` hand out the address of a dead frame: the
/// caller read whatever the next call had put there (`f"{f()}"` printed
/// zeros under `--no-opt`, docs/GAPS.md B18). A literal is a constant;
/// its octets now live as long as the program.
///
/// The name carries a `#`, which no Firn identifier can, so it can never
/// meet a declared `static` (`label_of` turns it into `.`).
pub fn intern_text(bytes: &[u8]) -> String {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        let mut name = text_name(bytes);
        while let Some(s) = t.iter().find(|s| s.text && s.name == name) {
            if s.bytes == bytes {
                return name;
            }
            name.push('x');
        }
        t.push(StaticInfo { name: name.clone(), mutable: false, bytes: bytes.to_vec(), align: 1, relocs: Vec::new(), text: true });
        name
    })
}

/// The name follows from the octets and not from a running number: a literal
/// that joins the program must not rename the others, because every function
/// that mentions one would look changed to the function cache.
fn text_name(bytes: &[u8]) -> String {
    let mut h = crate::keyhash::KeyHasher::new();
    h.push(bytes);
    format!("text#{:016x}", h.value() as u64)
}

pub(crate) fn snapshot() -> Vec<StaticInfo> {
    TABLE.with(|t| t.borrow().clone())
}

pub(crate) fn restore(entries: Vec<StaticInfo>) {
    TABLE.with(|t| *t.borrow_mut() = entries);
}

/// Keeps only the entries `keep` names (`prune.rs`).
pub fn retain(keep: impl Fn(&str) -> bool) {
    TABLE.with(|t| {
        let mut t = t.borrow_mut();
        // what a kept `static` points at stays too (r679)
        let targets: Vec<String> =
            t.iter().filter(|s| keep(&s.name)).flat_map(|s| s.relocs.iter().map(|(_, l)| l.clone())).collect();
        t.retain(|s| keep(&s.name) || targets.contains(&label_of(&s.name)));
    });
}

/// The labels the initial values point at.
pub(crate) fn targets() -> crate::fx::HashSet<String> {
    TABLE.with(|t| t.borrow().iter().flat_map(|s| s.relocs.iter().map(|(_, label)| label.clone())).collect())
}

pub(crate) fn retain_texts(keep: impl Fn(&str) -> bool) {
    TABLE.with(|t| t.borrow_mut().retain(|s| !s.text || keep(&s.name)));
}

/// Is there anything to write out at all (declared statics OR literal
/// octets)? The code generators ask this; the linker asks `any`.
pub fn any_data() -> bool {
    TABLE.with(|t| !t.borrow().is_empty())
}

/// The assembler label of a `static`.
pub fn label_of(name: &str) -> String {
    format!(".Lstatic_{}", crate::modules::asm_name(name))
}

/// Does this program have a `static` at all? Only then is a data section
/// written; a program without one carries not one byte of this.
pub fn any() -> bool {
    TABLE.with(|t| t.borrow().iter().any(|s| !s.text))
}

/// TEMPO 15: the size of an IMMUTABLE `static` (it sits in `.rodata`, so no
/// store of the program can ever change it), `None` for a `static mut` or an
/// unknown name. `licm.rs` asks: a load from there is loop invariant.
pub fn rodata_size(name: &str) -> Option<u64> {
    if let Some(r) = SIZES.with(|s| s.borrow().as_ref().map(|m| m.get(name).copied())) {
        return r;
    }
    TABLE.with(|t| {
        t.borrow()
            .iter()
            .find(|s| s.name == name && !s.mutable)
            .map(|s| s.bytes.len() as u64)
    })
}

/// Is `name` a registered `static`? (`escape.rs` asks: the address of a
/// global may leave a frame, unlike the address of a local.)
pub fn is_static(name: &str) -> bool {
    TABLE.with(|t| t.borrow().iter().any(|s| s.name == name && !s.text))
}

fn p2align(a: u64) -> u32 {
    let mut k = 0;
    let mut v = 1u64;
    while v < a && k < 16 {
        v <<= 1;
        k += 1;
    }
    k
}

/// The octets, with the address fields written as `.quad label`.
fn image_asm(out: &mut String, bytes: &[u8], relocs: &[(u64, String)]) {
    let mut sorted: Vec<&(u64, String)> = relocs.iter().collect();
    sorted.sort();
    let mut done = 0;
    for (at, label) in sorted {
        let at = *at as usize;
        bytes_asm(out, &bytes[done..at]);
        out.push_str(&format!("    .quad {}\n", label));
        done = at + 8;
    }
    bytes_asm(out, &bytes[done..]);
}

fn bytes_asm(out: &mut String, bytes: &[u8]) {
    for row in bytes.chunks(16) {
        out.push_str("    .byte ");
        for (i, b) in row.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&b.to_string());
        }
        out.push('\n');
    }
}

/// `.bss` / `.data` / `.rodata` for every `static` of this program, in
/// declaration order, then the texts by name: they are found in the order the
/// functions are lowered in, which a build of the changed functions only does
/// not know. Identical text on x86-64 and on aarch64 — a data
/// section has no instructions in it, so there is nothing per-machine to
/// decide here.
pub fn data_asm() -> String {
    let mut out = String::new();
    TABLE.with(|t| {
        let t = t.borrow();
        if t.is_empty() {
            return;
        }
        let mut texts: Vec<&StaticInfo> = t.iter().filter(|s| s.text).collect();
        texts.sort_by(|a, b| a.name.cmp(&b.name));
        for s in t.iter().filter(|s| !s.text).chain(texts) {
            let zero = s.bytes.iter().all(|b| *b == 0) && s.relocs.is_empty();
            let section = if !s.mutable && s.relocs.is_empty() {
                crate::target::rodata()
            } else if !s.mutable {
                crate::target::reloc_rodata()
            } else if zero {
                crate::target::bss()
            } else {
                ".section .data"
            };
            out.push_str(section);
            out.push('\n');
            out.push_str(&format!("    .p2align {}\n", p2align(s.align)));
            out.push_str(&format!("{}:\n", label_of(&s.name)));
            if s.mutable && zero {
                out.push_str(&format!("    .zero {}\n", s.bytes.len().max(1)));
            } else if s.bytes.is_empty() {
                out.push_str("    .zero 1\n");
            } else {
                image_asm(&mut out, &s.bytes, &s.relocs);
            }
        }
        out.push_str(".text\n");
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_mutable_goes_to_bss() {
        reset();
        register("COUNT", true, vec![0; 8], 8);
        let s = data_asm();
        assert!(s.contains(".section .bss"), "{}", s);
        assert!(s.contains(".zero 8"), "{}", s);
        reset();
    }

    #[test]
    fn value_and_mutable_goes_to_data() {
        reset();
        register("N", true, vec![7, 0, 0, 0], 4);
        let s = data_asm();
        assert!(s.contains(".section .data"), "{}", s);
        assert!(s.contains(".byte 7, 0, 0, 0"), "{}", s);
        reset();
    }

    #[test]
    fn immutable_with_addresses_is_relocated_in_a_library() {
        reset();
        register("NAMES", false, vec![0; 8], 8);
        relocate("NAMES", vec![(0, "label".to_string())]);
        assert!(data_asm().contains(".section .rodata"));
        crate::target::pic_set(true);
        let s = data_asm();
        crate::target::pic_set(false);
        assert!(s.contains(".section .data.rel.ro"), "{}", s);
        assert!(!s.contains(".section .rodata"), "{}", s);
        reset();
    }

    #[test]
    fn immutable_goes_to_rodata_even_when_zero() {
        reset();
        register("T", false, vec![0; 4], 4);
        let s = data_asm();
        assert!(s.contains(".section .rodata"), "{}", s);
        assert!(!s.contains(".section .bss"), "{}", s);
        reset();
    }
}
