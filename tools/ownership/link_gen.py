"""Random functions with private objects that own children of other classes.

Used by tree_fuzz.py. A child may be read late, stored elsewhere, replaced,
swapped, returned or shared: each of these must keep the ownership pass from
freeing it together with its parent.
"""

PRELUDE = """
gc class Tip { v: u64, w: u64 }
gc class Cup { tip: Gc[Tip], spare: Gc[Tip], n: u64 }
gc class Crate { cup: Gc[Cup], tip: Gc[Tip], n: u64 }
gc class Shelf { tip: Gc[Tip], cup: Gc[Cup] }

fn tip(v: u64) -> Gc[Tip] {
    return gc Tip { v: v, w: v * 3 } catch gc_null[Tip]()
}

fn tip_v(t: Gc[Tip]) -> u64 {
    if t == gc_null[Tip]() { return 1 }
    return t.v % 1009 + t.w % 31
}

fn cup_v(c: Gc[Cup]) -> u64 {
    if c == gc_null[Cup]() { return 2 }
    return tip_v(c.tip) + tip_v(c.spare) * 5 + c.n % 13
}

fn churn(i: u64) -> u64 {
    var k: u64 = 0
    var s: u64 = 0
    while k < 4 {
        let t: Gc[Tip] = tip(900000 + i * 7 + k)
        let c: Gc[Cup] = gc Cup { tip: t, spare: gc_null[Tip](), n: k } catch gc_null[Cup]()
        s = s + c.n + tip_v(c.tip) % 2
        k = k + 1
    }
    return s
}
"""

NO_TIP = "gc_null[Tip]()"
NO_CUP = "gc_null[Cup]()"


class LinkFunc:
    def __init__(self, rng, name):
        self.r = rng
        self.name = name
        self.tips = []
        self.cups = []
        self.crates = []

    def fresh(self, pool, prefix):
        pool.append(f"{prefix}{len(pool)}")
        return pool[-1]

    def new_tip(self):
        return f"tip(i * {self.r.randrange(1, 9)} + {self.r.randrange(50)})"

    def any_tip(self):
        pick = self.r.random()
        if self.tips and pick < 0.35:
            return self.r.choice(self.tips)
        if self.cups and pick < 0.45:
            return f"{self.r.choice(self.cups)}.{self.r.choice(['tip', 'spare'])}"
        return NO_TIP if pick < 0.6 else self.new_tip()

    def new_cup(self):
        return f"gc Cup {{ tip: {self.any_tip()}, spare: {self.any_tip()}, n: i }} catch {NO_CUP}"

    def any_cup(self):
        if self.cups and self.r.random() < 0.5:
            return self.r.choice(self.cups)
        return "(" + self.new_cup() + ")" if self.r.random() < 0.8 else NO_CUP

    def declare(self):
        kind = self.r.randrange(5)
        if kind == 0:
            value = self.any_tip()
            return [f"var {self.fresh(self.tips, 'x')}: Gc[Tip] = {value}"]
        if kind <= 3:
            value = self.new_cup()
            return [f"var {self.fresh(self.cups, 'c')}: Gc[Cup] = {value}"]
        cup, tip = self.any_cup(), self.any_tip()
        return [f"var {self.fresh(self.crates, 'b')}: Gc[Crate] = gc Crate {{ cup: {cup}, tip: {tip}, n: i }} catch gc_null[Crate]()"]

    def use(self):
        """Statements that read, move or keep objects."""
        r = self.r
        out = []
        if self.cups:
            c = r.choice(self.cups)
            field = r.choice(["tip", "spare"])
            out += [
                [f"s = s + tip_v({c}.{field})"],
                [f"s = s + {c}.n"],
                [f"s = s + cup_v({c})"],
                [f"{c}.{field} = {self.any_tip()}"],
                ["if i >= 0 {", f"    let y: Gc[Tip] = {c}.tip", f"    {c}.tip = {c}.spare", f"    {c}.spare = y", "}"],
                [f"{c} = {self.new_cup()}"],
            ]
            if r.random() < 0.3:
                out.append([f"shelf.tip = {c}.{field}"])
                out.append([f"shelf.cup = {c}"])
        if self.tips:
            x = r.choice(self.tips)
            out += [[f"s = s + tip_v({x})"], [f"{x} = {self.any_tip()}"]]
            if r.random() < 0.2:
                out.append([f"shelf.tip = {x}"])
        if self.crates:
            b = r.choice(self.crates)
            out += [
                [f"s = s + cup_v({b}.cup)"],
                [f"s = s + tip_v({b}.tip) + {b}.n"],
                [f"{b}.tip = {self.any_tip()}"],
                [f"{b}.cup = {self.any_cup()}"],
            ]
        out.append(["s = s + churn(i)"])
        return r.choice(out)

    def nested(self, body):
        inner = ["    " + line for line in body]
        shape = self.r.randrange(4)
        if shape == 0:
            return [f"if i % {self.r.randrange(2, 5)} == 0 {{", *inner, "}"]
        if shape == 1:
            return ["match i % 3 {", "    1 => {", *["    " + line for line in inner], "    }", "    _ => { }", "}"]
        end = ["    if (i + j) % 4 == 3 {", "        break", "    }"] if shape == 2 else []
        return ["j = 0", "while j < 3 {", "    j = j + 1", *end, *inner, "}"]

    def text(self):
        r = self.r
        body = self.declare()
        for _ in range(r.randrange(2, 9)):
            if r.random() < 0.3:
                body += self.declare()
            step = self.use()
            if r.random() < 0.3:
                step = self.nested(step + self.use())
            body += step
        body = ["var s: u64 = 0", "var j: u64 = 0", *body, "return s"]
        attr = "#[no_inline]\n" if r.random() < 0.7 else ""
        lines = "\n".join("    " + line for line in body)
        return f"{attr}fn {self.name}(i: u64, shelf: Gc[Shelf]) -> u64 {{\n{lines}\n}}\n"


def functions(rng, count):
    return [LinkFunc(rng, f"links{k}").text() for k in range(count)]
