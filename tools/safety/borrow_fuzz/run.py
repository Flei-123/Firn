#!/usr/bin/env python3
"""Compile generated programs with firnc0 (and firnc1) and run every accepted one on the poisoning heap.

`rt.heap_debug_enable` maps freed blocks PROT_NONE, so any access to freed
memory is a fault. A program the compiler accepts must exit 0.
"""

import argparse
import os
import subprocess
import sys
import tempfile
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

from gen import Program

BORROW_WORDS = ("used after", "could grow", "was freed", "was moved", "left its scope", "moved value",
                "use of moved", "while the loop", "walks", "borrow", "view", "reference", "after it was")


def first_error(text):
    lines = [line for line in text.splitlines() if line.startswith("error")]
    return lines[0] if lines else text.strip()[:200]


def judge(compiler, args, source, work, tag):
    """("ok" | "crash" | "rejected" | "builderror", detail)"""
    exe = os.path.join(work, tag)
    env = dict(os.environ, FIRNLIB=args.lib)
    build = subprocess.run([compiler, *args.flags, source, "-o", exe], env=env, capture_output=True, text=True, timeout=600)
    if build.returncode != 0:
        error = first_error(build.stderr + build.stdout)
        known = any(word in error for word in BORROW_WORDS)
        return ("rejected" if known else "builderror"), error
    try:
        ran = subprocess.run([exe], capture_output=True, text=True, timeout=60, cwd=work)
    except subprocess.TimeoutExpired:
        return "crash", "timeout"
    if ran.returncode != 0:
        return "crash", f"exit {ran.returncode} {ran.stderr.strip()[:120]}"
    return "ok", ""


def run_seed(args, seed):
    text = Program(seed).text()
    with tempfile.TemporaryDirectory(prefix="borrowfuzz.") as work:
        source = os.path.join(work, "p.fi")
        with open(source, "w") as out:
            out.write(text)
        results = {name: judge(path, args, source, work, name) for name, path in args.compilers}
    return seed, text, results


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--firnc", required=True)
    ap.add_argument("--firnc1")
    ap.add_argument("--lib", required=True)
    ap.add_argument("--count", type=int, default=10000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--out", required=True)
    ap.add_argument("--emit", type=int)
    ap.add_argument("--flags", nargs="*", default=[], help="extra compiler flags, e.g. --flags=--borrow=off")
    args = ap.parse_args()
    if args.emit is not None:
        sys.stdout.write(Program(args.emit).text())
        return 0
    args.compilers = [("firnc0", args.firnc)] + ([("firnc1", args.firnc1)] if args.firnc1 else [])
    os.makedirs(args.out, exist_ok=True)
    counts = Counter()
    errors = Counter()
    findings = 0
    with ThreadPoolExecutor(args.jobs) as pool:
        for seed, text, results in pool.map(lambda s: run_seed(args, s), range(args.seed, args.seed + args.count)):
            for name, (kind, detail) in results.items():
                counts[f"{name} {kind}"] += 1
                if kind == "rejected":
                    errors[name + " " + detail.split("'")[0]] += 1
            kinds = {name: kind for name, (kind, _) in results.items()}
            bad = [n for n, k in kinds.items() if k in ("crash", "builderror")]
            split = len({k == "rejected" for k in kinds.values()}) > 1
            if bad or split:
                label = kinds[bad[0]] if bad else "mismatch"
                findings += label == "crash"
                with open(os.path.join(args.out, f"{label}_{seed}.fi"), "w") as out:
                    out.write(text)
                print(f"seed {seed} {label}: " + " | ".join(f"{n} {k} {d}" for n, (k, d) in results.items()), flush=True)
    for message, n in errors.most_common(12):
        print(f"  {n:6d} {message}")
    print(f"borrow_fuzz: {args.count} programs, " + ", ".join(f"{k} {v}" for k, v in sorted(counts.items())), flush=True)
    print(f"borrow_fuzz: {findings} accepted programs touched bad memory", flush=True)
    return 1 if any(k.endswith(("crash", "builderror")) for k in counts) else 0


if __name__ == "__main__":
    sys.exit(main())
