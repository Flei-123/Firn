#!/usr/bin/env python3
"""Shrink a finding: drop statements and blocks of `main` while the program is still accepted and still crashes."""

import argparse
import os
import signal
import subprocess
import sys
import tempfile


def crashes(args, text, work):
    source, exe = os.path.join(work, "p.fi"), os.path.join(work, "p")
    with open(source, "w") as out:
        out.write(text)
    env = dict(os.environ, FIRNLIB=args.lib)
    if subprocess.run([args.firnc, source, "-o", exe], env=env, capture_output=True, timeout=600).returncode:
        return False
    try:
        # only a fault: a shortened program may also panic, which is defined behaviour
        return subprocess.run([exe], capture_output=True, timeout=30, cwd=work).returncode == -signal.SIGSEGV
    except subprocess.TimeoutExpired:
        return False


def spans(lines, start):
    """Removable ranges of `main`, biggest first: balanced blocks, then single lines."""
    blocks = []
    for i in range(start, len(lines)):
        depth = lines[i].count("{") - lines[i].count("}")
        if depth <= 0:
            continue
        for j in range(i + 1, len(lines)):
            depth += lines[j].count("{") - lines[j].count("}")
            if depth == 0:
                blocks.append((i, j + 1))
                break
    singles = [(i, i + 1) for i in range(start, len(lines)) if lines[i].count("{") == lines[i].count("}")]
    return sorted(blocks, key=lambda s: s[0] - s[1]) + singles[::-1]


def reduce(args, text, work):
    lines = text.splitlines()
    changed = True
    while changed:
        changed = False
        start = lines.index("fn main() -> i32 {") + 1
        for begin, end in spans(lines, start):
            if end > len(lines) - 1:
                continue
            shorter = lines[:begin] + lines[end:]
            if crashes(args, "\n".join(shorter) + "\n", work):
                lines, changed = shorter, True
                break
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--firnc", required=True)
    ap.add_argument("--lib", required=True)
    ap.add_argument("files", nargs="+")
    args = ap.parse_args()
    for path in args.files:
        with open(path) as source:
            text = source.read()
        with tempfile.TemporaryDirectory(prefix="borrowreduce.") as work:
            if not crashes(args, text, work):
                print(f"== {path}: does not reproduce")
                continue
            small = reduce(args, text, work)
        print(f"== {path}\n" + small[small.index("fn main()"):])
    return 0


if __name__ == "__main__":
    sys.exit(main())
