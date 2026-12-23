// SPDX-License-Identifier: GPL-2.0-only
//! Two neighbouring loads or stores of neighbouring addresses become one `ldp`/`stp`.

/// A line that keeps the accesses before and after it apart.
pub(crate) const VOLATILE: &str = "    // volatile";

struct Access<'a> {
    load: bool,
    reg: &'a str,
    base: &'a str,
    offset: i64,
}

impl Access<'_> {
    /// `ldr`/`str` of a whole register at `[base]` or `[base, #offset]`.
    fn parse(line: &str) -> Option<Access<'_>> {
        let (mnemonic, rest) = line.strip_prefix("    ")?.split_once(' ')?;
        let load = match mnemonic {
            "ldr" => true,
            "str" => false,
            _ => return None,
        };
        let (reg, address) = rest.split_once(", [")?;
        let inner = address.strip_suffix(']')?;
        let (base, offset) = match inner.split_once(", ") {
            Some((base, offset)) => (base, offset.strip_prefix('#')?.parse().ok()?),
            None => (inner, 0),
        };
        octets(reg)?;
        Some(Access { load, reg, base, offset })
    }

    fn pair_with(&self, next: &Access) -> Option<String> {
        let size = octets(self.reg)?;
        let same = self.load == next.load && self.base == next.base && bank(self.reg) == bank(next.reg);
        // `ldp` with one register twice is not defined, and the first load may have changed the base of the second
        let clash = self.load && (self.reg == next.reg || covers(self.reg, self.base));
        if !same || clash || (self.offset - next.offset).abs() != size {
            return None;
        }
        let (low, high) = if self.offset < next.offset { (self, next) } else { (next, self) };
        // seven bits, signed, counted in registers
        if low.offset % size != 0 || !(-64..64).contains(&(low.offset / size)) {
            return None;
        }
        let mnemonic = if self.load { "ldp" } else { "stp" };
        let place = if low.offset == 0 { String::new() } else { format!(", #{}", low.offset) };
        Some(format!("    {} {}, {}, [{}{}]", mnemonic, low.reg, high.reg, self.base, place))
    }
}

/// The register file and the width a name stands for.
fn bank(reg: &str) -> u8 {
    reg.as_bytes().first().copied().unwrap_or(0)
}

fn octets(reg: &str) -> Option<i64> {
    match bank(reg) {
        b'w' | b's' => Some(4),
        b'x' | b'd' => Some(8),
        b'q' => Some(16),
        _ => None,
    }
}

fn covers(reg: &str, base: &str) -> bool {
    matches!(bank(reg), b'w' | b'x') && reg[1..] == base[1..]
}

pub(super) fn join(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        // source positions between the two would keep almost every pair apart in a build with debug information
        let first = Access::parse(line);
        let mut positions = Vec::new();
        while let Some(l) = lines.next_if(|l| first.is_some() && l.starts_with("    .loc ")) {
            positions.push(l);
        }
        let pair = first.zip(lines.peek().and_then(|l| Access::parse(l))).and_then(|(a, b)| a.pair_with(&b));
        match pair {
            Some(joined) => {
                lines.next();
                out.push_str(&joined);
            }
            None => out.push_str(line),
        }
        out.push('\n');
        for l in positions {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(input: &[&str], expected: &[&str]) {
        let text = |lines: &[&str]| lines.iter().map(|l| format!("    {}\n", l)).collect::<String>();
        assert_eq!(join(&text(input)), text(expected));
    }

    #[test]
    fn neighbours_join_in_either_order() {
        check(&["ldr x1, [x9]", "ldr x2, [x9, #8]"], &["ldp x1, x2, [x9]"]);
        check(&["str w1, [sp, #20]", "str wzr, [sp, #16]"], &["stp wzr, w1, [sp, #16]"]);
        check(&["ldr d1, [x9, #-16]", ".loc 1 2 3", "ldr d2, [x9, #-8]"], &["ldp d1, d2, [x9, #-16]", ".loc 1 2 3"]);
        check(&["str q1, [x9, #32]", "str q2, [x9, #48]"], &["stp q1, q2, [x9, #32]"]);
    }

    #[test]
    fn what_a_pair_cannot_express_stays() {
        for pair in [
            ["ldr x9, [x9]", "ldr x2, [x9, #8]"],
            ["ldr x1, [x9]", "ldr x1, [x9, #8]"],
            ["ldr x1, [x9]", "ldr x2, [x9, #16]"],
            ["ldr x1, [x9, #4]", "ldr x2, [x9, #12]"],
            ["ldr x1, [x9, #512]", "ldr x2, [x9, #520]"],
            ["ldr x1, [x9]", "ldr w2, [x9, #8]"],
            ["ldr x1, [x9], #8", "ldr x2, [x9, #8]"],
            ["ldr x1, [x9, x3]", "ldr x2, [x9, #8]"],
        ] {
            check(&pair, &pair);
        }
    }

    #[test]
    fn a_volatile_access_stays_alone() {
        let text = format!("    ldr w1, [x9]\n{}\n    ldr w2, [x9, #4]\n", VOLATILE);
        assert_eq!(join(&text), text);
    }
}
