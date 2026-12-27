"""What a Firn program reads, found from its text."""

import os
import re
from collections import namedtuple
from functools import lru_cache

IMPORT = re.compile(r"^(?:export |#\[.*\] )?import ([\w.@]+)", re.M)

Source = namedtuple("Source", "lines imports")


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
    found = [resolve(name, os.path.dirname(path)) for name in IMPORT.findall(text)]
    return Source(text.count("\n"), found)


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
