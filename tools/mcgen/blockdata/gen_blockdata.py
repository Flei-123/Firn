#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""gen_blockdata.py -- BlockDump output of one game version -> lib/mc/vNNN/mc_bdata_vNNN.fi.

usage: gen_blockdata.py <dump.txt> <tags dir of the game> <protocol> <out.fi> [mc_bfamily.fi]

Blob (numbers as in gen_registry.py: u28 in 4 octets of 7 bits):
  "FBD2" nstates nrecords nruns nshapes nboxes nblocks nitems
  records  x8: flags fluid shape push light_emission light_block outline_shape support
  runs     x2: count record                    (state ids ascending)
  shapes   x2: first_box box_count
  boxes    x6 octets: (coordinate * 32) + 16   (every collision shape sits on a 1/32 grid)
  blocks   x16: hardness, blast resistance, friction, speed, jump factor (all * 10000; NONE = unbreakable), family,
                tags low, tags high, fire ignite odds, fire burn odds, then block + 1 of: stripped, next copper stage, waxed,
                shovel path, potted, then the note block instrument it sounds
  items    x4: placed block + 1, wall block + 1, item kind, compost chance * 10000
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, ".."))
from families import BLOCK_CLASSES, ITEM_CLASSES, ITEM_KINDS, TAG_RENAMES, TAGS, family_name
from gen_registry import lit_string, num

NONE = 0xFFFFFFF
GRID = 32
BIAS = 16
SHAPE = 2


def scaled(text):
    v = float(text)
    return NONE if v < 0 else min(round(v * 10000), NONE - 1)


def family_of(chain):
    for name in chain.split(":"):
        if name in BLOCK_CLASSES:
            return BLOCK_CLASSES.index(name) + 1
    return 0


def item_row(p):
    kind = next((ITEM_CLASSES[c] for c in p[4].split(":") if c in ITEM_CLASSES), "PLAIN")
    chance = float(p[5])
    return [int(p[2]), int(p[3]), ITEM_KINDS.index(kind), 0 if chance < 0 else round(chance * 10000)]


def load_tag(folder, name, seen=()):
    """Entries of a block tag with the tags it includes."""
    with open(os.path.join(folder, name + ".json")) as fh:
        values = json.load(fh)["values"]
    out = set()
    for value in values:
        entry = value if isinstance(value, str) else value["id"]
        ident = entry.split(":")[-1]
        if not entry.startswith("#"):
            out.add(ident)
        elif ident not in seen:
            out |= load_tag(folder, ident, seen + (name,))
    return out


def tag_words(folder, names):
    words = [[0, 0] for _ in names]
    for bit, tag in enumerate(TAGS):
        if not os.path.exists(os.path.join(folder, tag + ".json")):
            tag = TAG_RENAMES[tag]
        members = load_tag(folder, tag)
        for i, name in enumerate(names):
            if name in members:
                words[i][bit // 28] |= 1 << (bit % 28)
    return words


def parse(path):
    blocks, states, shapes, items, names = [], {}, {}, [], []
    for line in open(path):
        p = line.rstrip("\n").split(" ")
        if p[0] == "B":
            names.append(p[1])
            blocks.append([scaled(v) for v in p[2:7]] + [family_of(p[7])] + [int(v) for v in p[8:16]])
        elif p[0] == "I":
            assert int(p[1]) == len(items), "item ids are not dense"
            items.append(item_row(p))
        elif p[0] == "S":
            states[int(p[1])] = tuple(int(v) for v in p[2:10])
        elif p[0] == "V":
            shapes[int(p[1])] = [[float(c) for c in b.split(",")] for b in p[2].split(";") if b]
    assert sorted(states) == list(range(len(states))), "state ids are not dense"
    return blocks, names, items, [states[i] for i in range(len(states))], [shapes[i] for i in range(len(shapes))]


def runs_of(ids):
    out = []
    for i in ids:
        if out and out[-1][1] == i:
            out[-1][0] += 1
        else:
            out.append([1, i])
    return out


def grid(v):
    return round(v * GRID) + BIAS


def check_exact(states, shapes):
    """Only outlines may be rounded (the lectern's is); collision shapes decide where fluids and entities pass."""
    for i in {s[SHAPE] for s in states}:
        for v in (c for box in shapes[i] for c in box):
            assert abs(v * GRID - round(v * GRID)) < 1e-9, (i, v)


def build(blocks, items, states, shapes):
    check_exact(states, shapes)
    records = sorted(set(states))
    index = {r: i for i, r in enumerate(records)}
    runs = runs_of(index[s] for s in states)
    boxes = [b for s in shapes for b in s]
    out = bytearray(b"FBD2")
    for v in (len(states), len(records), len(runs), len(shapes), len(boxes), len(blocks), len(items)):
        out += num(v)
    for row in records + runs:
        for v in row:
            out += num(v)
    first = 0
    for s in shapes:
        out += num(first) + num(len(s))
        first += len(s)
    for b in boxes:
        out += bytes(grid(v) for v in b)
    for row in blocks + items:
        for v in row:
            out += num(v)
    return bytes(out)


def write_families(target):
    consts = ["FAM_" + family_name(c) for c in BLOCK_CLASSES]
    kinds = ["ITEM_" + k for k in ITEM_KINDS]
    tags = ["TAG_" + t.upper() for t in TAGS]
    lines = ["// SPDX-License-Identifier: MPL-2.0", "// GENERATED by tools/mcgen/blockdata/gen_blockdata.py - do not edit",
             "// lib/mc/mc_bfamily.fi -- ids of block families (by game class), item kinds and block tags; see families.py.", "",
             "export {"]
    every = ["FAM_NONE", "FAM_COUNT"] + consts + kinds + tags
    for i in range(0, len(every), 6):
        lines.append("    " + ", ".join(every[i:i + 6]) + ",")
    lines += ["}", "", "const FAM_NONE: i32 = 0", "const FAM_COUNT: i32 = %d" % (len(consts) + 1)]
    lines += ["const %s: i32 = %d" % (c, i + 1) for i, c in enumerate(consts)]
    lines += ["const %s: i32 = %d" % (c, i) for i, c in enumerate(kinds)]
    lines += ["const %s: i32 = %d" % (c, i) for i, c in enumerate(tags)]
    with open(target, "w") as fh:
        fh.write("\n".join(lines) + "\n")


def main():
    dump, tags, protocol, target = sys.argv[1:5]
    blocks, names, items, states, shapes = parse(dump)
    for row, words in zip(blocks, tag_words(tags, names)):
        row[6:6] = words
    blob = build(blocks, items, states, shapes)
    if len(sys.argv) > 5:
        write_families(sys.argv[5])
    with open(target, "w") as fh:
        fh.write("// SPDX-License-Identifier: MPL-2.0\n// GENERATED by tools/mcgen/blockdata/gen_blockdata.py - do not edit\n"
                 "// lib/mc/v%s/mc_bdata_v%s.fi -- behaviour facts of every block state of protocol %s (format: see the generator).\n\n"
                 "export { bdata_blob }\n\nfn bdata_blob() -> str {\n    return \"%s\"\n}\n" % (protocol, protocol, protocol, lit_string(blob)))
    print("%s: %d octets" % (target, len(blob)))


if __name__ == "__main__":
    main()
