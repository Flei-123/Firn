"""Reads, matches and extends lib/diagnostics/codes.tsv.

The matching rule has two more implementations that must agree with this one:
compiler/src/codes.rs and lib/firnc1/codes.fi.
"""
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[2]
REGISTRY = ROOT / "lib/diagnostics/codes.tsv"
LOCK = ROOT / "tools/diagcodes/codes.lock"
UNCODED = "F0000"
DRIVER = "F0001"
SLOT = "{}"
TITLE_MAX = 80


def entries(path=REGISTRY):
    """(code, title, pattern) per line."""
    out = []
    for number, line in enumerate(path.read_text().splitlines(), 1):
        fields = line.split("\t")
        if len(fields) != 3:
            raise SystemExit("%s:%d: expected code<TAB>title<TAB>pattern" % (path, number))
        out.append(tuple(fields))
    return out


def fit(pattern, msg):
    """The fixed length of `pattern` if it matches `msg`, else None."""
    parts = pattern.split(SLOT)
    if len(parts) == 1:
        return len(pattern) if msg == pattern else None
    if not msg.startswith(parts[0]):
        return None
    at = len(parts[0])
    for part in parts[1:-1]:
        found = msg.find(part, at)
        if found < 0:
            return None
        at = found + len(part)
    if not msg.endswith(parts[-1]) or len(msg) - len(parts[-1]) < at:
        return None
    return sum(len(p) for p in parts)


def code_of(msg, table):
    best, best_fixed = UNCODED, 0
    for code, _, pattern in table:
        fixed = fit(pattern, msg)
        if fixed is not None and fixed > best_fixed:
            best, best_fixed = code, fixed
    return best


def title_of(pattern):
    title = re.sub(r"\{\}", "..", pattern)
    return title if len(title) <= TITLE_MAX else title[: TITLE_MAX - 2] + ".."


def generalize(msg):
    """Turns a message seen at run time into a pattern: names and numbers vary."""
    msg = re.sub(r"'[^' ]*(?: [^' ]+)?'", "'{}'", msg)
    return re.sub(r"(?<![\w{])\d+(?![\w}])", SLOT, msg)


def add(patterns):
    """Appends one line per pattern with the next free code."""
    table = entries()
    top = max(int(code[1:]) for code, _, _ in table)
    with REGISTRY.open("a") as out:
        for offset, pattern in enumerate(patterns, 1):
            out.write("F%04d\t%s\t%s\n" % (top + offset, title_of(pattern), pattern))
