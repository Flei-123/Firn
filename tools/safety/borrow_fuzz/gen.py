"""Random programs over moves, views, `&T` / `inout`, buffer growth, closures and helper returns."""

import random

from blocks import BlockSteps
from containers import ContainerSteps
from model import Scope
from owners import INDENT, OwnerSteps
from prelude import PRELUDE
from views import ViewSteps

STALE_RATE = 0.12


class Program(OwnerSteps, ViewSteps, BlockSteps, ContainerSteps):
    def __init__(self, seed):
        self.rnd = random.Random(seed)
        self.s = Scope(self.rnd, STALE_RATE)
        self.lines = []

    def emit(self, text):
        self.lines.append(INDENT * (self.s.depth + 1) + text)

    def cond(self):
        return self.rnd.choice(["sink % 2 == 0", "sink % 3 != 1", "sink < 1000000", "sink % 5 == 4"])

    def statement(self):
        table = [(self.st_take, 18), (self.st_derive, 10), (self.st_contain, 16), (self.st_store, 10),
                 (self.st_use, 24), (self.st_disturb, 9), (self.st_grower, 4), (self.st_call_grower, 4),
                 (self.st_move, 3), (self.st_option, 3), (self.st_block, 10), (self.st_refill, 4),
                 (self.st_regrow, 3), (self.st_for_each, 3), (self.st_choose, 5), (self.st_collect, 9),
                 (self.st_collect_more, 4), (self.st_take_out, 9)]
        steps, weights = zip(*table)
        self.rnd.choices(steps, weights)[0]()

    def text(self):
        self.emit("rt.heap_debug_enable()")
        self.emit("var sink: u32 = 0")
        for kind in ["buf", "vec", self.rnd.choice(["buf", "vec", "bag", "listbuf"])]:
            self.new_owner(kind)
        for _ in range(self.rnd.randrange(8, 22)):
            self.statement()
        for _ in range(3):
            self.st_use()
        self.emit("return (sink % 1) as i32")
        return PRELUDE + "\nfn main() -> i32 {\n" + "\n".join(self.lines) + "\n}\n"
