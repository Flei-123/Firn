#!/usr/bin/env python3
"""Runs the comparison: every language in its own throw-away container without network."""
import argparse
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
IMAGE = "firn-language-compare:local"
NOBODY = "65534:65534"


def sandbox(language, toolchain, phases, output):
    # Only the suite and this language's compiler are visible; foreign code gets nothing else.
    command = [
        "docker", "run", "--rm", "--network", "none", "--user", NOBODY, "--cap-drop", "ALL",
        "--security-opt", "no-new-privileges", "--read-only", "--pids-limit", "2048", "--memory", "24g",
        "--tmpfs", "/tmp:exec,size=12g", "-v", f"{HERE}:/suite:ro", "-v", f"{toolchain}:/tc/{language}:ro",
        IMAGE, "python3", "-B", "/suite/harness/measure.py", language, phases,
    ]
    with open(output, "w") as handle:
        subprocess.run(command, stdout=handle, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--firn", help="directory with bin/firnc and lib/")
    parser.add_argument("--rust", help="rustc sysroot (contains bin/cargo)")
    parser.add_argument("--blood", help="unpacked Blood release")
    parser.add_argument("--phases", default="runtime,safety,compile")
    parser.add_argument("--out", required=True, help="directory for the JSON results")
    args = parser.parse_args()
    toolchains = {name: getattr(args, name) for name in ("firn", "rust", "blood") if getattr(args, name)}
    if not toolchains:
        sys.exit("error: give at least one of --firn, --rust, --blood")
    subprocess.run(["docker", "build", "-q", "-t", IMAGE, "-f", os.path.join(HERE, "Dockerfile"), HERE], check=True)
    os.makedirs(args.out, exist_ok=True)
    for name, path in toolchains.items():
        sandbox(name, os.path.abspath(path), args.phases, os.path.join(args.out, f"{name}.json"))


if __name__ == "__main__":
    main()
