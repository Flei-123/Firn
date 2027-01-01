"""Statements about views kept in generic containers with raw storage: map, set, deque, `Arc`."""

# shape -> (declaration, statement that puts a first view `{a}` in)
CONTAINERS = {
    "strmap": ("var {n} = Map[u32, str].new()", "{n}.set(1, {a})"),
    "strset": ("var {n} = Set[str].new()", "{n}.add({a})"),
    "strdeque": ("var {n} = deque_new[str]()", "deque_push_back[str](&{n}, {a})"),
    "strarc": (None, "let {n} = Arc[str].new({a})"),
}
ADD_MORE = {
    "strmap": ["{n}.set(2, {a})", "{n}.set(1, {a})", "{n}[3] = {a}"],
    "strset": ["{n}.add({a})"],
    "strdeque": ["deque_push_back[str](&{n}, {a})", "deque_push_front[str](&{n}, {a})"],
}
TAKE_OUT = {
    "strmap": ["{n}.get(1)", "{n}.get_or(1, \"z\")", "{n}.values()[0]", "{n}[1]"],
    "strset": ["{n}.to_vec()[0]"],
    "strdeque": ["head_d(&{n})"],
}


class ContainerSteps:
    def st_collect(self):
        a = self.s.view(["str"])
        if not a:
            return
        shape = self.rnd.choice(sorted(CONTAINERS))
        n = self.s.fresh("m")
        for line in CONTAINERS[shape]:
            if line:
                self.emit(line.format(n=n, a=a))
        self.s.add(n, shape, *self.origins_of(a)[:1], mutable=shape != "strarc", stale=self.origins_of(a)[1])

    def st_collect_more(self):
        a = self.s.view(["str"])
        target = self.s.view(list(ADD_MORE), mutable=True)
        if not a or not target:
            return
        self.emit(self.rnd.choice(ADD_MORE[self.s.views[target].kind]).format(n=target, a=a))
        self.s.assign(target, a)

    def st_take_out(self):
        source = self.s.view(list(CONTAINERS))
        if not source:
            return
        shape = self.s.views[source].kind
        origins, stale = self.origins_of(source)
        if shape == "strarc":
            n = self.s.fresh("m")
            self.emit(f"let {n} = {source}.clone()")
            self.s.add(n, shape, origins, stale=stale)
        elif shape == "strset" and self.rnd.random() < 0.6:
            n = self.s.fresh("w")
            self.emit(f"var {n}: str = \"z\"")
            self.emit(f"for k in {source} {{ {n} = k }}")
            self.s.add(n, "str", origins, True, stale)
        else:
            self.declare("str", self.rnd.choice(TAKE_OUT[shape]).format(n=source), origins, stale)
