"""Statements about buffer owners: create, grow, free, move, disturb through a closure."""

INDENT = "    "


class OwnerSteps:
    def new_owner(self, kind):
        if kind == "listbuf":
            item = self.new_owner("buf")
            del self.s.owners[item]
            n = self.s.fresh("q")
            self.emit(f"var {n} = Vec[rt.Buf].new()")
            self.emit(f"{n}.push({item})")
            kind, n = "buf", f"{n}[0]"
        elif kind == "bag":
            n = self.s.fresh("h")
            self.emit(f"var {n} = Bag {{ b: rt.buf_new() }}")
            kind, n = "buf", f"{n}.b"
            self.emit(f"rt.buf_push(&{n}, 65)")
        elif kind == "buf":
            n = self.s.fresh("b")
            self.emit(f"var {n} = rt.buf_new()")
            self.emit(f"rt.buf_push(&{n}, 65)")
        else:
            n = self.s.fresh("v")
            self.emit(f"var {n} = Vec[Cell].new()")
            self.emit(f"{n}.push(Cell {{ x: 1 }})")
        self.s.owners[n] = (kind, self.s.depth)
        return n

    def disturb_lines(self, owner):
        """Lines that leave every view of `owner` dangling."""
        if self.s.owners[owner][0] == "buf":
            return self.rnd.choice([[f"grow_b(&{owner})"], [f"free_b(&{owner})"]])
        # `vec_free` takes a plain pointer, which a reference parameter cannot be: free in place
        freed = [f"vec.vec_free(&{owner})", f"{owner}.push(Cell {{ x: 3 }})"]
        return self.rnd.choice([[f"grow_v(inout {owner})"], freed])

    def disturb(self, owner):
        for line in self.disturb_lines(owner):
            self.emit(line)
        self.s.disturb(owner)

    def st_disturb(self):
        owner = self.s.owner(self.rnd.choice(["buf", "vec"]))
        if owner:
            self.disturb(owner)

    def st_move(self):
        # only at the top level: a move inside a block or loop is a different error
        owner = self.s.owner("buf")
        if not owner or "." in owner or "[" in owner or self.s.depth or self.s.owners[owner][1]:
            return
        self.s.disturb(owner)
        del self.s.owners[owner]
        self.s.growers = {g: o for g, o in self.s.growers.items() if o != owner}
        if self.rnd.random() < 0.5:
            self.emit(f"eat_b({owner})")
            return
        n = self.s.fresh("b")
        self.emit(f"var {n} = {owner}")
        self.s.owners[n] = ("buf", self.s.depth)

    def st_grower(self):
        owner = self.s.owner(self.rnd.choice(["buf", "vec"]))
        if not owner:
            return
        n = self.s.fresh("g")
        self.emit(f"let {n}: fn() = || {{")
        for line in self.disturb_lines(owner):
            self.emit(INDENT + line)
        self.emit("}")
        self.s.growers[n] = owner

    def st_call_grower(self):
        if not self.s.growers:
            return
        grower = self.rnd.choice(list(self.s.growers))
        self.emit(self.rnd.choice([f"{grower}()", f"run({grower})"]))
        self.s.disturb(self.s.growers[grower])
