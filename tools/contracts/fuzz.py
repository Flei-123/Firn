#!/usr/bin/env python3
"""Differential test of the contract provers: what they prove must hold when run.

Every generated callee repeats its own `requires` as an ordinary branch and
exits 77 when that branch sees it false. A proven call carries no check, so a
wrong proof is the only way to reach the exit. Each program is built by both
compilers, normally and with FIRN_CONTRACT_KEEP_CHECKS=1 (every check stays):
  - both compilers accept or reject it alike and behave alike,
  - dropping the proven checks never changes the behaviour.

Usage: fuzz.py <firnc0> <firnc1> <workdir> [programs]
"""
import os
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


def vector_functions(rng):
    """Loops and guards around a vector: index proofs, `ensures`, method
    contracts and a `match` with an early return."""
    out = [
        "enum Way { Left, Right }",
        "struct Box { n: u32 }",
        "impl Box { fn get(*self, k: u32) -> u32 requires k < 4 { return self.n +% k } }",
        "fn at(v: &Vec[u32], i: usize) -> u32 requires i < v.len() { return v[i] }",
    ]
    for i in range(3):
        start = rng.randrange(0, 3)
        step = rng.randrange(1, 3)
        guard = rng.choice(["i < v.len()", "i < v.len()", "i < v.len()", "i <= v.len()", "i + 1 < v.len()", "i < 4"])
        access = rng.choice(["v[i]", "at(&v, i)", "v[i + 1]", "b.get(i as u32)", "v[i % 3]"])
        spoil = rng.choice(["", "", "", "", "v.pop()\n", "i += 2\n", "if i > 1 { v.clear() }\n"])
        limit = rng.randrange(3, 9)
        # mostly within the limit, so that most programs run to their end
        early = rng.randrange(0, limit + 1)
        out.append(
            f"fn m{i}(w: Way, x: u32) -> u32 ensures result < {limit} {{\n"
            f"    match w {{ Way::Left => {{ return {early} }} Way::Right => {{}} }}\n"
            f"    if x < {limit} {{ return x }}\n    return 0\n}}\n"
            f"fn h{i}(x: u32) -> u32 {{\n    var v = Vec[u32].new()\n"
            f"    for k in 0..(x % 5) {{ v.push(k) }}\n    let b = Box {{ n: x }}\n"
            f"    var r: u32 = m{i}({rng.choice(['Way::Left', 'Way::Right'])}, x)\n"
            f"    var i: usize = {start}\n    while {guard} && i < 9 {{\n"
            f"        {spoil}r = r +% {access}\n        i += {step}\n    }}\n    return r\n}}\n"
        )
    return "\n".join(out)


def program(rng):
    params = ", ".join(f"{n}: u32" for n in NAMES)
    out = ["import std.rt", "import std.vec", ""]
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
    out.append(vector_functions(rng))
    calls = "\n".join(
        f"    r = r +% g{i}({rng.randrange(0, 9)}, {rng.randrange(0, 9)}, {rng.randrange(0, 9)})" for i in range(4)
    )
    calls += "\n" + "\n".join(f"    r = r +% h{i}({rng.randrange(0, 9)})" for i in range(3))
    out.append(f"fn main() -> i32 {{\n    var r: u32 = 0\n{calls}\n    return (r & 1) as i32\n}}\n")
    return "\n".join(out)


def build(firnc, source, binary, keep):
    env = dict(os.environ)
    env.pop("FIRN_CONTRACT_KEEP_CHECKS", None)
    if keep:
        env["FIRN_CONTRACT_KEEP_CHECKS"] = "1"
    return subprocess.run([firnc, "--no-cache", source, "-o", binary], capture_output=True, text=True,
                          timeout=120, env=env)


def behaviour(firnc, source, binary, keep):
    """("rejected", ..), ("looped",) or (exit code, first panic line)."""
    built = build(firnc, source, binary, keep)
    if built.returncode != 0:
        # A call that is provably wrong is a legitimate rejection.
        if "this call breaks" in built.stderr:
            return ("rejected",)
        return ("build failed", built.stderr[:600])
    try:
        ran = subprocess.run([binary], capture_output=True, timeout=5)
    except subprocess.TimeoutExpired:
        # A generated `while` may never end; that says nothing about proofs.
        return ("looped",)
    return (ran.returncode, ran.stderr.split(b"\n")[0])


def check(compilers, source, work, seed):
    """The outcome of one program and what is wrong with it, if anything."""
    seen = {}
    for index, firnc in enumerate(compilers):
        for keep in (False, True):
            seen[index, keep] = behaviour(firnc, source, f"{work}/f{seed}.{index}{int(keep)}", keep)
    first = seen[0, False]
    if any(result[0] == "build failed" for result in seen.values()):
        return first, f"build failed: {seen}"
    if any(result[0] == FALSE_PROOF for result in seen.values()):
        return first, "a proven condition is false at run time"
    for index in range(len(compilers)):
        if seen[index, False] != seen[index, True]:
            return first, f"firnc{index}: dropping proven checks changes the run: {seen[index, False]} != {seen[index, True]}"
    if first != seen[1, False]:
        return first, f"the compilers disagree: {first} != {seen[1, False]}"
    return first, None


def main():
    compilers, work = sys.argv[1:3], sys.argv[3]
    count = int(sys.argv[4]) if len(sys.argv) > 4 else 200
    stats = {"ran": 0, "stopped": 0, "rejected": 0, "looped": 0, "failed": 0}
    for seed in range(count):
        source = f"{work}/f{seed}.fi"
        with open(source, "w") as fh:
            fh.write(program(random.Random(seed)))
        result, problem = check(compilers, source, work, seed)
        if problem:
            print(f"seed {seed}: {problem}: {source}")
            stats["failed"] += 1
        elif result[0] in ("rejected", "looped"):
            stats[result[0]] += 1
        else:
            stats["stopped" if result[0] == CHECK_FIRED else "ran"] += 1
    print(f"contracts fuzz: {count} programs, {stats}")
    return 1 if stats["failed"] else 0


if __name__ == "__main__":
    sys.exit(main())
