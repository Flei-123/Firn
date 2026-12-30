# SPDX-License-Identifier: MPL-2.0
"""Reads the JSON report of `firnc --test`; see run.sh.

report.py <report> status <case>   pass, fail or missing
report.py <report> input <case>    the shrunk input of a failed property
report.py <report> reason <case>   the whole reason line
report.py <report> replay <case>   NAME:CHOICES of the printed replay command
"""
import json
import sys


def shrunk_input(reason):
    text = reason.removeprefix("property failed: ")
    for separator in (" | seed ", " | replay: "):
        text = text.split(separator)[0]
    return text


def replay_key(reason):
    return reason.split("--test-replay=", 1)[1].split(" | ", 1)[0]


def main(path, what, name):
    with open(path) as handle:
        cases = {case["name"]: case for case in json.load(handle)["cases"]}
    case = cases.get(name)
    if case is None:
        print("missing")
        return
    reason = case.get("reason", "")
    readers = {
        "status": lambda: case["status"],
        "reason": lambda: reason,
        "input": lambda: shrunk_input(reason),
        "replay": lambda: replay_key(reason),
    }
    print(readers[what]())


if __name__ == "__main__":
    main(*sys.argv[1:4])
