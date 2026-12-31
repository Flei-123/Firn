#!/usr/bin/env python3
"""Gate: the functions that are checked and translated again after one changed line must not
grow with the program. Counted, not timed, so it holds on a loaded machine.

usage: scale_gate.py <firnc>
"""
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

SIZES = (8, 32)
FUNCTIONS_PER_MODULE = 20
COUNTS = (r"rechecked (\d+) functions", r"fn opt hit=\d+ miss=(\d+)", r"fn cg hit=\d+ miss=(\d+)",
          r"fn asm hit=\d+ miss=(\d+)")


def write_program(root, modules):
    for m in range(modules):
        functions = "".join(
            f"fn f{f}(x: u64) -> u64 {{\n    var y: u64 = x +% {f}\n"
            f"    while y > 1000 {{\n        y = y / 3\n    }}\n    return y\n}}\n"
            for f in range(FUNCTIONS_PER_MODULE))
        calls = "".join(f"    y = f{f}(y)\n" for f in range(FUNCTIONS_PER_MODULE))
        (root / f"m{m}.fi").write_text(
            f"profile app\nexport {{ entry }}\n{functions}fn entry(x: u64) -> u64 {{\n    var y: u64 = x\n"
            f"{calls}    return y\n}}\n")
    imports = "".join(f"import m{m}\n" for m in range(modules))
    calls = "".join(f"    v = m{m}.entry(v)\n" for m in range(modules))
    (root / "app.fi").write_text(
        f"profile app\nimport std.io\n{imports}fn main() -> i32 {{\n    var v: u64 = 7\n{calls}"
        '    io.print_line(f"{v}")\n    return 0\n}\n')


class Program:
    def __init__(self, firnc, root, modules):
        self.firnc, self.root = firnc, root
        root.mkdir()
        write_program(root, modules)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("FIRN")}
        self.env.update(FIRN_CACHE_DIR=str(root / "cache"), FIRN_CACHE_LOG="1")
        if "FIRNLIB" in os.environ:
            self.env["FIRNLIB"] = os.environ["FIRNLIB"]

    def run(self, *args, **env):
        done = subprocess.run([self.firnc, *args], cwd=self.root, env={**self.env, **env},
                              capture_output=True, text=True)
        if done.returncode:
            sys.exit(f"scale gate: '{' '.join(args)}' failed:\n{done.stderr[-1000:]}")
        return done.stderr

    def edit(self, number):
        file = self.root / "m1.fi"
        file.write_text(re.sub(r"var y: u64 = x \+% 3(\d*)\b", f"var y: u64 = x +% 3{number}", file.read_text()))

    def output(self, exe):
        return subprocess.run([self.root / exe], capture_output=True, text=True, check=True).stdout


def measure(program):
    """What the runs after one edit did again; fails when they did not reuse the last result."""
    build = ("--opt-level=release-safe", "-o", "app", "app.fi")
    program.run("check", "app.fi")
    if "cache: hit" not in (log := program.run("check", "app.fi", FIRNC="/somewhere/else/firnc")):
        sys.exit(f"scale gate: a variable the compiler does not read changed the cache key:\n{log}")
    program.run(*build)
    program.edit(1)
    logs = program.run("check", "app.fi")
    program.edit(2)
    logs += program.run(*build)
    for wanted in ("cache: partial check", "cache: partial build"):
        if wanted not in logs:
            sys.exit(f"scale gate: no '{wanted}' after one changed line:\n{logs}")
    program.run("--no-cache", "--opt-level=release-safe", "-o", "scratch", "app.fi")
    if program.output("app") != program.output("scratch"):
        sys.exit("scale gate: the build after the edit differs from a build from scratch")
    return [[int(n) for n in re.findall(pattern, logs)] for pattern in COUNTS]


def main():
    firnc = str(Path(sys.argv[1]).resolve())
    with tempfile.TemporaryDirectory(prefix="scale-gate-") as tmp:
        small, large = (measure(Program(firnc, Path(tmp) / f"n{n}", n)) for n in SIZES)
    if small != large or not all(small):
        sys.exit(f"scale gate FAILED: work after one line grows with the program\n"
                 f"  {COUNTS}\n  {SIZES[0]} modules: {small}\n  {SIZES[1]} modules: {large}")
    print(f"scale gate ok: after one line {SIZES[0]} and {SIZES[1]} modules do the same work {small}")


if __name__ == "__main__":
    main()
