"""What a Firn program reads and declares, found from its text."""

import os
import re
from collections import namedtuple
from functools import lru_cache

# One pass over the text for all of them: the library has a million lines.
DECLARATION = re.compile(
    r"^(?:export |#\[.*\] )?"
    r"(import|error|type|gc class|interface|enum|struct|fn|impl)(?:\[.*?\])? "
    r"([\w.@]+)(\[)?(?: for (\w+))?",
    re.M,
)
GLOBAL_KINDS = {"error", "type", "gc class", "interface", "enum"}
INDEXED = re.compile(r"\b([a-z_]\w*)\[")

Source = namedtuple("Source", "lines imports shared classes scoped impls generic indexed")


def read(path):
    with open(path, encoding="utf-8", errors="surrogateescape") as handle:
        return handle.read()


@lru_cache(maxsize=None)
def resolve(name, folder):
    relative = name.replace(".", "/") + ".fi"
    for base in (folder, "lib"):
        candidate = os.path.normpath(os.path.join(base, relative))
        if os.path.isfile(candidate):
            return candidate
    return None   # a module the compiler makes itself


@lru_cache(maxsize=None)
def scan(path):
    """The facts about one file."""
    text = read(path)
    found = Source(text.count("\n"), [], set(), set(), set(), set(), set(), set(INDEXED.findall(text)))
    for kind, name, bracket, target in DECLARATION.findall(text):
        if kind == "import":
            found.imports.append(resolve(name, os.path.dirname(path)))
        elif kind == "impl":
            found.impls.add(target or name)
        elif kind in GLOBAL_KINDS or bracket:
            found.shared.add(name)
        if kind == "gc class":
            found.classes.add(name)
        elif kind in ("struct", "enum"):
            found.scoped.add(name)
        elif kind == "fn" and bracket:
            found.generic.add(name)
    return found


def closure(path):
    """Every file reached from `path`, itself included."""
    seen = {path}
    queue = [path]
    while queue:
        for target in scan(queue.pop()).imports:
            if target and target not in seen:
                seen.add(target)
                queue.append(target)
    return seen


def lines(paths):
    return sum(scan(path).lines for path in paths)


class Names:
    """The names that decide whether two programs can become one.

    The compiler keeps some names in one table per program, whatever module they stand in:
    - shared: errors, aliases, interfaces, enums, classes, generics; declared twice = error
    - a class hides every struct of that name
    - a generic function makes `name[` a generic call in every module
    - an `impl` needs a type name that only one module has
    The library lives with its own pairs, so for `own` and
    `generic` only the names of tests count.
    """

    def __init__(self, paths):
        self.shared = {}
        self.classes, self.scoped, self.indexed = set(), set(), set()
        self.own, self.generic = set(), set()
        for path in paths:
            source = scan(path)
            self.shared.update((name, path) for name in source.shared)
            self.scoped |= source.scoped
            self.indexed |= source.indexed
            self.classes |= source.classes
            if path.startswith("tests/"):
                self.own |= source.shared | source.impls
                self.generic |= source.generic

    def add(self, other):
        self.shared.update(other.shared)
        self.scoped |= other.scoped
        self.classes |= other.classes
        self.own |= other.own
        self.generic |= other.generic
        self.indexed |= other.indexed

    def clashes(self, other):
        return (
            any(self.shared[name] != other.shared[name] for name in self.shared.keys() & other.shared.keys())
            or not (self.classes | other.classes).isdisjoint(self.scoped | other.scoped)
            or self._hides(other)
            or other._hides(self)
        )

    def _hides(self, other):
        return not (self.generic.isdisjoint(other.indexed) and self.own.isdisjoint(other.scoped | other.own))
