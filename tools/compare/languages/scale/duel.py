#!/usr/bin/env python3
"""Check and build times after one changed line, on a generated workspace (README.md).

usage: duel.py <firn|rust|blood> <workspace> <rounds>
environment: FIRNC and FIRNLIB (firn), BLOOD (blood), DUEL_TMP (build directories)
"""
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from toolchains import TOOLCHAINS  # noqa: E402

KINDS = ("check", "dev", "release")


class Duel:
    def __init__(self, tool, workspace, rounds, tmp):
        self.name, self.workspace, self.rounds = tool, workspace, rounds
        tmp.mkdir(parents=True, exist_ok=True)
        self.tool = TOOLCHAINS[tool](workspace, tmp)
        # Every edit writes a value that was never in the file, so no cache can know it.
        self.salt = int(time.time()) % 800000 + 100001

    def run(self, command):
        start = time.perf_counter()
        done = subprocess.run(command, cwd=self.tool.root, env=self.tool.env, capture_output=True, text=True)
        took = time.perf_counter() - start
        if done.returncode:
            sys.exit(f"{self.name} failed: {(done.stderr + done.stdout)[-600:]}")
        return took

    def edit(self, package):
        self.salt += 2
        file = self.tool.source(package)
        file.write_text(re.sub(r"(let salt: u64 = )\d+", rf"\g<1>{self.salt}", file.read_text()))

    def after_edits(self, command, package):
        self.edit(package)
        self.run(command)
        times = []
        for _ in range(self.rounds):
            self.edit(package)
            times.append(self.run(command))
        return times

    def measure(self, packages):
        if command := self.tool.prepare():
            self.run(command)
        commands = self.tool.commands()
        for kind in KINDS:
            line = f"{self.name} {self.workspace.name} {kind:8} cold {self.run(commands[kind]):7.2f}s"
            for where, package in (("leaf", packages[-1]), ("mid", packages[len(packages) // 2])):
                times = self.after_edits(commands[kind], package)
                line += f"  {where}-edit {statistics.median(times):7.3f}s (min {min(times):.3f})"
            print(line, flush=True)


def main():
    tool, workspace, rounds = sys.argv[1], Path(sys.argv[2]).resolve(), int(sys.argv[3])
    listing = workspace / "rust" if (workspace / "rust").exists() else workspace / "blood"
    packages = sorted(p.name for p in listing.glob("pkg_*"))
    base = Path(os.environ.get("DUEL_TMP") or tempfile.mkdtemp(prefix="duel-"))
    Duel(tool, workspace, rounds, base / tool / workspace.name).measure(packages)


if __name__ == "__main__":
    main()
