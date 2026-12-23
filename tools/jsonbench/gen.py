#!/usr/bin/env python3
"""tools/jsonbench/gen.py -- deterministic corpora for the std.json speed measurement.

    gen.py <outdir> [scale]

Writes (scale 1.0 = the sizes below, linear in the scale):
  mixed.json   ~17.8 MB  API-style records: strings with escapes and non-ASCII,
                         integers, 6..17 digit floats, booleans, nulls, nesting
  floats.json  ~ 8.0 MB  GeoJSON-like arrays of [lon, lat] with 15..17 digit floats
  ints.json    ~ 8.0 MB  arrays of integers and small objects
  strings.json ~ 8.0 MB  string heavy (escapes, \\u pairs, UTF-8)
  pretty.json  ~ 8.0 MB  the mixed shape with indent=2 (whitespace heavy)
  floats100k.json        100000 doubles of every magnitude (writer measurement)
"""
import json
import os
import random
import struct
import sys

WORDS = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel",
         "india", "juliet", "kilo", "lima", "mike", "november", "oscar", "papa"]
NOTES = ["plain text", "line\nbreak and \"quotes\"", "tab\there", "café crème",
         "日本語のテキスト", "emoji \U0001F600 pair",
         "back\\slash", "a longer sentence that goes on for a while to look like a real description field",
         "control \u0001 char", "slash / and ü"]  # english: ok


def rand_float(rnd):
    kind = rnd.randrange(4)
    if kind == 0:
        return rnd.random()
    if kind == 1:
        return round(rnd.uniform(-1000, 1000), rnd.randrange(1, 7))
    if kind == 2:
        return rnd.uniform(-180, 180)
    return rnd.random() * 10 ** rnd.randrange(-8, 9)


def record(rnd, i):
    return {
        "id": i,
        "name": "item-%06d" % i,
        "tags": [rnd.choice(WORDS) for _ in range(rnd.randrange(0, 5))],
        "geo": {"lat": rnd.uniform(-90, 90), "lng": rnd.uniform(-180, 180)},
        "score": rand_float(rnd),
        "count": rnd.randrange(-100000, 100000),
        "big": rnd.randrange(0, 2 ** 40),
        "active": bool(rnd.randrange(2)),
        "parent": None if rnd.randrange(3) else rnd.randrange(i + 1),
        "note": rnd.choice(NOTES),
        "history": [rnd.randrange(0, 1000) for _ in range(rnd.randrange(0, 8))],
        "values": [rand_float(rnd) for _ in range(rnd.randrange(0, 5))],
    }


def write_array(path, make, target, indent=None, ensure_ascii=False):
    rnd = random.Random(20261129)
    parts = ["["]
    size = 1
    i = 0
    sep = ",\n" if indent else ","
    while size < target:
        text = json.dumps(make(rnd, i), indent=indent, ensure_ascii=ensure_ascii,
                          separators=(",", ": ") if indent else (",", ":"))
        piece = (sep if i else "") + text
        parts.append(piece)
        size += len(piece.encode())
        i += 1
    parts.append("]")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("".join(parts))


def floats_item(rnd, i):
    ring = []
    for _ in range(rnd.randrange(20, 60)):
        ring.append([round(rnd.uniform(-180, 180), 15), round(rnd.uniform(-90, 90), 15)])
    return {"type": "Feature", "id": i, "coordinates": [ring]}


def ints_item(rnd, i):
    return {"id": i, "a": rnd.randrange(0, 10 ** 9), "b": [rnd.randrange(-10 ** 6, 10 ** 6) for _ in range(rnd.randrange(8, 40))],
            "c": {"x": rnd.randrange(0, 2 ** 31), "y": rnd.randrange(0, 2 ** 31), "z": rnd.randrange(0, 100)}}


def strings_item(rnd, i):
    return {"id": i, "text": " ".join(rnd.choice(WORDS) for _ in range(rnd.randrange(5, 40))),
            "esc": rnd.choice(NOTES) * rnd.randrange(1, 4), "user": {"name": "user%d" % (i % 997), "lang": rnd.choice(["en", "de", "ja"])},
            "hashtags": [rnd.choice(WORDS) for _ in range(rnd.randrange(0, 6))]}


def doubles_100k(path):
    rnd = random.Random(7)
    out = []
    for i in range(100000):
        kind = i % 4
        if kind == 0:
            v = rnd.random()
        elif kind == 1:
            v = round(rnd.uniform(-1e6, 1e6), rnd.randrange(0, 9))
        elif kind == 2:
            while True:
                v = struct.unpack("<d", struct.pack("<Q", rnd.getrandbits(64)))[0]
                if v == v and abs(v) != float("inf"):
                    break
        else:
            v = float(rnd.randrange(-10 ** 12, 10 ** 12)) * 10.0 ** rnd.randrange(-20, 20)
        out.append(v)
    with open(path, "w") as fh:
        json.dump(out, fh, separators=(",", ":"))


def main():
    out = sys.argv[1]
    scale = float(sys.argv[2]) if len(sys.argv) > 2 else 1.0
    os.makedirs(out, exist_ok=True)
    mb = int(1024 * 1024 * scale)
    write_array(os.path.join(out, "mixed.json"), record, int(17.8e6 * scale))
    write_array(os.path.join(out, "floats.json"), floats_item, 8 * mb)
    write_array(os.path.join(out, "ints.json"), ints_item, 8 * mb)
    write_array(os.path.join(out, "strings.json"), strings_item, 8 * mb, ensure_ascii=True)
    write_array(os.path.join(out, "pretty.json"), record, 8 * mb, indent=2)
    doubles_100k(os.path.join(out, "floats100k.json"))
    for name in sorted(os.listdir(out)):
        print("%-16s %9d bytes" % (name, os.path.getsize(os.path.join(out, name))))


if __name__ == "__main__":
    main()
