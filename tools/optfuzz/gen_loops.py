#!/usr/bin/env python3
"""One random program of plain loops over long arrays: what `vectorize/` turns into 128- and 256-bit lanes.

Most values are small, so that the checked additions hold; now and then one large value sits somewhere in
an array and the program has to panic (or wrap) at exactly that element.
usage: gen_loops.py <seed>
"""
import random
import sys

BITS = {"i32": 32, "u32": 32, "i64": 64, "u64": 64, "u8": 8, "f64": 64}
INTEGERS = ["i32", "u32", "i64", "u64", "u8"]
CELLS = 1100

PRINT = """fn bits_of(x: f64) -> u64 {
    var v: f64 = x
    return *((&v) as i64 as *mut u64)
}

fn print_u64(v: u64) {
    var buf: [u8; 24] = [0; 24]
    var n: usize = 24
    var x: u64 = v
    while n > 0 {
        n = n - 1
        buf[n] = (x % 10) as u8 + 48
        x = x / 10
    }
    syscall(1, 1, (&buf[0]) as i64, 24)
}
"""


class Loops:
    def __init__(self, seed):
        self.r = random.Random(seed)

    def operand(self, t, index):
        pick = self.r.random()
        if pick < 0.5:
            return f"(*{self.r.choice('ab')})[{index}]"
        if pick < 0.65:
            return "k"
        if pick < 0.8 and t != "f64":
            return f"({index} as {t})"
        return self.number(t)

    def number(self, t):
        return f"{self.r.randrange(1, 9)}.5" if t == "f64" else str(self.r.randrange(1, 100))

    def value(self, t, index, depth=2):
        if depth == 0 or self.r.random() < 0.15:
            return self.operand(t, index)
        a, b = self.value(t, index, depth - 1), self.value(t, index, depth - 1)
        if t == "f64":
            return f"({a} {self.r.choice('+-*')} {b})"
        # Two literals would be folded at compile time, where an overflow is a build error.
        if not any(c in a + b for c in "[ik"):
            a = f"(*a)[{index}]"
        pick = self.r.random()
        if pick < 0.12 and BITS[t] >= 32:
            return f"({a} << {self.r.randrange(1, 4)})" if t[0] == "u" else f"({a} *% {self.r.choice([3, 5, 9])})"
        if pick < 0.2 and t in ("u32", "u64"):
            return f"({a} >> {self.r.randrange(1, 9)})"
        return f"({a} {self.r.choice(['+', '-', '+%', '+%', '-%', '&', '|', '^', '^'])} {b})"

    def head(self, t):
        """The loop variable with its start and its end: constant, or read once."""
        first, last = self.r.choice([0, 0, 0, 1, 5]), self.r.choice(["n", "n", str(self.r.randrange(200, CELLS))])
        return first, last

    def store_loop(self, name, t):
        first, last = self.head(t)
        target = self.r.choice(["d", "d", "a"])
        return [f"fn {name}(d: *mut [{t}; {CELLS}], a: *mut [{t}; {CELLS}], b: *mut [{t}; {CELLS}], k: {t}, n: usize) {{",
                f"    var i: usize = {first}", f"    while i < {last} {{",
                f"        (*{target})[i] = {self.value(t, 'i')}", "        i = i + 1", "    }", "}"]

    def sum_loop(self, name, t):
        first, last = self.head(t)
        op = self.r.choice(["+", "+", "+%", "^", "|", "&"])
        return [f"fn {name}(a: *mut [{t}; {CELLS}], b: *mut [{t}; {CELLS}], k: {t}, n: usize) -> {t} {{",
                f"    var s: {t} = {self.r.choice(['0', 'k', '7'])}", f"    var i: usize = {first}", f"    while i < {last} {{",
                f"        s = s {op} {self.value(t, 'i', self.r.choice([0, 1, 2]))}", "        i = i + 1", "    }", "    return s", "}"]

    def fill(self, array, t):
        """Small values, and one large one with some probability."""
        cast = f"((i *% {self.r.randrange(3, 99)} +% {self.r.randrange(99)}) & {self.r.choice([15, 63, 127])}) as {t}"
        out = ["    i = 0", f"    while i < {CELLS} {{", f"        {array}_{t}[i] = {cast}", "        i = i + 1", "    }"]
        if t != "f64" and self.r.random() < 0.2:
            top = (1 << (BITS[t] - (t[0] == "i"))) - self.r.randrange(1, 60)
            out.append(f"    {array}_{t}[{self.r.randrange(CELLS)}] = {top}")
        return out


def bits(expression, t):
    """A checked cast would refuse the negative values."""
    if t == "f64":
        return f"bits_of({expression})"
    if t[0] == "u":
        return f"({expression} as u64)"
    return f"((({expression}) & 65535) as u64 +% (({expression}) >> 16 & 65535) as u64 *% 65536)"


def call(p, name, t, summing):
    count = p.r.choice([CELLS, CELLS, p.r.randrange(150, CELLS), p.r.randrange(0, 200)])
    d, a, b = p.r.choice(["dab", "dab", "dab", "aab", "dbb"])
    k = p.number(t)
    if summing:
        return [f"    h = h *% 31 +% {bits(f'{name}(&{a}_{t}, &{b}_{t}, {k}, {count})', t)}", "    print_u64(h)"]
    return [f"    {name}(&{d}_{t}, &{a}_{t}, &{b}_{t}, {k}, {count})"]


def main():
    p = Loops(int(sys.argv[1]))
    types = p.r.sample(INTEGERS + ["f64"], 2)
    functions, calls = [], []
    for n in range(p.r.randrange(2, 5)):
        t = p.r.choice(types)
        summing = t not in ("u8", "f64") and p.r.random() < 0.5
        functions += (p.sum_loop if summing else p.store_loop)(f"loop{n}", t)
        calls += call(p, f"loop{n}", t, summing) * p.r.choice([1, 2])
    lines = [PRINT] + functions
    lines += ["fn main() -> i32 {", "    var h: u64 = 1", "    var i: usize = 0"]
    for t in types:
        for array in "dab":
            zero = "0.0" if t == "f64" else "0"
            lines += [f"    var {array}_{t}: [{t}; {CELLS}] = [{zero}; {CELLS}]"] + p.fill(array, t)
    lines += calls + ["    i = 0", f"    while i < {CELLS} {{"]
    for t in types:
        lines += [f"        h = (h *% 1000003) ^ {bits(f'{array}_{t}[i]', t)}" for array in "dab"]
    lines += ["        i = i + 1", "    }", "    print_u64(h)", "    return 0", "}"]
    print("\n".join(lines))


main()
