"""What the generator knows about its own program: owners, views and which views are stale.

The model is only there to keep most programs acceptable. The verdict that
counts is the compiler's; a deliberately small share of stale uses is emitted.
"""

READS = {
    "str": "{n}[0] as u32",
    "ref": "{n}.x",
    "sbox": "{n}.s[0] as u32",
    "rbox": "{n}.r.x",
    "strlist": "{n}[0][0] as u32",
    "reflist": "{n}[0].x",
    "tuple": "{n}.0[0] as u32",
    "reader": "{n}()",
    "nested": "{n}.inner.s[0] as u32",
    "boxlist": "{n}[0].s[0] as u32",
    "strmap": "{n}.get(1)[0] as u32",
    "strset": "{n}.to_vec()[0][0] as u32",
    "strdeque": "head_d(&{n})[0] as u32",
    "strarc": "{n}.get()[0] as u32",
}


class View:
    def __init__(self, kind, origins, depth, mutable=False):
        self.kind = kind
        self.origins = set(origins)
        self.depth = depth
        self.mutable = mutable
        self.stale = False


class Scope:
    def __init__(self, rnd, stale_rate):
        self.rnd = rnd
        self.stale_rate = stale_rate
        self.owners = {}  # name -> (kind "buf"|"vec", declaration depth)
        self.views = {}
        self.growers = {}  # closure name -> owner it disturbs
        self.depth = 0
        self.serial = 0

    def fresh(self, prefix):
        self.serial += 1
        return f"{prefix}{self.serial}"

    def owner(self, kind):
        names = [n for n, (k, _) in self.owners.items() if k == kind]
        return self.rnd.choice(names) if names else None

    def view(self, kinds, mutable=False):
        found = [n for n, v in self.views.items() if v.kind in kinds and (v.mutable or not mutable)]
        if self.rnd.random() >= self.stale_rate:
            found = [n for n in found if not self.views[n].stale]
        return self.rnd.choice(found) if found else None

    def add(self, name, kind, origins, mutable=False, stale=False):
        v = View(kind, origins, self.depth, mutable)
        v.stale = stale
        self.views[name] = v

    def disturb(self, owner):
        for v in self.views.values():
            if owner in v.origins:
                v.stale = True

    def assign(self, target, source):
        """`target` now (also) looks where `source` looks."""
        t, s = self.views[target], self.views[source]
        straight = t.depth == self.depth and t.kind not in ("strlist", "reflist", "strmap", "strset", "strdeque")
        t.origins = set(s.origins) if straight else t.origins | s.origins
        t.stale = s.stale if straight else t.stale or s.stale

    def mark(self):
        return set(self.owners), set(self.views), set(self.growers)

    def restore(self, mark):
        owners, views, growers = mark
        self.owners = {n: o for n, o in self.owners.items() if n in owners}
        self.views = {n: v for n, v in self.views.items() if n in views}
        self.growers = {n: o for n, o in self.growers.items() if n in growers}
