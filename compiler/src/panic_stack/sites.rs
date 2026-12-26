// SPDX-License-Identifier: MPL-2.0
//! Reads the finished assembler text: the functions, how each keeps its frame,
//! and every place a panic can stand in or run through.

use crate::target::Arch;

/// Position of a site, as `.loc` (x86-64) or the call marker (AArch64) say it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Pos {
    /// 1-based, as in `.file`; 0 = none.
    pub(super) file: u32,
    pub(super) line: u32,
    /// Index into `Func::inlined` (1-based), 0 = not inlined.
    pub(super) inl: u32,
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Kind {
    /// The branch of a failed check into the trampoline.
    Panic,
    /// A call of the library's trace hook.
    Trace,
    Direct(String),
    Indirect,
}

pub(super) struct Site {
    pub(super) line: usize,
    pub(super) pos: Pos,
    pub(super) kind: Kind,
}

pub(super) struct Function {
    pub(super) label: String,
    /// 0 = frame pointer chain; `n` = no frame, the return address is at
    /// `[sp + 8 * (n - 1)]` (AArch64: in the link register, `n` = 1).
    pub(super) frame: u32,
    pub(super) sites: Vec<Site>,
}

pub(super) struct Symbols {
    pub(super) trace: String,
    /// The child of `clone` starts on an empty frame chain: the walk must end
    /// here, so the call of the entry function is no site.
    pub(super) thread_entry: String,
}

/// The functions that start in `range`; site lines are indices into `lines`.
pub(super) fn scan(
    lines: &[&str],
    range: std::ops::Range<usize>,
    arch: Arch,
    syms: &Symbols,
    is_function: &dyn Fn(&str) -> bool,
) -> Vec<Function> {
    let mut out: Vec<Function> = Vec::new();
    let mut pos = Pos::default();
    for (i, line) in lines.iter().enumerate().take(range.end).skip(range.start) {
        let t = line.trim();
        if let Some(label) = t.strip_suffix(':').filter(|l| is_function(l)) {
            pos = Pos::default();
            out.push(Function { label: label.to_string(), frame: frame_of(&lines[i + 1..], arch), sites: Vec::new() });
        } else if let Some(rest) = t.strip_prefix(".loc ") {
            pos = parse_loc(rest);
        } else if let Some(kind) = classify(t, arch, syms) {
            if let Some(f) = out.last_mut() {
                let pos = marker(t).unwrap_or(pos);
                f.sites.push(Site { line: i, pos, kind });
            }
        }
    }
    out
}

/// `file line col [discriminator chain]`
fn parse_loc(rest: &str) -> Pos {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let number = |k: usize| words.get(k).and_then(|w| w.parse().ok()).unwrap_or(0);
    let inl = if words.get(3) == Some(&"discriminator") { number(4) } else { 0 };
    Pos { file: number(0), line: number(1), inl }
}

/// The AArch64 emitter has no `.loc`; it appends `// @file line chain` to
/// calls and panic branches (`Emitter::line`).
fn marker(line: &str) -> Option<Pos> {
    let (_, m) = line.split_once("// @")?;
    let mut n = m.split_whitespace().map(|w| w.parse().unwrap_or(0));
    Some(Pos { file: n.next()?, line: n.next()?, inl: n.next()? })
}

fn instructions<'a>(lines: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    lines.iter().map(|l| l.trim()).filter(|t| !(t.is_empty() || t.starts_with(".loc ") || t.starts_with('#') || t.starts_with("//")))
}

fn frame_of(body: &[&str], arch: Arch) -> u32 {
    let mut code = instructions(body);
    let first = code.next().unwrap_or("");
    if arch == Arch::Aarch64 {
        return u32::from(!first.starts_with("stp x29, x30"));
    }
    if first == "push rbp" && code.next() == Some("mov rbp, rsp") {
        return 0;
    }
    1 + instructions(body).take_while(|t| t.starts_with("push ")).count() as u32
}

fn classify(t: &str, arch: Arch, syms: &Symbols) -> Option<Kind> {
    let (call, jump) = if arch == Arch::Aarch64 { ("bl ", "b ") } else { ("call ", "jmp ") };
    let entries = [crate::panic_rt::TRAMPOLINE, crate::panic_rt::TRAMPOLINE_INDEX];
    let t = t.split(" #").next()?.split(" //").next()?.trim_end();
    if t.strip_prefix(jump).is_some_and(|x| entries.contains(&x)) {
        return Some(Kind::Panic);
    }
    if arch == Arch::Aarch64 && t.starts_with("blr ") {
        return Some(Kind::Indirect);
    }
    let target = t.strip_prefix(call)?;
    if target.starts_with(".L") || target == syms.thread_entry {
        return None;
    }
    if target == syms.trace {
        return Some(Kind::Trace);
    }
    if arch != Arch::Aarch64 && (target.contains('[') || is_x86_register(target)) {
        return Some(Kind::Indirect);
    }
    Some(Kind::Direct(target.to_string()))
}

fn is_x86_register(t: &str) -> bool {
    const REGISTERS: [&str; 15] =
        ["rax", "rbx", "rcx", "rdx", "rsi", "rdi", "rbp", "r8", "r9", "r10", "r11", "r12", "r13", "r14", "r15"];
    REGISTERS.contains(&t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn syms() -> Symbols {
        Symbols { trace: "_F0.rt__panic_trace".to_string(), thread_entry: "_F0.__thread_entry".to_string() }
    }

    #[test]
    fn frames_and_sites_of_both_kinds_of_function() {
        let asm = "f:\n    push rbp\n    mov rbp, rsp\n    .loc 1 4 2 discriminator 3\n    call g\n    jmp .Lpanic_index\n\
                   g:\n    push rax\n    push rbx\n.Lg__bb0:\n    call rax\n    call .Llocal\n    call _F0.__thread_entry\n";
        let lines: Vec<&str> = asm.lines().collect();
        let fs = scan(&lines, 0..lines.len(), Arch::X86_64, &syms(), &|l| l == "f" || l == "g");
        assert_eq!((fs[0].frame, fs[1].frame), (0, 3));
        assert_eq!(fs[0].sites[0].kind, Kind::Direct("g".to_string()));
        assert_eq!((&fs[0].sites[1].kind, fs[0].sites[1].pos), (&Kind::Panic, Pos { file: 1, line: 4, inl: 3 }));
        assert_eq!(fs[1].sites.len(), 1);
        assert_eq!(fs[1].sites[0].kind, Kind::Indirect);
    }

    #[test]
    fn an_aarch64_call_carries_its_position() {
        let asm = "f:\n    ret\n    blr x9 // @2 7 0\n";
        let lines: Vec<&str> = asm.lines().collect();
        let fs = scan(&lines, 0..lines.len(), Arch::Aarch64, &syms(), &|l| l == "f");
        assert_eq!((fs[0].frame, fs[0].sites[0].pos), (1, Pos { file: 2, line: 7, inl: 0 }));
    }
}
