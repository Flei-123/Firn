#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""List tests that print "FAIL" but always exit 0: the runner would call them green."""
import glob
import re
import sys

PRINTS_FAIL = re.compile(r'print(?:_line|ln)?\("FAIL')
RETURN = re.compile(r"\breturn ([^\n}]+)")
OTHER_WAY_OUT = re.compile(r"\b(?:finish|exit)\(|panic")
HEADER_BYTES = 400


def never_fails(source):
    if not PRINTS_FAIL.search(source) or "expect_out:" in source[:HEADER_BYTES]:
        return False
    main = source[source.rfind("fn main"):]
    return not OTHER_WAY_OUT.search(source) and all(value.strip() == "0" for value in RETURN.findall(main))


def main():
    silent = []
    for path in sorted(glob.glob("tests/*.fi")):
        with open(path, encoding="utf-8", errors="replace") as handle:
            if never_fails(handle.read()):
                silent.append(path)
    for path in silent:
        print(f"HYGIENE: {path} prints FAIL but always exits 0: return 1 when a check failed")
    sys.exit(bool(silent))


if __name__ == "__main__":
    main()
