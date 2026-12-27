"""Run-time cost of the benchmark programs: instructions, wall time, memory, binary size."""
import os
import random
import re
import statistics
import subprocess
import tempfile

from proc import measure

PROGRAMS = ("hello", "vecsum", "sort", "hashtable", "textscan", "matmul", "recursion", "fileread", "jsonscan")
WALL_RUNS = 7


def _write_input(directory):
    rng = random.Random(1)
    with open(os.path.join(directory, "data.txt"), "w") as handle:
        handle.writelines(f"{rng.randrange(10**6)}\n" for _ in range(200000))


def _instructions(binary, cwd, env):
    run = measure(["valgrind", "--tool=callgrind", "--callgrind-out-file=/dev/null", binary], cwd, env, timeout=900)
    found = re.search(r"Collected\s*:\s*(\d+)", run["stderr"])
    return int(found.group(1)) if found and run["code"] == 0 else None


def _sizes(binary):
    stripped = binary + ".stripped"
    subprocess.run(["strip", "-o", stripped, binary], check=True)
    libraries = subprocess.run(["ldd", binary], capture_output=True, text=True).stdout
    return {
        "bytes": os.path.getsize(binary),
        "stripped_bytes": os.path.getsize(stripped),
        "dynamic_libs": len([line for line in libraries.splitlines() if "=>" in line]),
    }


def _one_variant(language, variant, directory, env):
    binary = os.path.join(directory, f"out-{variant}")
    build = measure(language.build_command(variant, binary), directory, env)
    if build["code"] != 0:
        return {"error": (build["stderr"] or build["stdout"])[:600]}
    runs = [measure([binary], directory, env) for _ in range(WALL_RUNS)]
    result = {
        "output": runs[0]["stdout"].strip(),
        "code": runs[0]["code"],
        "wall": statistics.median(r["wall"] for r in runs),
        "wall_min": min(r["wall"] for r in runs),
        "rss_kb": runs[0]["rss_kb"],
        "instructions": _instructions(binary, directory, env),
    }
    result.update(_sizes(binary))
    return result


def run(language, suite):
    results = {}
    for program in PROGRAMS:
        with tempfile.TemporaryDirectory() as root:
            directory = os.path.join(root, program)
            language.prepare(os.path.join(suite, "programs", program), directory)
            _write_input(directory)
            env = language.environment(root)
            results[program] = {v: _one_variant(language, v, directory, env) for v in language.variants}
    return results
