#!/usr/bin/env python3
"""Groups test programs into bundles: one program that holds many tests.

Usage: plan.py <out dir> < list of test files
Writes <out dir>/<bundle>/ with root.fi, case_<n>.fi and members.tsv ("<n><TAB><file>").
A file that cannot share a program with others appears in no bundle.
"""

import os
import re
import sys

import imports

MAX_CASES = 48
MAX_LINES = 90_000  # library lines per bundle: larger ones become the long pole
ROOM = 1.1  # a program above MAX_LINES still takes in others that need the same library

MAIN = re.compile(r"^fn main\((start: u64)?\)( -> i32)? \{", re.M)
HOOK = re.compile(r"^fn (__\w+)\(", re.M)
EXPECTATION = re.compile(r"// expect_(exit|out): ")
# Functions the compiler calls by name, one per program: the root passes them on to the running case.
HOOKS = {
    "__thread_work": ("kind: u64, arg: u64", "kind, arg", " -> u64", "return 0"),
    "__gc_finalize": ("kind: u64, p: *mut u8", "kind, p", "", "return"),
}

ROOT = """\
import std.rt
{imports}

static mut running: i32 = 0
{hooks}
fn bundle_case(start: u64) -> i32 {{
    let name: u64 = rt.arg_ptr(start, 0)
    var number: i32 = 0
    var i: usize = 0
    while rt.ld8(name, i) != 0 as u8 {{
        let octet: i32 = rt.ld8(name, i) as i32
        if octet == 47 {{
            number = 0
        }}
        if octet >= 48 && octet <= 57 && number < 1000 {{ number = number * 10 + octet - 48 }}
        i = i + 1
    }}
    return number
}}

fn main(start: u64) -> i32 {{
    let number: i32 = bundle_case(start)
    running = number
{calls}
    return 250
}}
"""

# The compiler loads these on its own, so a test that reuses one of their names is on its own too.
IMPLICIT = imports.Names(
    os.path.join(folder, name)
    for folder in ("lib/std", "lib/rt", "lib/gc")
    for name in os.listdir(folder)
    if name.endswith(".fi")
)


def alone_patterns():
    with open(os.path.join(os.path.dirname(__file__), "alone.tsv")) as table:
        rows = [line.split("\t")[0] for line in table if line.strip() and not line.startswith("#")]
    return re.compile("|".join(f"(?:{row})" for row in rows), re.M)


ALONE = alone_patterns()


class Case:
    def __init__(self, path):
        self.path = path
        self.text = imports.read(path)
        self.main = MAIN.search(self.text)
        self.hooks = set(HOOK.findall(self.text))
        self.modules = imports.closure(path) - {path}
        self.names = imports.Names(self.modules | {path})

    def can_share(self):
        header = self.text.split("\n", 1)[0]
        shared = imports.scan(self.path).shared
        return bool(
            self.main
            and EXPECTATION.match(header)
            and self.hooks <= HOOKS.keys()
            and not ALONE.search(self.text)
            and shared.isdisjoint(IMPLICIT.shared)
            and shared.isdisjoint(IMPLICIT.scoped)
        )

    def dispatch(self, number):
        """One line per case, so that `sed` can drop a case from the program."""
        call = f"case_{number}.main({'start' if self.main[1] else ''})"
        body = f"return {call}" if self.main[2] else f"{call}; return 0"
        return f"    if number == {number} {{ {body} }}"


def hook(name, numbered):
    """The program-wide `name`, or nothing: a hook that exists changes what the runtime does."""
    parameters, arguments, result, default = HOOKS[name]
    owners = [number for number, case in numbered if name in case.hooks]
    if not owners:
        return ""
    calls = "\n".join(
        f"    if running == {n} {{ {'return ' if result else ''}case_{n}.{name}({arguments}){'' if result else '; return'} }}"
        for n in owners
    )
    return f"fn {name}({parameters}){result} {{\n{calls}\n    {default}\n}}"


class Bundle:
    def __init__(self, case):
        self.cases = [case]
        self.modules = set(case.modules)
        self.names = imports.Names(self.modules | {case.path})
        self.lines = imports.lines(self.modules)
        self.limit = max(MAX_LINES, self.lines * ROOM)

    def cost(self, case):
        """Library lines the case adds, None if it does not fit."""
        if len(self.cases) >= MAX_CASES or self.names.clashes(case.names):
            return None
        added = imports.lines(case.modules - self.modules)
        return added if self.lines + added <= self.limit else None

    def add(self, case, added):
        self.cases.append(case)
        self.names.add(case.names)
        self.modules |= case.modules
        self.lines += added


def group(cases):
    """Heaviest programs first; each joins the bundle where it adds the fewest lines."""
    bundles = []
    for case in sorted(cases, key=lambda c: (-imports.lines(c.modules), c.path)):
        costs = [(added, i) for i, b in enumerate(bundles) if (added := b.cost(case)) is not None]
        if costs:
            added, index = min(costs)
            bundles[index].add(case, added)
        else:
            bundles.append(Bundle(case))
    return [b for b in bundles if len(b.cases) > 1]


def write(bundle, folder):
    os.makedirs(folder)
    # Relative imports and __include_str paths of a test start at its own folder.
    for name in os.listdir("tests"):
        if os.path.isdir(os.path.join("tests", name)):
            os.symlink(os.path.abspath(os.path.join("tests", name)), os.path.join(folder, name))
    numbered = list(enumerate(bundle.cases, 1))
    for number, case in numbered:
        with open(os.path.join(folder, f"case_{number}.fi"), "w", encoding="utf-8", errors="surrogateescape") as out:
            out.write(case.text)
    root = ROOT.format(
        imports="\n".join(f"import case_{number}" for number, _ in numbered),
        hooks="\n\n".join(filter(None, (hook(name, numbered) for name in HOOKS))),
        calls="\n".join(case.dispatch(number) for number, case in numbered),
    )
    with open(os.path.join(folder, "root.fi"), "w") as out:
        out.write(root)
    with open(os.path.join(folder, "members.tsv"), "w") as out:
        out.writelines(f"{number}\t{case.path}\n" for number, case in numbered)


def main():
    out = sys.argv[1]
    cases = [Case(p) for p in sys.stdin.read().split() if os.path.dirname(p) == "tests"]
    bundles = group([c for c in cases if c.can_share()])
    os.symlink(os.path.abspath("lib"), os.path.join(out, "lib"))
    for index, bundle in enumerate(bundles):
        write(bundle, os.path.join(out, f"bundle_{index:03}"))


if __name__ == "__main__":
    main()
