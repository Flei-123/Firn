#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""A build after a random edit must equal a build from scratch (docs/CACHE.md, "Partial build").

Usage: random_builds.py <firnc> [rounds] [seed] [main file below the repository]

Every round edits one module of the program and compares binary, messages and exit code of a
cached build with those of a --no-cache build. The report counts how many builds were partial
and why the others were not; without a single partial one the test proves nothing and fails.
"""
import collections
import os
import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools" / "check"))
import mutations  # noqa: E402
import random_edits  # noqa: E402

UNDO_CHANCE = 0.5
LEVEL = "--opt-level=release-safe"


def build(firnc, env, work, out, *args):
    done = subprocess.run([firnc, LEVEL, *args, "main.fi", "-o", out], cwd=work, env=env,
                          capture_output=True, text=True, timeout=600)
    lines = done.stderr.splitlines()
    messages = [line for line in lines if not line.startswith("cache: ")]
    events = [line[len("cache: "):] for line in lines if line.startswith("cache: ")]
    return done.returncode, messages, events


def compare(firnc, env, work, reasons):
    for name in ("warm", "cold"):
        (work / name).unlink(missing_ok=True)
    warm, warm_messages, events = build(firnc, env, work, "warm")
    cold, cold_messages, _ = build(firnc, env, work, "cold", "--no-cache")
    reasons.update(e for e in events if e.startswith(("partial build", "full build", "hit")))
    same = (warm, warm_messages) == (cold, cold_messages)
    if same and cold == 0:
        same = (work / "warm").read_bytes() == (work / "cold").read_bytes()
    return same, cold


def main():
    firnc = str(Path(sys.argv[1]).resolve())
    rounds = int(sys.argv[2]) if len(sys.argv) > 2 else 20
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1848
    rng = random.Random(seed)
    reasons = collections.Counter()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        shutil.copytree(ROOT / "lib", work / "lib", symlinks=True)
        source = (ROOT / sys.argv[4]).read_text() if len(sys.argv) > 4 else random_edits.DRIVER
        (work / "main.fi").write_text(source)
        env = dict(os.environ, FIRNLIB=str(work / "lib"), FIRN_CACHE_DIR=str(work / "cache"),
                   FIRN_CACHE_LOG="1")
        env.pop("FIRN_NO_CACHE", None)
        same, code = compare(firnc, env, work, reasons)
        if not same or code != 0:
            print("random builds: the untouched program does not build")
            return 1
        modules = random_edits.modules_of(firnc, env, work)
        failed = rejected = 0
        for step in range(rounds):
            module = rng.choice(modules)
            before = module.read_text()
            mutate = rng.choice(mutations.ALL)
            module.write_text("\n".join(mutate(before.split("\n"), rng)))
            same, code = compare(firnc, env, work, reasons)
            rejected += code != 0
            if not same:
                failed += 1
                print(f"  FAIL  seed {seed} step {step}: {mutate.__name__} in {module.name}")
                keep_case(work, module, before, step, seed)
            if code != 0 or rng.random() < UNDO_CHANCE:
                module.write_text(before)
    for reason, count in reasons.most_common():
        print(f"  {count:4} x {reason}")
    print(f"random builds: {rounds - failed} ok, {failed} failed ({rejected} edits rejected)")
    return 1 if failed or not reasons["partial build"] else 0


def keep_case(work, module, before, step, seed):
    """With FIRN_KEEP_CASES=<dir> both binaries and the edit stay for a look."""
    keep = os.environ.get("FIRN_KEEP_CASES")
    if keep:
        case = Path(keep) / f"{seed}-{step}"
        case.mkdir(parents=True, exist_ok=True)
        (case / "before.fi").write_text(before)
        shutil.copy(module, case / "after.fi")
        for name in ("warm", "cold"):
            if (work / name).exists():
                shutil.copy(work / name, case / name)


if __name__ == "__main__":
    sys.exit(main())
