"""The benchmark cases: one row per (library, operation, input)."""
from dataclasses import dataclass


@dataclass(frozen=True)
class Case:
    lib: str          # harness name: firn/<lib>.fi and ref/<lib>.c[pp]
    op: str
    file: str
    extra: tuple = ()
    check: str = "equal"   # how check values and outputs compare: equal | size | pixels | jpeg | none

    @property
    def name(self):
        parts = [self.lib, self.op, self.file] + ([self.extra[0]] if self.lib == "search" else [])
        return " ".join(parts)


NEEDLES = ("qqzzxxj", "value", "the description", "y")

CASES = (
    [Case("json", "parse", f + ".json") for f in ("mixed", "floats", "ints", "strings", "pretty")]
    + [Case("zlib", "inflate", f) for f in ("text.zz", "json.zz")]
    + [Case("zlib", op, "text.txt", check="size") for op in ("deflate1", "deflate6")]
    + [Case("zlib", op, "text.txt") for op in ("crc32", "adler32")]
    + [Case("search", "count", "text.txt", (n,)) for n in NEEDLES]
    + [Case("png", "decode", f) for f in ("screen.png", "photo.png")]
    + [Case("jpeg", "decode", f, check="pixels") for f in ("photo420.jpg", "photo444.jpg", "progressive.jpg")]
    + [Case("jpeg", "encode", "photo.rgba", ("1280", "720"), check="jpeg")]
)
