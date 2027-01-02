#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Runs the DLL host programs of the kit built by winkit.sh; exit 0 when all pass."""
import os
import platform
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
TIMEOUT_SECONDS = 300


def run_case(exe, dll, args, marker):
    command = [os.path.join(HERE, exe), dll] + args.split()
    try:
        done = subprocess.run(command, cwd=HERE, capture_output=True, text=True,
                              errors="replace", timeout=TIMEOUT_SECONDS)
    except (OSError, subprocess.TimeoutExpired) as failure:
        return False, str(failure)
    output = done.stdout + done.stderr
    return done.returncode == 0 and marker in output, "exit %d\n%s" % (done.returncode, output[-1500:])


def main():
    print(platform.platform())
    with open(os.path.join(HERE, "cases.txt"), encoding="ascii") as listing:
        cases = [line.rstrip("\n").split("|") for line in listing]
    failed = 0
    for case in cases:
        passed, output = run_case(*case)
        print("%s %s" % ("ok  " if passed else "FAIL", case[1]))
        if not passed:
            failed += 1
            print(output)
    print("%d of %d passed" % (len(cases) - failed, len(cases)))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
