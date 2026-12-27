#!/usr/bin/env python3
"""Turns the JSON results of run.py into the markdown tables of docs/compare/LANGUAGES.md."""
import json
import os
import sys

# (column title, language, variant)
COLUMNS = (
    ("Firn safe", "firn", "release-safe"),
    ("Firn fast", "firn", "release-fast"),
    ("Rust -O", "rust", "release"),
    ("Rust +ovf", "rust", "release-checked"),
    ("Blood", "blood", "release"),
)
# Like-for-like pairs: Firn release-safe checks overflow, release-fast does not.
RATIOS = (("safe / Rust+ovf", 0, 3), ("fast / Rust", 1, 2))
# Firn (origin/main) rejects these only because it cannot parse contracts at all.
UNSUPPORTED = {("firn", case) for case in ("contract_violation", "contract_violation_literal", "broken_postcondition")}
MODES = ("check", "dev", "release")
STATES = ("cold", "warm", "unchanged")
LANGUAGES = ("firn", "rust", "blood")


def table(header, rows):
    lines = ["| " + " | ".join(header) + " |", "|" + "---|" * len(header)]
    lines += ["| " + " | ".join(row) + " |" for row in rows]
    return "\n".join(lines) + "\n"


def program_table(data, key, scale, fmt):
    rows = []
    programs = next(iter(data.values()))["runtime"]
    for program in programs:
        values = []
        for _, language, variant in COLUMNS:
            entry = data[language]["runtime"][program][variant]
            values.append(None if entry.get(key) is None else entry[key] / scale)
        cells = ["n/m" if value is None else fmt.format(value) for value in values]
        ratios = [f"{values[a] / values[b]:.2f}x" if values[a] and values[b] else "n/m" for _, a, b in RATIOS]
        measured = [(value, COLUMNS[n][0]) for n, value in enumerate(values) if value is not None]
        rows.append([program, *cells, *ratios, min(measured)[1] if measured else "n/m"])
    header = ["program", *(c[0] for c in COLUMNS), *(r[0] for r in RATIOS), "lowest"]
    return table(header, rows)


def output_check(data):
    wrong = []
    for program, reference in data["rust"]["runtime"].items():
        expected = reference["release"].get("output")
        for title, language, variant in COLUMNS:
            entry = data[language]["runtime"][program][variant]
            if entry.get("output") != expected or entry.get("code") != 0:
                wrong.append(f"{program} ({title}): {entry.get('output') or entry.get('error')}")
    return "All outputs identical.\n" if not wrong else "MISMATCH: " + "; ".join(wrong) + "\n"


def compile_table(data, key, scale, fmt, states):
    rows = []
    for mode in MODES:
        for state in states:
            values = []
            for language in LANGUAGES:
                entry = data[language]["compile"][mode]
                values.append(None if "error" in entry else entry[state][key] / scale)
            best = min((v, LANGUAGES[n]) for n, v in enumerate(values) if v is not None)
            factor = f"{values[0] / min(values[1:]):.2f}x" if values[0] else "n/m"
            cells = ["n/m" if v is None else fmt.format(v) for v in values]
            rows.append([mode, state, *cells, best[1], factor])
    return table(["command", "state", *LANGUAGES, "lowest", "Firn / best other"], rows)


def safety_table(data):
    rows = []
    for case in data["firn"]["safety"]:
        cells = []
        for _, language, variant in COLUMNS:
            entry = data[language]["safety"].get(case, {}).get(variant)
            verdict = "n/a" if entry is None else entry["verdict"]
            if (language, case) in UNSUPPORTED and verdict == "build":
                verdict = "not supported"
            cells.append(verdict + (" (warned)" if entry and "warning" in entry else ""))
        rows.append([case, *cells])
    return table(["faulty program", *(c[0] for c in COLUMNS)], rows)


def main():
    directory = sys.argv[1]
    data = {}
    for language in LANGUAGES:
        with open(os.path.join(directory, f"{language}.json")) as handle:
            data[language] = json.load(handle)
    for language, result in data.items():
        print(f"{language}: {result['version']} | load {result['load_start'][0]:.0f} -> {result['load_end'][0]:.0f}"
              f" | generated project {result['compile']['lines']} lines")
    print("\n### Instructions (millions, callgrind)\n" + program_table(data, "instructions", 1e6, "{:.2f}"))
    print("### Wall time (ms, median of 7)\n" + program_table(data, "wall", 1e-3, "{:.1f}"))
    print("### Binary size (KB, unstripped)\n" + program_table(data, "bytes", 1024, "{:.1f}"))
    print("### Binary size (KB, stripped)\n" + program_table(data, "stripped_bytes", 1024, "{:.1f}"))
    print(output_check(data))
    print("### Compile wall time (s)\n" + compile_table(data, "wall", 1, "{:.2f}", STATES))
    print("### Compile CPU time (s)\n" + compile_table(data, "cpu", 1, "{:.2f}", STATES))
    print("### Compiler peak memory (MB)\n" + compile_table(data, "rss_kb", 1024, "{:.0f}", ("cold", "warm")))
    print("### Safety\n" + safety_table(data))


if __name__ == "__main__":
    main()
