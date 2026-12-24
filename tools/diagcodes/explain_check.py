#!/usr/bin/env python3
"""Compiles every example of lib/diagnostics/explain.

usage: explain_check.py FIRNC [FIRNC1 ..]

For the first compiler (the reference) the "Wrong" example must report the code
of its file and the "Right" example must compile without it. The others only
have to accept the "Right" example: stage 1 does not yet name every mistake.
"""
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys
import tempfile

import registry

EXPLAIN = registry.ROOT / "lib/diagnostics/explain"
BLOCK = re.compile(r"^## (Wrong|Right)\n\n```firn\n(.*?)^```$", re.M | re.S)
MINIMUM = 80


def compile_source(compiler, source, scratch, name):
    path = pathlib.Path(scratch, name + ".fi")
    path.write_text(source)
    env = dict(os.environ, FIRNLIB=str(registry.ROOT / "lib"))
    run = subprocess.run(
        [compiler, str(path), "-o", str(path.with_suffix(""))],
        capture_output=True, text=True, errors="replace", env=env, timeout=120,
    )
    return run.returncode, run.stderr


def problems_of(compiler, page, scratch, reference):
    code = page.stem
    blocks = dict(BLOCK.findall(page.read_text()))
    if set(blocks) != {"Wrong", "Right"}:
        return ["%s: needs a '## Wrong' and a '## Right' firn block" % code]
    mark = "[%s]" % code
    tag = "%s-%s" % (code, pathlib.Path(compiler).name)
    out = []
    if reference:
        _, wrong = compile_source(compiler, blocks["Wrong"], scratch, tag + "-wrong")
        if mark not in wrong:
            out.append("%s: wrong example does not report it: %s" % (tag, wrong[:160].strip()))
    status, right = compile_source(compiler, blocks["Right"], scratch, tag + "-right")
    if status != 0 or mark in right:
        out.append("%s: right example does not compile: %s" % (tag, right[:160].strip()))
    return out


def main():
    compilers = [str(pathlib.Path(c).resolve()) for c in sys.argv[1:]]
    if not compilers:
        raise SystemExit(__doc__)
    pages = sorted(EXPLAIN.glob("F*.md"))
    known = {code for code, _, _ in registry.entries()}
    problems = ["%s: no such code" % p.stem for p in pages if p.stem not in known]
    if len(pages) < MINIMUM:
        problems.append("only %d explanations, %d expected" % (len(pages), MINIMUM))
    with tempfile.TemporaryDirectory() as scratch:
        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            jobs = [pool.submit(problems_of, c, p, scratch, c == compilers[0]) for c in compilers for p in pages]
            for job in jobs:
                problems += job.result()
    for problem in problems:
        print("explain: " + problem)
    print("explain: %d pages, %d problem(s)" % (len(pages), len(problems)))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
