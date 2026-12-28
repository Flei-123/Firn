// SPDX-License-Identifier: MPL-2.0
//! Reads the finished assembler text of one function: how it keeps its frame,
//! and every place a panic can stand in or run through.

use crate::fncache::wire::{wire_enum, wire_struct};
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
    /// The line of the text, without its newline.
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) pos: Pos,
    pub(super) kind: Kind,
}

/// What the stack table needs from the text of one function.
#[derive(Default)]
pub(crate) struct Function {
    /// Where the line of the label starts.
    pub(super) start: usize,
    /// 0 = frame pointer chain; `n` = no frame, the return address is at
    /// `[sp + 8 * (n - 1)]` (AArch64: in the link register, `n` = 1).
    pub(super) frame: u32,
    pub(super) sites: Vec<Site>,
}

wire_struct!(Pos { file, line, inl });
wire_enum!(Kind { 0 => Panic, 1 => Trace, 2 => Direct(target), 3 => Indirect });
wire_struct!(Site { from, to, pos, kind });
wire_struct!(Function { start, frame, sites });

impl Function {
    /// The text was changed: `moved` gives the new place of an old offset and
    /// is asked in ascending order.
    pub(crate) fn follow(&mut self, mut moved: impl FnMut(usize) -> usize) {
        self.start = moved(self.start);
        for site in &mut self.sites {
            site.from = moved(site.from);
            site.to = moved(site.to);
        }
    }

    #[cfg(test)]
    pub(crate) fn lines<'a>(&self, text: &'a str) -> Vec<&'a str> {
        self.sites.iter().map(|s| &text[s.from..s.to]).collect()
    }
}

pub(super) struct Symbols {
    pub(super) trace: String,
    /// The child of `clone` starts on an empty frame chain: the walk must end
    /// here, so the call of the entry function is no site.
    pub(super) thread_entry: String,
}

/// Reads the text of the function `label`.
pub(super) fn scan(text: &str, label: &str, arch: Arch, syms: &Symbols) -> Function {
    let mut f = Function::default();
    let mut pos = Pos::default();
    let mut next = 0;
    for line in text.split_inclusive('\n') {
        let from = next;
        next += line.len();
        let t = line.trim_ascii();
        if t.strip_suffix(':') == Some(label) {
            pos = Pos::default();
            f = Function { start: from, frame: frame_of(&text[next..], arch), sites: Vec::new() };
        } else if let Some(rest) = t.strip_prefix(".loc ") {
            pos = parse_loc(rest);
        } else if let Some(kind) = classify(t, arch, syms) {
            let to = from + line.trim_end_matches(['\n', '\r']).len();
            f.sites.push(Site { from, to, pos: marker(t).unwrap_or(pos), kind });
        }
    }
    f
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

fn instructions(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim_ascii).filter(|t| !(t.is_empty() || t.starts_with(".loc ") || t.starts_with('#') || t.starts_with("//")))
}

fn frame_of(body: &str, arch: Arch) -> u32 {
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
    let a64 = arch == Arch::Aarch64;
    let (call, jump) = if a64 { ("bl ", "b ") } else { ("call ", "jmp ") };
    if let Some(target) = t.strip_prefix(jump) {
        let entries = [crate::panic_rt::TRAMPOLINE, crate::panic_rt::TRAMPOLINE_INDEX];
        return entries.contains(&without_comment(target)).then_some(Kind::Panic);
    }
    if a64 && t.starts_with("blr ") {
        return Some(Kind::Indirect);
    }
    let target = without_comment(t.strip_prefix(call)?);
    if target.starts_with(".L") || target == syms.thread_entry {
        return None;
    }
    if target == syms.trace {
        return Some(Kind::Trace);
    }
    if !a64 && (target.contains('[') || is_x86_register(target)) {
        return Some(Kind::Indirect);
    }
    Some(Kind::Direct(target.to_string()))
}

fn without_comment(operand: &str) -> &str {
    let end = [" #", " //"].iter().filter_map(|c| operand.find(c)).min().unwrap_or(operand.len());
    operand[..end].trim_end()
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
        let framed = "f:\n    push rbp\n    mov rbp, rsp\n    .loc 1 4 2 discriminator 3\n    call g\n    jmp .Lpanic_index\n";
        let f = scan(framed, "f", Arch::X86_64, &syms());
        assert_eq!((f.start, f.frame), (0, 0));
        assert_eq!(f.sites[0].kind, Kind::Direct("g".to_string()));
        assert_eq!(&framed[f.sites[0].from..f.sites[0].to], "    call g");
        assert_eq!((&f.sites[1].kind, f.sites[1].pos), (&Kind::Panic, Pos { file: 1, line: 4, inl: 3 }));

        let bare = ".globl g\ng:\n    push rax\n    push rbx\n.Lg__bb0:\n    call rax\n    call .Llocal\n    call _F0.__thread_entry\n";
        let g = scan(bare, "g", Arch::X86_64, &syms());
        assert_eq!((g.start, g.frame), (9, 3));
        assert_eq!(g.sites.len(), 1);
        assert_eq!(g.sites[0].kind, Kind::Indirect);
    }

    #[test]
    fn an_aarch64_call_carries_its_position() {
        let f = scan("f:\n    ret\n    blr x9 // @2 7 0\n", "f", Arch::Aarch64, &syms());
        assert_eq!((f.frame, f.sites[0].pos), (1, Pos { file: 2, line: 7, inl: 0 }));
    }
}
