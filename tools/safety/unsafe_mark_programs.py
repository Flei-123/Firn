#!/usr/bin/env python3
"""Adds `unsafe` to test and example programs, which have no import path a wrapper could name."""
import concurrent.futures
import os
import re
import subprocess
import sys
import tempfile

import unsafe_mark

ROOT = unsafe_mark.ROOT
SCOPES = ("tests", "examples")
# Frozen by sha256 (tools/stability): they prove that unmarked programs keep building.
FROZEN = os.path.join("tests", "stable") + os.sep
SITE = re.compile(r"^(.*?):(\d+):\d+: warning: ")
JOBS = int(os.environ.get("JOBS", "4"))


def program_files():
    out = subprocess.run(["git", "ls-files", *("%s/*.fi" % s for s in SCOPES)], cwd=ROOT, capture_output=True, text=True, check=True)
    return [f for f in out.stdout.split("\n") if f and not f.startswith(FROZEN)]


def compile_flags(path):
    with open(os.path.join(ROOT, path), errors="replace") as f:
        src = f.read()
    is_test_file = re.search(r"^#\[test\]", src, re.M) and not re.search(r"^fn main", src, re.M)
    return ["--test"] if is_test_file else ["--emit=asm"]


def check(path):
    """Returns (path, outcome, {file: lines}); the outcome ignores positions, which marking moves."""
    env = dict(os.environ, FIRNLIB=os.path.join(ROOT, "lib"), FIRN_NO_CACHE="1")
    scopes = ["--unsafe-scope=%s/" % s for s in SCOPES]
    with tempfile.TemporaryDirectory() as work:
        cmd = [unsafe_mark.FIRNC, *compile_flags(path), "--unsafe=warn", *scopes, path, "-o", os.path.join(work, "out")]
        try:
            proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors="replace", env=env, timeout=600)
        except subprocess.TimeoutExpired:
            return path, "timeout", {}
    sites = {}
    errors = []
    for row in proc.stderr.splitlines():
        m = SITE.match(row)
        if m:
            name = os.path.relpath(os.path.realpath(os.path.join(ROOT, m.group(1))), ROOT)
            if name.split(os.sep)[0] in SCOPES and not name.startswith(FROZEN):
                sites.setdefault(name, set()).add(int(m.group(2)))
        elif "error" in row:
            errors.append(re.sub(r":\d+:\d+", "", row))
    return path, "%d %s" % (proc.returncode, "|".join(errors[:1])), sites


def check_all(paths):
    with concurrent.futures.ThreadPoolExecutor(JOBS) as pool:
        return {path: (outcome, sites) for path, outcome, sites in pool.map(check, paths)}


def read(name):
    with open(os.path.join(ROOT, name)) as f:
        return f.read().split("\n")


def merge_sites(results):
    merged = {}
    for _, sites in results.values():
        for name, lines in sites.items():
            merged.setdefault(name, set()).update(lines)
    return merged


class Marker:
    def __init__(self, roots):
        self.first = check_all(roots)
        self.results = dict(self.first)
        self.originals = {}
        self.wide = set()
        self.given_up = set()

    def wrap(self, sites):
        changed = set()
        for name, lines in sites.items():
            if name in self.given_up:
                continue
            src = read(name)
            self.originals.setdefault(name, list(src))
            if unsafe_mark.wrap_round(src, sorted(lines), name not in self.wide):
                unsafe_mark.write(os.path.join(ROOT, name), src)
                changed.add(name)
        return changed

    def retreat(self, name):
        """Narrow marks failed here: start over with whole bodies, then leave the file alone."""
        unsafe_mark.write(os.path.join(ROOT, name), self.originals[name])
        (self.given_up if name in self.wide else self.wide).add(name)

    def users_of(self, names):
        return [r for r, (_, sites) in self.first.items() if r in names or names & set(sites)]

    def run(self):
        for round_no in range(20):
            sites = merge_sites(self.results)
            changed = self.wrap(sites)
            stuck = {n for n in sites if n in self.originals and n not in changed and n not in self.given_up}
            for name in stuck:
                # A file with whole bodies marked keeps its progress: only a top level site is left.
                if name in self.wide:
                    self.given_up.add(name)
                else:
                    self.retreat(name)
            touched = changed | stuck
            if not touched:
                return
            roots = self.users_of(touched)
            self.results.update(check_all(roots))
            broken = [r for r in roots if self.results[r][0] != self.first[r][0]]
            for name in {n for r in broken for n in {r, *self.first[r][1]} if n in self.originals and n in touched}:
                self.retreat(name)
            if broken:
                self.results.update(check_all(self.users_of(touched)))
            print("round %d: %d files changed, %d roots broke" % (round_no + 1, len(changed), len(broken)), flush=True)


def main():
    marker = Marker(program_files())
    before = merge_sites(marker.first)
    print("before: %d sites in %d files" % (sum(map(len, before.values())), len(before)), flush=True)
    marker.run()
    final = check_all(program_files())
    left = merge_sites(final)
    print("after: %d sites in %d files, %d given up" % (sum(map(len, left.values())), len(left), len(marker.given_up)))
    for name in sorted(left):
        print("left %s: %d (lines %s)" % (name, len(left[name]), ",".join(map(str, sorted(left[name])[:8]))))
    for root in sorted(final):
        if final[root][0] != marker.first[root][0]:
            print("changed outcome %s: '%s' -> '%s'" % (root, marker.first[root][0], final[root][0]))
    return 1 if left else 0


if __name__ == "__main__":
    sys.exit(main())
