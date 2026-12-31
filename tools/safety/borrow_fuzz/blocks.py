"""Control flow around the other statements: branches, loops, `defer`, views leaving a block."""


class BlockSteps:
    def body(self, count):
        mark = self.s.mark()
        self.s.depth += 1
        for _ in range(count):
            self.statement()
        self.s.depth -= 1
        self.s.restore(mark)

    def st_block(self):
        if self.s.depth >= 2:
            return
        form = self.rnd.choice(["if", "ifelse", "for", "while", "escape"])
        if form == "escape":
            return self.st_escape()
        if form == "while":
            return self.st_while()
        self.emit("for it in 0..2 {" if form == "for" else f"if {self.cond()} {{")
        self.body(self.rnd.randrange(1, 5))
        if form == "ifelse":
            self.emit("} else {")
            self.body(self.rnd.randrange(1, 4))
        self.emit("}")

    def st_while(self):
        n = self.s.fresh("i")
        self.emit(f"var {n}: u32 = 0")
        self.emit(f"while {n} < 3 {{")
        self.emit(f"    {n} = {n} + 1")
        mark = self.s.mark()
        self.s.depth += 1
        for _ in range(self.rnd.randrange(1, 4)):
            self.statement()
        self.emit(f"if {self.cond()} {{ {self.rnd.choice(['continue', 'break'])} }}")
        for _ in range(self.rnd.randrange(1, 3)):
            self.statement()
        self.s.depth -= 1
        self.s.restore(mark)
        self.emit("}")

    def st_for_each(self):
        """Walk a list of views while something else happens."""
        lst = self.s.view(["strlist"])
        if not lst or self.s.depth >= 2:
            return
        item = self.s.fresh("e")
        self.emit(f"for {item} in {lst} {{")
        self.s.depth += 1
        if self.rnd.random() < 0.3:
            self.st_disturb()
        self.emit(f"sink = sink +% ({item}[0] as u32)")
        self.s.depth -= 1
        self.emit("}")

    def st_escape(self):
        """A view of a block-local owner leaves the block, which may free the owner."""
        n = self.s.fresh("w")
        self.emit(f'var {n}: str = "z"')
        self.emit("{")
        self.s.depth += 1
        mark = self.s.mark()
        owner = self.new_owner("buf")
        end = self.rnd.choice(["keep", "keep", "keep", "free", "defer"])
        if end == "defer":
            self.emit(f"defer rt.buf_free(&{owner})")
        self.emit(f"{n} = rt.buf_str(&{owner})")
        if end == "free":
            self.emit(f"rt.buf_free(&{owner})")
        self.s.restore(mark)
        self.s.depth -= 1
        self.emit("}")
        self.s.add(n, "str", set(), True, end != "keep")
