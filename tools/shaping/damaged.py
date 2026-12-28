#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Damaged layout tables must not crash the shaper: damaged.py <runshape binary>."""
import os
import random
import struct
import subprocess
import sys
import tempfile

from syllabic_cases import FREESERIF, cases

ROUNDS = 25
FLIPS = 200
LAYOUT_TABLES = (b"GSUB", b"GPOS", b"GDEF")
# 0 = shaped, 3 = font rejected
ALLOWED_EXITS = (0, 3)


def layout_ranges(data):
    count = struct.unpack(">H", data[4:6])[0]
    for i in range(count):
        tag, _, off, length = struct.unpack(">4sIII", data[12 + i * 16:28 + i * 16])
        if tag in LAYOUT_TABLES:
            yield off, length


def one_word_per_font_and_script():
    seen = {}
    for path, script, _, word in cases():
        if os.path.exists(path):
            seen.setdefault((path, script), []).append(word)
    return [(path, script, "".join(words)[:100]) for (path, script), words in seen.items()]


def main():
    binary, failed, runs = sys.argv[1], 0, 0
    rng = random.Random(1)
    with tempfile.TemporaryDirectory() as folder:
        broken = os.path.join(folder, "broken.ttf")
        for path, script, text in one_word_per_font_and_script():
            original = open(path, "rb").read()
            ranges = list(layout_ranges(original))
            # FreeSerif is large; fewer rounds keep the gate short
            for _ in range(ROUNDS // 5 if path == FREESERIF else ROUNDS):
                data = bytearray(original)
                for _ in range(FLIPS):
                    off, length = rng.choice(ranges)
                    data[off + rng.randrange(length)] = rng.randrange(256)
                with open(broken, "wb") as out:
                    out.write(data)
                args = [binary, broken, script, "0"] + ["%x" % ord(c) for c in text]
                code = subprocess.run(args, capture_output=True, timeout=60).returncode
                runs += 1
                if code not in ALLOWED_EXITS:
                    failed += 1
                    print("CRASH", code, script, path)
    print("damaged fonts: %d runs, %d crashed" % (runs, failed))
    return 1 if failed or not runs else 0


if __name__ == "__main__":
    sys.exit(main())
