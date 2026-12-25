#!/usr/bin/env python3
"""Every diagnostic has a stable code.

    check.py                  registry format, frozen meanings, message literals
    check.py --corpus FIRNC   also compile every negative, borrow and escape test: no F0000
    check.py --add [..]       append the missing registry lines
    check.py --freeze         record the current meanings in codes.lock
"""
import argparse
import concurrent.futures
import os
import pathlib
import re
import subprocess
import sys
import tempfile

import messages
import registry

MIN_FIXED = 4
HEAD = re.compile(r"^(?:\S+:\d+:\d+: )?(?:error|warning)\[F0000\]: (.*)$", re.M)


def format_errors(table):
    out, titles = [], {}
    for code, title, pattern in table:
        if not re.fullmatch(r"F\d{4}", code):
            out.append("bad code %r" % code)
        if titles.setdefault(code, title) != title:
            out.append("%s has two meanings: %r and %r" % (code, titles[code], title))
        fixed = len(pattern.replace(registry.SLOT, ""))
        if fixed < MIN_FIXED:
            out.append("%s: pattern %r would match almost anything" % (code, pattern))
    return out


def meaning_errors(table):
    titles = {code: title for code, title, _ in table}
    out = []
    for line in registry.LOCK.read_text().splitlines():
        code, title = line.split("\t")
        if titles.get(code) != title:
            out.append("%s changed its meaning: was %r, is %r" % (code, title, titles.get(code)))
    return out


def freeze(table):
    seen = {code: title for code, title, _ in table}
    registry.LOCK.write_text("".join("%s\t%s\n" % kv for kv in sorted(seen.items())))


def missing_literals(table):
    """{pattern: first source position} for literals without a line."""
    known = {pattern for _, _, pattern in table}
    out = {}
    for text, where in messages.all_messages(registry.ROOT):
        if text not in known:
            out.setdefault(text, where)
    return out


def negative_tests():
    tests = registry.ROOT / "tests"
    # The borrow checker builds its texts from parts, only its own corpus shows them.
    borrow = sorted(registry.ROOT.glob("tools/safety/borrow/*.fi"))
    escape = sorted(registry.ROOT.glob("tools/escape/reject/*.fi"))
    return sorted(tests.glob("neg/*.fi")) + sorted(tests.glob("stable/neg/*.fi")) + borrow + escape


def uncoded_in(compiler, source, scratch):
    env = dict(os.environ, FIRNLIB=str(registry.ROOT / "lib"))
    run = subprocess.run(
        [compiler, str(source), "-o", os.path.join(scratch, source.stem)],
        capture_output=True, text=True, errors="replace", env=env, timeout=120,
    )
    return [(msg, source.name) for msg in HEAD.findall(run.stderr)]


def missing_in_corpus(compiler):
    out = {}
    with tempfile.TemporaryDirectory() as scratch:
        with concurrent.futures.ThreadPoolExecutor(8) as pool:
            jobs = [pool.submit(uncoded_in, compiler, s, scratch) for s in negative_tests()]
            for job in jobs:
                for msg, name in job.result():
                    out.setdefault(registry.generalize(msg), name)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--corpus", metavar="FIRNC", action="append", default=[])
    ap.add_argument("--add", action="store_true")
    ap.add_argument("--freeze", action="store_true")
    args = ap.parse_args()
    table = registry.entries()
    missing = missing_literals(table)
    for compiler in args.corpus:
        for pattern, where in missing_in_corpus(str(pathlib.Path(compiler).resolve())).items():
            missing.setdefault(pattern, where)
    if args.add:
        registry.add(sorted(missing, key=lambda m: (missing[m], m)))
        print("added %d line(s)" % len(missing))
        return 0
    if args.freeze:
        freeze(table)
        return 0
    problems = format_errors(table) + meaning_errors(table)
    problems += ["no code for %r (%s)" % kv for kv in sorted(missing.items())]
    for problem in problems:
        print("diagcodes: " + problem)
    if missing:
        print("diagcodes: `python3 tools/diagcodes/check.py --add` appends the lines")
    print("diagcodes: %d codes, %d problem(s)" % (len({c for c, _, _ in table}), len(problems)))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
