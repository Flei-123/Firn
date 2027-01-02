#!/usr/bin/env python3
"""Prints `<kind> <age>` for every dropped item and experience orb in the entity file below a firnmc-server directory."""
import pathlib
import struct
import sys

# Layout of lib/mc/server/ent: the name is the first word of a record, word 13 packs (age + bias) above the second value.
FILE_NAME = "firn_entities.bin"
NAMES = ("item", "xp_orb")
AGE_WORD = 13
BIAS = 2 ** 31


def main():
    files = list(pathlib.Path(sys.argv[1]).rglob(FILE_NAME))
    if not files:
        sys.exit("no entity file")
    for path in files:
        data = path.read_bytes()
        words = struct.unpack("<%dQ" % (len(data) // 8), data[: len(data) // 8 * 8])
        for name in NAMES:
            tag = struct.unpack("<Q", name.encode().ljust(8, b"\0"))[0]
            for at, word in enumerate(words):
                if word == tag and at + AGE_WORD < len(words):
                    print(name, (words[at + AGE_WORD] >> 32) - BIAS)


if __name__ == "__main__":
    main()
