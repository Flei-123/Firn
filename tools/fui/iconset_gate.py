#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Keeps one icon set: no second set comes back, and every icon name in the code exists."""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCANNED = ("lib", "examples", "templates", "tools", "tests")
SECOND_SET = re.compile(r"^import\s+fui\.lucide\b|\blucide\.[A-Za-z_]")
# Calls that look an icon up by name at run time; a typo there only shows as an empty button.
NAMED_USE = re.compile(r"(?:ds_icons\.(?:find|draw)\([^\"\n)]*|jicons\.put\([^\"\n]*)\"([a-z][a-z0-9_-]*)\"")
UNKNOWN_ON_PURPOSE = {"no_such_icon", "no-such-icon-x"}


def catalogue():
    with open(os.path.join(ROOT, "lib", "fui", "ds_icons_names.fi"), encoding="utf-8") as fh:
        return set(re.findall(r'return "([a-z0-9_]+)"', fh.read()))


def sources():
    for top in SCANNED:
        for folder, _dirs, names in os.walk(os.path.join(ROOT, top)):
            for name in names:
                if name.endswith(".fi"):
                    yield os.path.join(folder, name)


def check(path, known):
    problems = []
    with open(path, encoding="utf-8", errors="replace") as fh:
        for number, line in enumerate(fh, 1):
            code = line.split("//", 1)[0]
            where = "%s:%d" % (os.path.relpath(path, ROOT), number)
            if SECOND_SET.search(code):
                problems.append("%s: second icon set (use fui.ds_icons)" % where)
            for name in NAMED_USE.findall(code):
                if name not in known and name not in UNKNOWN_ON_PURPOSE:
                    problems.append("%s: unknown icon name '%s'" % (where, name))
    return problems


def main():
    known = catalogue()
    problems = [p for path in sorted(sources()) for p in check(path, known)]
    if os.path.exists(os.path.join(ROOT, "lib", "fui", "lucide.fi")):
        problems.append("lib/fui/lucide.fi is back")
    for problem in problems:
        print(problem)
    print("iconset gate: %s (%d names)" % ("FAILED" if problems or not known else "OK", len(known)))
    return 1 if problems or not known else 0


if __name__ == "__main__":
    sys.exit(main())
