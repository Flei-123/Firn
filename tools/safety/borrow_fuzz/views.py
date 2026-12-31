"""Statements about views and references: take, derive, put into containers, store, read."""

from model import READS

BOXES = {"str": ("sbox", "strlist"), "ref": ("rbox", "reflist")}


class ViewSteps:
    def declare(self, kind, expr, origins, stale, mutable_rate=0.4):
        n = self.s.fresh("w")
        mutable = self.rnd.random() < mutable_rate
        annotation = {"str": ": str", "ref": ": &Cell", "reader": ": fn() -> u32"}.get(kind, "")
        self.emit(f"{'var' if mutable else 'let'} {n}{annotation} = {expr}")
        self.s.add(n, kind, origins, mutable, stale)

    def new_list(self, shape, element, item, origins, stale):
        n = self.s.fresh("l")
        self.emit(f"var {n} = Vec[{element}].new()")
        self.emit(f"{n}.push({item})")
        self.s.add(n, shape, origins, True, stale)

    def origins_of(self, *names):
        origins = set().union(*(self.s.views[n].origins for n in names))
        return origins, any(self.s.views[n].stale for n in names)

    def st_take(self):
        kind = self.rnd.choice(["str", "ref"])
        owner = self.s.owner("buf" if kind == "str" else "vec")
        if not owner:
            return
        forms = [f"rt.buf_str(&{owner})", f"head_s(&{owner})"] if kind == "str" else [f"&{owner}[0]", f"head_r(&{owner})"]
        self.declare(kind, self.rnd.choice(forms), {owner}, False)

    def st_regrow(self):
        """A helper that grows its buffer and hands out a view of the new one."""
        owner = self.s.owner("buf")
        if owner:
            self.s.disturb(owner)
            self.declare("str", f"regrow(&{owner})", {owner}, False)

    def st_derive(self):
        kind = self.rnd.choice(["str", "ref"])
        box, lst = BOXES[kind]
        source = self.s.view([kind, box, lst] + (["tuple", "nested", "boxlist"] if kind == "str" else []))
        if not source:
            return
        shape = self.s.views[source].kind
        field = "s" if kind == "str" else "r"
        expr = {box: f"{source}.{field}", lst: f"{source}[0]", "tuple": f"{source}.0",
                "nested": f"{source}.inner.s", "boxlist": f"{source}[0].s"}.get(shape, source)
        sources = [source]
        other = self.s.view([kind])
        if other and shape == kind and self.rnd.random() < 0.4:
            expr = f"pick_{'s' if kind == 'str' else 'r'}({source}, {other}, {self.cond()})"
            sources.append(other)
        self.declare(kind, expr, *self.origins_of(*sources))

    def st_choose(self):
        """A view that comes out of an `if` or `match` expression."""
        kind = self.rnd.choice(["str", "ref"])
        a, b = self.s.view([kind]), self.s.view([kind])
        if not a or not b:
            return
        if kind == "str" and self.rnd.random() < 0.5:
            expr = f"match {self.cond()} {{ true => {a}, false => {b} }}"
        else:
            expr = f"if {self.cond()} {{ {a} }} else {{ {b} }}"
        self.declare(kind, expr, *self.origins_of(a, b))

    def st_contain(self):
        kind = self.rnd.choice(["str", "ref"])
        a = self.s.view([kind])
        if not a:
            return
        origins, stale = self.origins_of(a)
        if kind == "str":
            options = [("sbox", f"SBox {{ s: {a} }}"), ("sbox", f"wrap_s({a})"), ("tuple", f"({a}, 1)"),
                       ("reader", f"|| {a}[0] as u32"), ("reader", f"reader_s({a})"), ("strlist", None),
                       ("nested", f"NBox {{ inner: SBox {{ s: {a} }} }}"), ("cbox", f"CBox {{ f: || {a}[0] as u32 }}"),
                       ("boxlist", None)]
        else:
            # a `&T` parameter is second class: no helper may store it
            options = [("rbox", f"RBox {{ r: {a} }}"), ("reader", f"|| {a}.x"), ("reflist", None),
                       ("cbox", f"CBox {{ f: || {a}.x }}")]
        shape, expr = self.rnd.choice(options)
        if shape == "boxlist":
            self.new_list(shape, "SBox", f"SBox {{ s: {a} }}", origins, stale)
        elif expr is None:
            self.new_list(shape, "str" if kind == "str" else "&Cell", a, origins, stale)
        else:
            self.declare(shape, expr, origins, stale, 0.6 if shape in ("sbox", "rbox", "nested") else 0.0)

    def st_store(self):
        kind = self.rnd.choice(["str", "ref"])
        a = self.s.view([kind])
        box, lst = BOXES[kind]
        target = self.s.view([kind, box, lst] + (["nested", "boxlist"] if kind == "str" else []), mutable=True)
        if not a or not target or a == target:
            return
        shape = self.s.views[target].kind
        if shape == "sbox":
            self.emit(self.rnd.choice([f"{target}.s = {a}", f"store_s(inout {target}, {a})"]))
        elif shape == "rbox":
            self.emit(f"{target}.r = {a}")
        elif shape == "nested":
            self.emit(f"{target}.inner.s = {a}")
        elif shape == "boxlist":
            self.emit(f"{target}.push(SBox {{ s: {a} }})")
        elif shape == "strlist":
            self.emit(self.rnd.choice([f"{target}.push({a})", f"keep_s(inout {target}, {a})"]))
        elif shape == "reflist":
            self.emit(f"{target}.push({a})")
        else:
            self.emit(f"{target} = {a}")
        self.s.assign(target, a)

    def st_refill(self):
        """A helper stores a view of its buffer parameter into its `inout` parameter."""
        owner = self.s.owner("buf")
        target = self.s.view(["sbox"], mutable=True)
        if not owner or not target:
            return
        self.emit(f"refill(inout {target}, &{owner})")
        v = self.s.views[target]
        straight = v.depth == self.s.depth
        v.origins = {owner} if straight else v.origins | {owner}
        v.stale = v.stale and not straight

    def read(self, name):
        kind = self.s.views[name].kind
        if kind != "cbox":
            self.emit(f"sink = sink +% ({READS[kind].format(n=name)})")
            return
        call = self.s.fresh("c")
        self.emit(f"let {call} = {name}.f")
        self.emit(f"sink = sink +% ({call}())")

    def st_use(self):
        name = self.s.view(list(READS) + ["cbox"])
        if name:
            self.read(name)

    def st_option(self):
        a = self.s.view(["str"])
        if not a:
            return
        n = self.s.fresh("o")
        self.emit(f"let {n} = SOpt::Just({a})")
        if self.rnd.random() < 0.5:
            self.st_disturb()
        self.emit(f"match {n} {{")
        self.emit("    SOpt::Just(t) => { sink = sink +% (t[0] as u32) }")
        self.emit("    SOpt::Nothing => { sink = sink +% 1 }")
        self.emit("}")
