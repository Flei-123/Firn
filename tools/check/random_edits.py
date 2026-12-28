#!/usr/bin/env python3
"""Random edits of real lib/ modules: warm `check` = cold `check` = build.

A copy of lib/ is edited step by step. One difference in stderr or exit code is
a failure: it would mean the cache can answer with a stale verdict.

Usage: python3 tools/check/random_edits.py <firnc> [rounds] [seed]
"""

import os
import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import mutations

ROOT = Path(__file__).resolve().parents[2]
DRIVER = """import std.io
import std.text
import std.vec
import std.csv
import std.json

fn main() -> i32 {
    return 0
}
"""
# Most edits are undone again, so that later rounds meet a program that passes
# and therefore gets remembered.
UNDO_CHANCE = 0.7


def compile_run(firnc, env, work, args):
    done = subprocess.run([firnc, *args], cwd=work, env=env,
                          capture_output=True, timeout=300)
    return done.returncode, done.stderr


def compare(firnc, env, work):
    warm = compile_run(firnc, env, work, ["check", "main.fi"])
    again = compile_run(firnc, env, work, ["check", "main.fi"])
    cold = compile_run(firnc, env, work, ["check", "--no-cache", "main.fi"])
    build = compile_run(firnc, env, work, ["--no-cache", "main.fi", "-o", "out"])
    return warm == again == cold == build, cold[0]


def modules_of(firnc, env, work):
    compile_run(firnc, env, work, ["--deps-out=deps.txt", "main.fi", "-o", "out"])
    deps = (work / "deps.txt").read_text().split()
    lib = str((work / "lib").resolve())
    return sorted(Path(d) for d in deps if d.startswith(lib))


def main():
    firnc = str(Path(sys.argv[1]).resolve())
    rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 30
    rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1857)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        shutil.copytree(ROOT / "lib", work / "lib", symlinks=True)
        (work / "main.fi").write_text(DRIVER)
        env = dict(os.environ, FIRNLIB=str(work / "lib"),
                   FIRN_CACHE_DIR=str(work / "cache"))
        env.pop("FIRN_NO_CACHE", None)
        env.pop("FIRN_CACHE_LOG", None)
        same, code = compare(firnc, env, work)
        modules = modules_of(firnc, env, work) if code == 0 else []
        if not same or not modules:
            print("check random edits: the untouched program does not pass")
            return 1
        failed = rejected = 0
        for step in range(rounds):
            module = rng.choice(modules)
            before = module.read_text()
            mutate = rng.choice(mutations.ALL)
            module.write_text("\n".join(mutate(before.split("\n"), rng)))
            same, code = compare(firnc, env, work)
            rejected += code != 0
            if not same:
                failed += 1
                print(f"  FAIL  step {step}: {mutate.__name__} in {module.name}")
            if code != 0 or rng.random() < UNDO_CHANCE:
                module.write_text(before)
        print(f"check random edits: {rounds - failed} ok, {failed} failed "
              f"({rejected} edits rejected by the compiler, {len(modules)} modules)")
        return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
