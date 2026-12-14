// SPDX-License-Identifier: MPL-2.0
//! Text-level peepholes over the emitted assembly.

use super::*;

// ------------------------------------------------- Register descriptor ---
//
// Post pass over the finished assembler of ONE function. The allocation
// writes values without a register into their stack slot (`store_dst`) and
// loads them again at the next use (`load_full`) — but if the value is still
// standing unchanged in the register it was stored from, the reload is for
// nothing: either entirely (same register) or as a memory access (other
// target register: `mov rB, rA` instead of `mov rB, [rbp-X]`).
//
// Tracked are **value slots** exclusively: their offsets lie at `8..=nv*8`
// (layout() hands them out first). `alloca` places and save slots lie
// behind those and are never tracked — writing through pointers
// (`Op::Store`/`CopyMem`/`SecureZero`) can hit them, value slots on the
// other hand never (their address does not exist in the program).
//
// Invalidation (conservative, safety before gain):
//  * block boundaries (label) and backward/jump lines reset the state —
//    the following block can arrive from elsewhere with a foreign state.
//  * `call` clears all caller-saved registers out of the descriptor,
//    `syscall` rax/rcx/r11, `rep movsb/stosb` rdi/rsi/rcx, `div/idiv`
//    rax/rdx, `cqo/cdq` rdx, `setcc` al (= rax).
//  * ROUND 90: the ONE OPERAND `mul`/`imul` clear rax and rdx. They write
//    `rdx:rax` while naming neither register, so the old allowlist below
//    saw `mul rcx` and invalidated NOTHING -- the same blind spot in the
//    same file that made the allocator hand `rdx` to a live value
//    (`inst_clobbers` above). `cpuid` (rax/rbx/rcx/rdx), the `lock`
//    prefixed read-modify-writes and `crc32` had the same hole.
//  * Every other instruction that writes a tracked register as its target
//    operand (mov/lea/add/.../cmov) invalidates exactly that register.
//  * ROUND 90, AND THIS IS THE PART THAT MATTERS: anything NOT recognised
//    here throws the whole descriptor away instead of being ignored. The
//    old code fell through silently, so every instruction somebody adds to
//    the backend without touching this table was a latent wrong-code bug.
//    Now the worst a new instruction can cost is a missed reload.
/// ROUND WINA -- `mov e??, e??` (same register) and `movzx e??, <low byte>`
/// directly behind an instruction that already left the upper bits zero.
///
/// A 32-bit write zero-extends into the full register, so a conversion
/// `u32 -> u64` that the allocator turned into an in-place `mov esi, esi`
/// is a no-op after `and esi, 255`. It is not a free one: that `mov` cannot be
/// eliminated by the renamer and sits on the loop-carried chain of table
/// driven loops (CRC-32). Only the immediately preceding instruction counts
/// (`.loc` lines are skipped, a label or any other line stops the search).
pub(super) fn drop_redundant_zext(asm: &str) -> String {
    fn is_reg32(r: &str) -> bool {
        matches!(r, "eax" | "ebx" | "ecx" | "edx" | "esi" | "edi" | "ebp")
            || (r.len() >= 3
                && r.starts_with('r')
                && r.ends_with('d')
                && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit()))
    }
    fn low8(r: &str) -> Option<String> {
        let s = match r {
            "eax" => "al",
            "ebx" => "bl",
            "ecx" => "cl",
            "edx" => "dl",
            "esi" => "sil",
            "edi" => "dil",
            "ebp" => "bpl",
            _ => return Some(format!("{}b", &r[..r.len() - 1])),
        };
        Some(s.to_string())
    }
    // Does this line write the 32-bit register `reg` (and so clear bits 32..64)?
    fn writes32(line: &str, reg: &str) -> bool {
        let t = line.trim();
        let (m, rest) = match t.split_once(' ') {
            Some(x) => x,
            None => return false,
        };
        if !matches!(
            m,
            "add" | "sub" | "and" | "or" | "xor" | "imul" | "shl" | "shr" | "sar" | "neg" | "not" | "lea"
                | "mov" | "movzx" | "popcnt" | "lzcnt" | "tzcnt" | "bsf" | "bsr" | "ror" | "rol" | "adc" | "sbb"
        ) {
            return false;
        }
        let first = rest.split(',').next().unwrap_or("").trim();
        first == reg
    }
    let mut out: Vec<&str> = Vec::new();
    let mut last_real: Option<usize> = None;
    for line in asm.lines() {
        let t = line.trim();
        let mut drop = false;
        if let (Some(k), true) = (last_real, line.starts_with("    ")) {
            let prev = out[k];
            if let Some(rest) = t.strip_prefix("mov ") {
                if let Some((d, s)) = rest.split_once(", ") {
                    if d == s && is_reg32(d) && writes32(prev, d) {
                        drop = true;
                    }
                }
            } else if let Some(rest) = t.strip_prefix("movzx ") {
                if let Some((d, s)) = rest.split_once(", ") {
                    if is_reg32(d) && low8(d).as_deref() == Some(s) {
                        let pt = prev.trim();
                        if let Some(pr) = pt.strip_prefix("movzx ") {
                            if let Some((pd, ps)) = pr.split_once(", ") {
                                let byte_reg = matches!(ps, "al" | "bl" | "cl" | "dl" | "sil" | "dil" | "bpl")
                                    || (ps.len() >= 3
                                        && ps.starts_with('r')
                                        && ps.ends_with('b')
                                        && ps[1..ps.len() - 1].chars().all(|c| c.is_ascii_digit()));
                                if pd == d && (ps.starts_with("byte ptr") || ps == s || byte_reg) {
                                    drop = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        if drop {
            continue;
        }
        out.push(line);
        if !t.is_empty() && !t.starts_with(".loc ") {
            last_real = Some(out.len() - 1);
        }
    }
    let mut r = out.join("\n");
    if asm.ends_with('\n') {
        r.push('\n');
    }
    r
}

pub(super) fn descriptor_peephole(asm: &str, nv: usize) -> String {
    /// 64-bit trunk register of a register name at any width.
    fn stem(r: &str) -> &str {
        match r {
            "al" | "ax" | "eax" | "rax" => "rax",
            "bl" | "bx" | "ebx" | "rbx" => "rbx",
            "cl" | "cx" | "ecx" | "rcx" => "rcx",
            "dl" | "dx" | "edx" | "rdx" => "rdx",
            "sil" | "si" | "esi" | "rsi" => "rsi",
            "dil" | "di" | "edi" | "rdi" => "rdi",
            "bpl" | "bp" | "ebp" | "rbp" => "rbp",
            _ => {
                let b = r.as_bytes();
                if b.len() >= 3 && b[0] == b'r' && matches!(b[b.len() - 1], b'd' | b'w' | b'b')
                    && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit())
                {
                    &r[..r.len() - 1]
                } else {
                    r
                }
            }
        }
    }
    /// Bit width of a register name.
    fn width_of(r: &str) -> u32 {
        match r {
            "al" | "bl" | "cl" | "dl" | "sil" | "dil" | "bpl" => 8,
            "ax" | "bx" | "cx" | "dx" | "si" | "di" | "bp" => 16,
            "eax" | "ebx" | "ecx" | "edx" | "esi" | "edi" | "ebp" => 32,
            _ => {
                let b = r.as_bytes();
                if b.len() >= 3 && b[0] == b'r' && r[1..r.len() - 1].chars().all(|c| c.is_ascii_digit())
                {
                    match b[b.len() - 1] {
                        b'b' => 8,
                        b'w' => 16,
                        b'd' => 32,
                        _ => 64,
                    }
                } else {
                    64
                }
            }
        }
    }
    let max_slot = nv as u64 * 8;
    let mut out = String::with_capacity(asm.len());
    // slot_off -> (register with the same content, width of the storage)
    let mut sync: HashMap<u64, (String, u32)> = HashMap::default();
    // register -> slot_off (the reverse)
    let mut holds: HashMap<String, u64> = HashMap::default();
    // ZERO EXTENSION (round 51). `nullab[r] = k` means: all bits from k on
    // are guaranteed zero in `r`. Without an entry nothing is known.
    //
    // The ground for this is a property of x86-64 that holds throughout the
    // post pass: EVERY write to a 32-bit register zeroes the upper 32 bits
    // of the 64-bit register. A `movzx r32, byte ptr [..]` even says that
    // everything from bit 8 on is zero.
    //
    // Only with that may a narrow reload be struck: `mov [X], r8d` followed
    // by `mov r8d, [X]` loads back exactly the bits that are already in r8
    // — but only if r8 is zero up top anyway. Exactly that condition was
    // missing in round 43, which is why the case was deferred there
    // (docs/ROUND43.md §6).
    let mut nullab: HashMap<String, u32> = HashMap::default();
    let kill_reg = |r: &str,
                    sync: &mut HashMap<u64, (String, u32)>,
                    holds: &mut HashMap<String, u64>| {
        if let Some(off) = holds.remove(r) {
            if sync.get(&off).map(|s| s.0.as_str()) == Some(r) {
                sync.remove(&off);
            }
        }
    };
    for line in asm.lines() {
        let t = line.trim_start();
        if !line.starts_with("    ") || t.is_empty() {
            // Labels, directives, comments at the start of a line. A label is
            // a block boundary: the state of the predecessor does not hold.
            if t.ends_with(':') && !t.starts_with('.') {
                sync.clear();
                holds.clear();
                nullab.clear();
            } else if t.starts_with(".L") && t.ends_with(':') {
                sync.clear();
                holds.clear();
                nullab.clear();
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let mut parts = t.splitn(2, ' ');
        let mn = parts.next().unwrap_or("");
        let ops = parts.next().unwrap_or("").trim();
        // Target forms that we track/replace.
        // Storing into a VALUE slot, at EVERY width (round 51: formerly
        // `qword` only). `off <= max_slot` narrows it down to the value
        // slots — `alloca` places lie behind those and can be written
        // through pointers.
        let st_width = if t.starts_with("mov qword ptr [rbp-") {
            Some(64)
        } else if t.starts_with("mov dword ptr [rbp-") {
            Some(32)
        } else if t.starts_with("mov word ptr [rbp-") {
            Some(16)
        } else if t.starts_with("mov byte ptr [rbp-") {
            Some(8)
        } else {
            None
        };
        if let Some(bw) = st_width {
            let rest = &t[t.find("[rbp-").unwrap() + 5..];
            if let Some(kl) = rest.find(']') {
                let off: u64 = rest[..kl].parse().unwrap_or(0);
                let q = rest[kl + 1..].trim_start_matches(',').trim();
                if off >= 8 && off <= max_slot && width_of(q) == bw && is_reg64(stem(q)) {
                    let q = stem(q).to_string();
                    kill_reg(&q, &mut sync, &mut holds);
                    sync.insert(off, (q.clone(), bw));
                    holds.insert(q, off);
                    out.push_str(line);
                    out.push('\n');
                    continue;
                }
                // Immediate constant or the like: the slot has a new content
                // that is in no register.
                if off >= 8 && off <= max_slot {
                    if let Some((r, _)) = sync.remove(&off) {
                        holds.remove(&r);
                    }
                }
            }
        }
        // Reload from a value slot. Four forms, each with its own
        // condition:
        //   mov  rY,  qword ptr [X]   needs storage width 64
        //   mov  rYd, dword ptr [X]   needs >= 32 and nullab[rY] <= 32
        //   movzx rYd, byte ptr [X]   needs >=  8 and nullab[rY] <=  8
        //   movzx rYd, word ptr [X]   needs >= 16 and nullab[rY] <= 16
        // `movsx`/`movsxd` stay outside: sign extension cannot be shown
        // from `nullab`.
        let rlform = if mn == "mov" {
            if let Some(k) = ops.find(", qword ptr [rbp-") {
                Some((k, 17usize, 64u32, 64u32))
            } else {
                ops.find(", dword ptr [rbp-").map(|k| (k, 17usize, 32u32, 32u32))
            }
        } else if mn == "movzx" {
            if let Some(k) = ops.find(", byte ptr [rbp-") {
                Some((k, 16usize, 8u32, 8u32))
            } else {
                ops.find(", word ptr [rbp-").map(|k| (k, 16usize, 16u32, 16u32))
            }
        } else {
            None
        };
        if let Some((kl, before, min, ndbits)) = rlform {
            let target = &ops[..kl];
            let zb = width_of(target);
            // The target width must fit the load form: qword -> 64, else 32.
            let fits_target = if min == 64 { zb == 64 } else { zb == 32 };
            if fits_target && is_reg64(stem(target)) {
                if let Some(end) = ops[kl + before..].find(']') {
                    let off: u64 = ops[kl + before..kl + before + end].parse().unwrap_or(0);
                    if off >= 8 && off <= max_slot {
                        let z = stem(target).to_string();
                        let hit = match sync.get(&off) {
                            Some((r2, bw)) if *bw >= min => Some(r2.clone()),
                            _ => None,
                        };
                        if let Some(r2) = hit {
                            let same = r2 == z;
                            let already_null = nullab.get(&z).copied().unwrap_or(64) <= ndbits;
                            if same && (min == 64 || already_null) {
                                // The value is already in the register exactly like that.
                                kill_reg(&z, &mut sync, &mut holds);
                                sync.insert(off, (z.clone(), min));
                                holds.insert(z.clone(), off);
                                if min < 64 {
                                    nullab.insert(z, ndbits);
                                }
                                continue;
                            }
                            if !same && min == 64 {
                                out.push_str(&format!("    mov {}, {}\n", z, r2));
                                kill_reg(&z, &mut sync, &mut holds);
                                sync.insert(off, (z.clone(), 64));
                                holds.insert(z.clone(), off);
                                nullab.remove(&z);
                                continue;
                            }
                        }
                        kill_reg(&z, &mut sync, &mut holds);
                        sync.insert(off, (z.clone(), min));
                        holds.insert(z.clone(), off);
                        if min < 64 {
                            nullab.insert(z, ndbits);
                        } else {
                            nullab.remove(&z);
                        }
                        out.push_str(line);
                        out.push('\n');
                        continue;
                    }
                }
            }
        }
        // Jumps/return: the state of the following block is unknown.
        if mn.starts_with('j') || mn == "ret" {
            sync.clear();
            holds.clear();
            nullab.clear();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "call" {
            for r in ["rax", "rcx", "rdx", "rsi", "rdi", "r8", "r9", "r10", "r11"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "syscall" {
            for r in ["rax", "rcx", "r11"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "rep" {
            for r in ["rdi", "rsi", "rcx"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "div" || mn == "idiv" {
            kill_reg("rax", &mut sync, &mut holds);
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rax");
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "cqo" || mn == "cdq" {
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn.starts_with("set") {
            // The target is NOT always `al`: the float comparisons write a
            // second flag into `cl` (`setnp cl` / `setp cl`). Invalidate the
            // register that is really named, or a reload of the spill slot
            // that `cl` aliases is struck although `rcx` was overwritten
            // (wrong store address after `x != y` on floats).
            kill_reg("rax", &mut sync, &mut holds);
            nullab.remove("rax"); // `setcc al` leaves the upper bits standing
            let tgt = stem(ops.trim());
            if is_reg64(tgt) {
                kill_reg(tgt, &mut sync, &mut holds);
                nullab.remove(tgt);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // ROUND 90 -- the ONE OPERAND forms of `mul`/`imul`: the product is
        // `rdx:rax` (`dx:ax`, `high:low`) and neither register is written
        // down. `mul cl` alone stays inside `ax`, but clearing rdx as well
        // costs nothing and needs no width case.
        if mn == "mul" || (mn == "imul" && !ops.contains(',')) {
            kill_reg("rax", &mut sync, &mut holds);
            kill_reg("rdx", &mut sync, &mut holds);
            nullab.remove("rax");
            nullab.remove("rdx");
            out.push_str(line);
            out.push('\n');
            continue;
        }
        if mn == "cpuid" {
            for r in ["rax", "rbx", "rcx", "rdx"] {
                kill_reg(r, &mut sync, &mut holds);
                nullab.remove(r);
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // `lock xadd [rcx], rax` / `lock cmpxchg [rcx], rdx`: a register AND
        // a memory cell at an address the descriptor cannot follow.
        if mn == "lock" {
            sync.clear();
            holds.clear();
            nullab.clear();
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // Instructions that write their first operand register.
        if matches!(
            mn,
            "mov" | "movzx" | "movsx" | "movsxd" | "lea" | "add" | "sub" | "and" | "or" | "xor"
                | "imul" | "shl" | "sar" | "shr" | "neg" | "not" | "pop" | "crc32" | "adc"
                | "sbb" | "bswap" | "rol" | "ror" | "bsr" | "bsf" | "popcnt" | "tzcnt" | "lzcnt"
        ) || mn.starts_with("cmov")
        {
            let target = ops.split(',').next().unwrap_or("").trim();
            // CAUTION: the target name can be narrow (`xor eax, eax` zeroes
            // all of rax) — the check has to go for the TRUNK REGISTER,
            // otherwise a stale descriptor entry survives (round 40: made
            // tests/305_dtoa_hardcases compute wrong).
            let z = stem(target);
            if !target.contains('[') && is_reg64(z) {
                let zs = z.to_string();
                kill_reg(&zs, &mut sync, &mut holds);
                // Carry the zero extension forward (round 51). A write to a
                // 32-bit register zeroes the upper 32 bits; `movzx` from an
                // 8/16-bit source says even more. Everything else makes the
                // content up top unknown.
                let bw = width_of(target);
                if mn == "movzx" {
                    let q = ops.rsplit(',').next().unwrap_or("").trim();
                    let of = if q.starts_with("byte ptr") {
                        8
                    } else if q.starts_with("word ptr") {
                        16
                    } else {
                        width_of(q)
                    };
                    if bw >= 32 && (of == 8 || of == 16) {
                        nullab.insert(zs, of);
                    } else {
                        nullab.remove(&zs);
                    }
                } else if bw == 32 {
                    nullab.insert(zs, 32);
                } else {
                    nullab.remove(&zs);
                }
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        // ROUND 90 -- THE CATCH-ALL. Reaching here means the mnemonic is not
        // in any table above. Read-only instructions are listed by name;
        // everything else is unknown, and an unknown instruction may write
        // anything, so the descriptor is emptied rather than kept.
        if !matches!(mn, "cmp" | "test" | "push" | "cld" | "std" | "nop" | "ud2" | "int3" | "hlt")
            && !mn.starts_with('#')
            && !mn.starts_with('.')
        {
            sync.clear();
            holds.clear();
            nullab.clear();
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}
