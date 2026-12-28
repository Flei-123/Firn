#!/usr/bin/env python3
"""Random edits of the programs in tests/: a check that follows an edit says the same as a full one.

Each program is checked in full once, then edited again and again. After every edit the
check with the remembered state (compiler/src/recheck) and one without a cache have to
agree in every byte of stderr and in the exit code.

With `--warnings` the programs lose their `unsafe` markers and are checked with
`--unsafe=warn`, so that nearly every one of them gives warnings.

Usage: python3 tools/check/edit_corpus.py [--warnings] <firnc> [programs] [edits per program] [seed]
"""

import collections
import os
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import mutations

ROOT = Path(__file__).resolve().parents[2]
JOBS = 8
LOG = b"cache: "
UNSAFE_MARKER = re.compile(r"\bunsafe (?=\{|fn\b)")


def check(firnc, work, name, env, *flags):
    done = subprocess.run([firnc, "check", *flags, name], cwd=work, env=env, capture_output=True, timeout=300)
    lines = done.stderr.splitlines(keepends=True)
    log = [line.decode().strip() for line in lines if line.startswith(LOG)]
    return (done.returncode, b"".join(line for line in lines if not line.startswith(LOG))), log


def way_of(log):
    """How the check came to its answer."""
    known = [line.split("cache: ")[1] for line in log]
    return next((line for line in known if line not in ("miss", "hit")), known[-1] if known else "")


def edit_program(firnc, work, source, edits, seed, flags):
    """(edits, ways, complaints) of one program."""
    rng = random.Random(seed)
    name = f"edited_{source.stem}.fi"
    env = dict(os.environ, FIRNLIB=str(ROOT / "lib"), FIRN_CACHE_DIR=str(work / f"cache_{source.stem}"), FIRN_CACHE_LOG="1")
    env.pop("FIRN_NO_CACHE", None)
    good = source.read_text()
    if flags:
        good = UNSAFE_MARKER.sub("", good)
    (work / name).write_text(good)
    ways, complaints = collections.Counter(), []
    if check(firnc, work, name, env, *flags)[0][0] != 0:
        return ways, complaints
    for step in range(edits):
        mutate = rng.choice(mutations.ALL)
        text = "\n".join(mutate(good.split("\n"), rng))
        (work / name).write_text(text)
        warm, log = check(firnc, work, name, env, *flags)
        cold, _ = check(firnc, work, name, env, "--no-cache", *flags)
        ways[way_of(log)] += 1
        if warm != cold:
            kept = work / f"{source.stem}_{step}.fi"
            kept.write_text(text)
            complaints.append((mutate.__name__, source, text, warm, cold, way_of(log)))
        elif cold[0] == 0 and rng.random() < 0.5:
            good = text
    return ways, complaints


def show(complaint, directory):
    name, source, text, warm, cold, way = complaint
    base = directory / f"{source.stem}_{name}"
    base.with_suffix(".fi").write_text(text)
    print(f"  FAIL  {name} in {source.name} ({way}), kept as {base}.fi")
    print("    warm: " + warm[1].decode(errors="replace")[:600].replace("\n", "\n    "))
    print("    cold: " + cold[1].decode(errors="replace")[:600].replace("\n", "\n    "))


def main():
    args = [a for a in sys.argv[1:] if a != "--warnings"]
    flags = ["--unsafe=warn"] if "--warnings" in sys.argv else []
    firnc = str(Path(args[0]).resolve())
    count, edits, seed = (int(args[i]) if len(args) > i else default
                          for i, default in ((1, 200), (2, 5), (3, 1861)))
    rng = random.Random(seed)
    programs = sorted((ROOT / "tests").glob("*.fi"))
    if flags:
        programs = [p for p in programs if re.search(r"\bunsafe\b|static mut|#\[deprecated", p.read_text())]
    chosen = rng.sample(programs, min(count, len(programs)))
    ways, complaints = collections.Counter(), []
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for entry in (ROOT / "tests").iterdir():
            if entry.is_dir():
                (work / entry.name).symlink_to(entry)
        with ThreadPoolExecutor(JOBS) as pool:
            runs = [pool.submit(edit_program, firnc, work, p, edits, seed + i, flags) for i, p in enumerate(chosen)]
            for run in runs:
                ways.update(run.result()[0])
                complaints += run.result()[1]
    kept = Path(tempfile.mkdtemp(prefix="firn-edits-")) if complaints else None
    for complaint in complaints:
        show(complaint, kept)
    total = sum(ways.values())
    print(f"check edit corpus: {total - len(complaints)} ok, {len(complaints)} failed")
    for way, n in ways.most_common():
        print(f"  {n:6} x {way}")
    return 1 if complaints or not total else 0


if __name__ == "__main__":
    sys.exit(main())
