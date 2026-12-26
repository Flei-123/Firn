#!/usr/bin/env python3
"""Differential test of the contract prover: what it proves must hold when run.

Every generated callee repeats its own `requires` as an ordinary branch and
exits 77 when that branch sees it false. A proven call carries no check, so a
wrong proof is the only way to reach the exit.

Usage: fuzz.py <firnc> <workdir> [programs]
"""
import random
import re
import subprocess
import sys

FALSE_PROOF = 77
CHECK_FIRED = 101
NAMES = ["a", "b", "c"]


def term(rng):
    pick = rng.random()
    if pick < 0.3:
        return str(rng.randrange(0, 12))
    name = rng.choice(NAMES)
    if pick < 0.7:
        return name
    return f"({name} {rng.choice(['+', '*', '+%'])} {rng.randrange(1, 4)})"


def comparison(rng):
    # A parameter on the left: constant-only conditions would reject everything.
    return f"{rng.choice(NAMES)} {rng.choice(['<', '<=', '<', '<=', '>=', '!='])} {term(rng)}"


def condition(rng):
    if rng.random() < 0.25:
        return f"{comparison(rng)} {rng.choice(['&&', '||'])} {comparison(rng)}"
    return comparison(rng)


def call(rng, callees):
    """A call, often behind a test of the callee's own condition on the arguments,
    sometimes with a write in between that must kill what the test showed."""
    name, cond = rng.choice(list(callees.items()))
    args = [rng.choice(NAMES) for _ in NAMES]
    made = f"r = r +% {name}({', '.join(args)})"
    if rng.random() < 0.08:
        return made
    actual = dict(zip(NAMES, args))
    cond = re.sub(r"\b[abc]\b", lambda m: actual[m.group()], cond)
    spoil = f"{rng.choice(args)} += {rng.randrange(1, 3)}\n" if rng.random() < 0.3 else ""
    return f"if {cond} {{\n{spoil}{made}\n}}"


def statement(rng, callees, depth):
    pick = rng.random()
    if pick < 0.35:
        return call(rng, callees)
    if pick < 0.5:
        return f"{rng.choice(NAMES)} {rng.choice(['=', '+='])} {term(rng)} % 9"
    if depth >= 2:
        return "r = r +% 1"
    body = block(rng, callees, depth + 1)
    if pick < 0.75:
        other = f" else {block(rng, callees, depth + 1)}" if rng.random() < 0.4 else ""
        return f"if {condition(rng)} {body}{other}"
    if pick < 0.9:
        return f"for k{depth} in 0..{rng.randrange(1, 5)} {body}"
    name = rng.choice(NAMES)
    return f"while {name} < {rng.randrange(1, 9)} {{ {body[1:-1]}\n {name} += 1 }}"


def block(rng, callees, depth):
    return "{\n" + "\n".join(statement(rng, callees, depth) for _ in range(rng.randrange(1, 4))) + "\n}"


def program(rng):
    params = ", ".join(f"{n}: u32" for n in NAMES)
    out = ["import std.rt", ""]
    callees = {f"f{i}": condition(rng) for i in range(3)}
    for name, cond in callees.items():
        out.append(
            f"fn {name}({params}) -> u32\n    requires {cond}\n{{\n"
            f"    if !({cond}) {{ unsafe {{ rt.finish({FALSE_PROOF}) }} }}\n    return a\n}}\n"
        )
    for i in range(4):
        start = "\n".join(f"var {n}: u32 = x{n}" for n in NAMES)
        args = ", ".join(f"x{n}: u32" for n in NAMES)
        out.append(f"fn g{i}({args}) -> u32 {{\n{start}\nvar r: u32 = 0\n{block(rng, callees, 0)[1:-1]}\nreturn r\n}}\n")
    calls = "\n".join(
        f"    r = r +% g{i}({rng.randrange(0, 9)}, {rng.randrange(0, 9)}, {rng.randrange(0, 9)})" for i in range(4)
    )
    out.append(f"fn main() -> i32 {{\n    var r: u32 = 0\n{calls}\n    return (r & 1) as i32\n}}\n")
    return "\n".join(out)


def main():
    firnc, work, count = sys.argv[1], sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 200
    stats = {"ran": 0, "stopped": 0, "rejected": 0, "looped": 0, "failed": 0}
    for seed in range(count):
        source, binary = f"{work}/f{seed}.fi", f"{work}/f{seed}"
        with open(source, "w") as fh:
            fh.write(program(random.Random(seed)))
        built = subprocess.run([firnc, source, "-o", binary], capture_output=True, text=True, timeout=120)
        if built.returncode != 0:
            # A call that is provably wrong is a legitimate rejection.
            if "this call breaks" in built.stderr:
                stats["rejected"] += 1
                continue
            print(f"seed {seed}: build failed\n{built.stderr[:600]}")
            stats["failed"] += 1
            continue
        try:
            code = subprocess.run([binary], capture_output=True, timeout=5).returncode
        except subprocess.TimeoutExpired:
            # A generated `while` may never end; that says nothing about proofs.
            stats["looped"] += 1
            continue
        if code == FALSE_PROOF:
            print(f"seed {seed}: proven condition is false at run time: {source}")
            stats["failed"] += 1
        stats["stopped" if code == CHECK_FIRED else "ran"] += 1
    print(f"contracts fuzz: {count} programs, {stats}")
    return 1 if stats["failed"] else 0


if __name__ == "__main__":
    sys.exit(main())
