#!/usr/bin/env python3
"""Which test programs a change can break.

Usage: affected.py <changed file> ... < list of test files
Prints the affected ones; what nothing here covers goes to standard error.
"""

import os
import sys

import imports

# A compiler change can break every program. The programs that need little of the library
# test the language itself and build in seconds, so they stand in for all of them here.
LANGUAGE_TEST_LINES = 2_000
COMPILER = ("compiler/src/", "compiler/Cargo", "lib/rt/", "lib/gc/")
FIRNC1 = ("lib/firnc1/", "bin/")


def main():
    changed = sys.argv[1:]
    tests = [t for t in sys.stdin.read().split() if not t.startswith("tests/neg/")]
    affected = set()
    uncovered = []
    for path in changed:
        if path.startswith(COMPILER):
            hit = {t for t in tests if imports.lines(imports.closure(t)) <= LANGUAGE_TEST_LINES}
        elif path.endswith(".fi"):
            hit = {t for t in tests if path in imports.closure(t)}
        elif path.startswith(("tests/", "testdata/")):
            name = os.path.basename(path)
            hit = {t for t in tests if name in imports.read(t)}
        else:
            hit = set()
        if path.startswith(FIRNC1):
            uncovered.append(f"{path} (tools/diff_c0c1.sh compares the two compilers)")
        elif not hit:
            uncovered.append(path)
        affected |= hit
    print("\n".join(sorted(affected)))
    if uncovered:
        print("not covered by a test program:", ", ".join(uncovered), file=sys.stderr)


if __name__ == "__main__":
    main()
