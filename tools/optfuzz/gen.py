#!/usr/bin/env python3
"""usage: gen.py <seed> ; prints one random Firn program that ends with a checksum of all it computed.

Aimed at what the optimizer rewrites: counted loops over arrays that may be the same array, counters, updates
`a[i] = x op a[i]`, neighbours `a[i - 1]`, records whose address is passed on, products and remainders by
constants, shifts, mixed widths, many parameters.
Checked operations may panic; the levels with checks have to agree on that as well.
Every second program also makes volatile accesses and, on x86-64, runs inline assembler through inline
helpers. The templates write registers they do not declare, as kernel sources do.
"""
import os
import random
import sys

WIDTH = {"u8": 8, "u32": 32, "i32": 32, "u64": 64, "i64": 64}
TYPES = list(WIDTH)
WRAPPING = ["+%", "-%", "*%", "&", "|", "^"]
CELLS = 16


class Program:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.counters = []
        self.fresh = 0
        self.devices = seed % 2 == 0
        self.asm = self.devices and os.environ.get("TARGET", "x86_64-linux").startswith("x86_64")

    def signed(self, t):
        return t[0] == "i"

    def literal(self, t):
        bits = WIDTH[t] - self.signed(t)
        return str(self.r.choice([0, 1, 2, 3, 7, 8, 10, 16, 31, 64, 100, 2**(bits - 1), 2**bits - 1, self.r.getrandbits(bits)]) % 2**bits)

    def index(self):
        pick = self.r.random()
        # A constant index makes the address a product of two constants.
        if pick < 0.1:
            return str(self.r.randrange(CELLS))
        if self.counters and pick < 0.7:
            name, kind = self.r.choice(self.counters)
            text = name if self.r.random() < 0.7 else f"({name} + 1)"
            return text if kind == "usize" else f"({text}) as usize"
        return f"({self.leaf('u64')} & {self.r.choice([3, 7, 15])}) as usize"

    def leaf(self, t):
        if self.r.random() < 0.45:
            return f"(*{self.r.choice('pq')}_{t})[{self.index()}]"
        return f"{self.r.choice('xyz')}_{t}"

    def convert(self, t):
        source = self.r.choice([s for s in TYPES if s != t])
        value = self.leaf(source)
        mask = (1 << min(WIDTH[t] - self.signed(t), WIDTH[source] - self.signed(source))) - 1
        return f"(({value} & {mask}) as {t})"

    def expr(self, t, depth):
        if depth == 0:
            return self.leaf(t)
        a, pick = self.expr(t, depth - 1), self.r.random()
        if pick < 0.50:
            b = self.expr(t, depth - 1) if self.r.random() < 0.6 else self.literal(t)
            return f"({a} {self.r.choice(WRAPPING)} {b})"
        if pick < 0.60:
            return f"({a} {self.r.choice(['/', '%'])} {self.r.choice([2, 3, 5, 7, 8, 10, 13, 16, 100])})"
        if pick < 0.75:
            distance = self.r.choice([str(self.r.randrange(WIDTH[t])), f"({self.leaf(t)} & {WIDTH[t] - 1})"])
            return f"({a} {self.r.choice(['<<', '>>'])} {distance})"
        if pick < 0.76:
            return f"({a} {self.r.choice(['+', '-', '*'])} {self.r.choice([1, 2, 3, 8])})"
        return self.convert(t)

    def condition(self):
        t = self.r.choice(TYPES)
        right = self.leaf(t) if self.r.random() < 0.5 else self.literal(t)
        return f"{self.expr(t, 1)} {self.r.choice(['<', '<=', '>', '>=', '==', '!='])} {right}"

    def assignment(self):
        if self.asm and self.r.random() < 0.15:
            return self.asm_block()
        if self.devices and self.r.random() < 0.15:
            return self.device_access()
        t = self.r.choice(TYPES)
        if self.r.random() < 0.5:
            return [f"{self.r.choice('xyz')}_{t} = {self.expr(t, 2)}"]
        cell = f"(*{self.r.choice('pq')}_{t})[{self.index()}]"
        shapes = [f"{self.expr(t, 2)}", f"{cell} {self.r.choice(WRAPPING)} {self.expr(t, 1)}", f"{self.expr(t, 1)} {self.r.choice(WRAPPING)} {cell}"]
        shapes.append(f"{self.literal(t)} *% {self.literal(t)}")
        return [f"{cell} = {self.r.choice(shapes)}"]

    def device_access(self):
        cell = f"((&(*{self.r.choice('pq')}_u64)[{self.index()}]) as u64) as *mut u64"
        if self.r.random() < 0.5:
            return [f"io_store({cell}, {self.expr('u64', 1)})"]
        return [f"{self.r.choice('xyz')}_u64 = io_load({cell})"]

    def asm_block(self):
        target, a, b = f"{self.r.choice('xyz')}_u64", self.expr("u64", 1), self.leaf("u64")
        cell = f"(&(*{self.r.choice('pq')}_u64)[{self.index()}]) as u64"
        return [self.r.choice([
            f"{target} = asm_mix({a}, {b})",
            f"{target} = asm_wide({a}, {b})",
            f"{target} = asm_sum({a})",
            f"{target} = asm_three({a}, {b})",
            f"{target} = asm_vector({a})",
            f"asm_store({cell}, {a})",
            "asm_burn()",
        ])]

    def loop(self, depth):
        self.fresh += 1
        name, kind = f"i{self.fresh}", self.r.choice(["usize", "i64", "u32"])
        self.counters.append((name, kind))
        body = self.block(depth - 1, self.r.randrange(1, 4))
        self.counters.pop()
        first, last = self.r.choice([0, 0, 0, 1, 3]), self.r.choice([CELLS - 1, CELLS - 1, 7, 2])
        head = self.r.choice([f"while {name} < {last}", f"while {name} <= {last - 1}", f"while {last} > {name}"])
        # Counters that only grow by constants in a counted loop: whether one overflows depends on
        # its start and the trips, which is what the range analysis has to get right.
        body = [s for _ in range(self.r.choice([0, 0, 0, 0, 1])) for s in self.count()] + body
        return [f"var {name}: {kind} = {first}", head + " {"] + ["    " + s for s in body + [f"{name} = {name} + 1"]] + ["}"]

    def count(self):
        name = f"{self.r.choice('xyz')}_{self.r.choice(TYPES)}"
        step = f"{name} = {name} + {self.r.choice([1, 1, 2, 3])}"
        return [step] if self.r.random() < 0.6 else [f"if {self.condition()} {{", "    " + step, "}"]

    def split_loop(self, depth):
        """A loop in steps of four and one for the rest, over one index; the bound is read through
        a pointer every time, and the bodies may write what it is read from."""
        self.fresh += 1
        name = f"i{self.fresh}"
        bound = f"(((*{self.r.choice('pq')}_u64)[{self.r.randrange(CELLS)}] & {CELLS - 1}) as usize)"
        self.counters.append((name, "usize"))
        wide, rest = self.block(depth - 1, 1), self.block(depth - 1, 1)
        self.counters.pop()
        out = [f"var {name}: usize = 0", f"while {name} + 4 <= {bound} {{"]
        out += ["    " + s for s in wide + [f"{name} = {name} + 4"]] + ["}", f"while {name} < {bound} {{"]
        return out + ["    " + s for s in rest + [f"{name} = {name} + 1"]] + ["}"]

    def branch(self, depth):
        out = [f"if {self.condition()} {{"] + ["    " + s for s in self.block(depth - 1, 2)]
        if self.r.random() < 0.5:
            out += ["} else {"] + ["    " + s for s in self.block(depth - 1, 1)]
        return out + ["}"]

    def compare_chain(self, depth):
        """Six and more `x == K` branches on one value, which `switchform` turns into a jump table."""
        self.fresh += 1
        name, t = f"c{self.fresh}", self.r.choice(TYPES)
        spread = [self.literal(t) for _ in range(self.r.randrange(4, 8))] + [str(k) for k in range(self.r.randrange(2, 8))]
        keys = sorted(set(spread), key=lambda _: self.r.random())
        out = [f"var {name}: {t} = {self.expr(t, 1)}", f"if {name} == {keys[0]} {{"]
        for k in keys[1:]:
            out += ["    " + s for s in self.block(0, 1)]
            joined = f"}} else if {name} == {k} {{"
            out += [joined]
        out += ["    " + s for s in self.block(0, 1)]
        if self.r.random() < 0.7:
            out += ["} else {"] + ["    " + s for s in self.block(min(depth, 1) - 1, 1)]
        return out + ["}"]

    def copy_loop(self):
        """A copy loop whose source or destination starts at a running offset (`memcpy_idiom`)."""
        self.fresh += 1
        name, t = f"m{self.fresh}", self.r.choice(["u8", "u32", "u64"])
        start = self.r.randrange(CELLS // 2)
        count = f"(({self.leaf('u64')} & 7) as usize)"
        a, b = self.r.choice("pq"), self.r.choice("pq")
        to, source = (f"{name}k", f"{name}i") if self.r.random() < 0.5 else (f"{name}i", f"{name}k")
        return [f"var {name}k: usize = {start}", f"var {name}i: usize = 0", f"let {name}n: usize = {count}",
                f"while {name}i < {name}n {{", f"    (*{a}_{t})[{to}] = (*{b}_{t})[{source}]",
                f"    {name}k = {name}k + 1", f"    {name}i = {name}i + 1", "}",
                f"z_u64 = z_u64 +% ({name}k as u64)"]

    def neighbour_loop(self):
        """What one step writes the next one reads: `a[i - 1]`, on some paths only, over equal arrays too (`loopcarry`)."""
        self.fresh += 1
        name, t = f"n{self.fresh}", self.r.choice(TYPES)
        reach = 3
        cell = lambda: f"(*{self.r.choice('pq')}_{t})[{name} {self.r.choice('+-')} {self.r.randrange(reach + 1)}]"
        write = lambda: [f"{cell()} = {self.r.choice([cell(), self.leaf(t), self.expr(t, 1)])} {self.r.choice(WRAPPING)} {cell()}"]
        body = [f"{self.r.choice('xyz')}_{t} = {cell()} {self.r.choice(WRAPPING)} {self.leaf(t)}"] if self.r.random() < 0.6 else []
        for _ in range(self.r.randrange(1, 3)):
            step = write()
            body += [f"if {self.condition()} {{", "    " + step[0], "}"] if self.r.random() < 0.4 else step
        if self.r.random() < 0.2:
            body += self.block(0, 1)
        out = [f"var {name}: usize = {self.r.randrange(reach, 7)}", f"while {name} < {self.r.randrange(5, CELLS - reach + 1)} {{"]
        return out + ["    " + s for s in body + [f"{name} = {name} + {self.r.choice([1, 1, 1, 2])}"]] + ["}"]

    def span_loop(self):
        """A loop over a local record whose address went into a call that keeps it or does not (`nocapture`)."""
        self.fresh += 1
        s, i = f"s{self.fresh}", f"i{self.fresh}"
        calls = [f"span_touch(&{s}, x_u64)", f"span_keep(&{s})", f"span_poke({self.leaf('u64')})", f"(*span_same(&{s})).len = 5"]
        steps = [f"(*{s}.at)[{i}] = (*{s}.at)[{i}] +% {s}.last", f"{s}.last = {s}.last +% {self.leaf('u64')}",
                 f"(*{self.r.choice('pq')}_u64)[{i}] = {s}.len", f"z_u64 = z_u64 *% 31 +% {s}.len"] + calls
        out = [f"var {s}: Span = Span {{ at: {self.r.choice('pq')}_u64, len: {self.r.randrange(CELLS + 1)}, last: x_u64 }}"]
        # Half of the time no call keeps the address: only then the fields may stay in registers.
        kept = self.r.random() < 0.5
        steps = steps if kept else steps[:5]
        out += self.r.sample(calls, self.r.randrange(3)) if kept else calls[:1]
        out += [f"var {i}: usize = 0", f"while ({i} as u64) < ({s}.len & 15) {{"]
        out += ["    " + step for step in self.r.sample(steps, self.r.randrange(1, 5))]
        return out + [f"    {i} = {i} + 1", "}", f"y_u64 = y_u64 ^ {s}.len ^ {s}.last", "KEPT = 0"]

    def block(self, depth, count):
        out = []
        for _ in range(count):
            pick = self.r.random()
            if depth > 0 and pick > 0.97:
                out += self.compare_chain(depth)
            elif depth > 0 and pick > 0.94:
                out += self.copy_loop()
            elif depth > 0 and pick > 0.87:
                out += self.neighbour_loop()
            elif depth > 0 and pick > 0.83:
                out += self.span_loop()
            elif depth > 0 and pick < 0.07:
                out += self.split_loop(depth)
            elif depth > 0 and pick < 0.35:
                out += self.loop(depth)
            elif depth > 0 and pick < 0.5:
                out += self.branch(depth)
            else:
                out += self.assignment()
        return out

    def function(self, name):
        self.counters = []
        pointers = ", ".join(f"{p}_{t}: *mut [{t}; {CELLS}]" for t in TYPES for p in "pq")
        values = ", ".join(f"{v}0_{t}: {t}" for t in TYPES for v in "xy")
        lines = [f"#[no_inline]\nfn {name}({pointers}, {values}) -> u64 {{"]
        for t in TYPES:
            lines += [f"    var x_{t}: {t} = x0_{t}", f"    var y_{t}: {t} = y0_{t}", f"    var z_{t}: {t} = {self.literal(t)}"]
        lines += ["    " + s for s in self.block(3, self.r.randrange(4, 9))]
        lines.append("    var h: u64 = 17")
        for t in TYPES:
            for v in "xyz":
                lines.append(f"    h = (h *% 1000003) ^ {as_u64(v + '_' + t, t)}")
        return lines + ["    return h", "}", ""]


def as_u64(value, t):
    """Every bit of a signed value counts, and a checked cast would refuse the negative ones."""
    if t[0] == "u":
        return f"({value} as u64)"
    top = 2**(WIDTH[t] - 1) - 1
    return f"(({value} & {top}) as u64 +% (({value} >> {WIDTH[t] - 1}) & 1) as u64 *% {top + 1})"


PRINT = """fn print_u64(v: u64) {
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


DEVICE_HELPERS = """#[inline]
fn io_load(p: *mut u64) -> u64 {
    return __mmio_read64(p)
}

#[inline]
fn io_store(p: *mut u64, v: u64) {
    __mmio_write64(p, v)
}
"""

ASM_HELPERS = r"""#[inline]
fn asm_mix(a: u64, b: u64) -> u64 {
    return asm("mov r8, rdi\nxor r8, rsi\nmov r9d, 5\nlea rax, [r8+r9]", out("rax"), in("rdi") a, in("rsi") b)
}

#[inline]
fn asm_wide(a: u64, b: u64) -> u64 {
    var lo: u64 = 0
    var hi: u64 = 0
    asm("mul rcx", out("rax") & lo, out("rdx") & hi, in("rax") a, in("rcx") b)
    return lo ^ (hi *% 3)
}

#[inline]
fn asm_sum(n: u64) -> u64 {
    return asm("xor eax, eax\n1:\nadd rax, rcx\ndec rcx\njnz 1b", out("rax"), in("rcx") (n & 7) + 1)
}

#[inline]
fn asm_three(a: u64, b: u64) -> u64 {
    var x: u64 = 0
    var y: u64 = 0
    let z: u64 = asm("mov r10, rsi\nnot r10\nmov r11, rdi\nneg r11\nmov rdx, 9", out("rdx"), in("rsi") a, in("rdi") b, out("r10") & x, out("r11") & y)
    return (x ^ y) +% z
}

#[inline]
fn asm_vector(a: u64) -> u64 {
    return asm("movq xmm4, rdi\nmovq xmm15, xmm4\nmovq rax, xmm15", out("rax"), in("rdi") a)
}

#[inline]
fn asm_store(at: u64, v: u64) {
    asm("mov qword ptr [rdi], rsi", in("rdi") at, in("rsi") v, clobber("memory"))
}

#[inline]
fn asm_burn() {
    asm("mov edx, 1; mov esi, 2; mov edi, 3\nmov r8, 4\nmov r9, 5\nmov r10, 6\nmov r11, 7\nmov ecx, 8\nmov eax, 9")
}
"""


SPAN = f"""struct Span {{ at: *mut [u64; {CELLS}], len: u64, last: u64 }}
static mut KEPT: usize = 0

#[no_inline]
fn span_touch(s: *mut Span, by: u64) {{
    (*s).len = ((*s).len +% by) & 15
}}

#[no_inline]
fn span_keep(s: *mut Span) {{
    // Turned around, or the escape check refuses the program.
    KEPT = (s as usize) ^ 1
}}

#[no_inline]
fn span_same(s: *mut Span) -> *mut Span {{
    return s
}}

#[no_inline]
fn span_poke(v: u64) {{
    if KEPT != 0 {{ (*((KEPT ^ 1) as *mut Span)).len = v & 15 }}
}}
"""


def main():
    p = Program(int(sys.argv[1]))
    lines = [PRINT, SPAN] + [DEVICE_HELPERS] * p.devices + [ASM_HELPERS] * p.asm
    names = [f"f{k}" for k in range(p.r.randrange(1, 4))]
    for n in names:
        lines += p.function(n)
    lines.append("fn main() -> i32 {")
    for t in TYPES:
        for a in "pq":
            cells = ", ".join(p.literal(t) for _ in range(CELLS))
            lines.append(f"    var {a}_{t}: [{t}; {CELLS}] = [{cells}]")
    lines.append("    var h: u64 = 1")
    for n in names * 2:
        same = p.r.random() < 0.3
        pointers = ", ".join(f"&{'p' if same else a}_{t}" for t in TYPES for a in "pq")
        values = ", ".join(p.literal(t) for t in TYPES for _ in "xy")
        lines += [f"    h = h *% 31 +% {n}({pointers}, {values})", "    print_u64(h)"]
    lines += [f"    var i: usize = 0", f"    while i < {CELLS} {{"]
    for t in TYPES:
        for a in "pq":
            lines.append(f"        h = (h *% 1000003) ^ {as_u64(f'{a}_{t}[i]', t)}")
    lines += ["        i = i + 1", "    }", "    print_u64(h)", "    return 0", "}"]
    print("\n".join(lines))


main()
