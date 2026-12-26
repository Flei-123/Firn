#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""layout_cross.py LAYOUTMAIN FONT... -- GSUB/GPOS of lib/font against HarfBuzz, then damaged fonts.

Asked per font: pair kerning (Latin, Devanagari, Arabic right-joining letters) with the script-less default,
single substitutions of font-feature-settings tags and the standard Latin ligatures. A pair or glyph is only
judged where HarfBuzz keeps the two nominal glyphs. A damaged font may answer anything, but must not crash.
"""
import os
import random
import shutil
import struct
import subprocess
import sys
import tempfile

import uharfbuzz as hb

PAIRS = {
    "Latn": range(33, 127),
    "Deva": range(0x915, 0x93A),
    "Arab": (0x627, 0x62F, 0x630, 0x631, 0x632, 0x648),
}
FEATURES = ("smcp", "onum", "tnum", "lnum", "pnum", "zero", "ss01", "salt", "case", "sups")
LIGATURES = ("ff", "fi", "fl")
QUIET = {"liga": False, "clig": False, "calt": False}
DAMAGED_TABLES = (b"GSUB", b"GPOS", b"GDEF", b"kern")
DAMAGE_ROUNDS = 8
ANSWER_SECONDS = 20  # a hang on a damaged font counts as a failure


def tag(text):
    return struct.unpack(">I", text.encode())[0]


def ask(binary, font_path, commands, work):
    path = os.path.join(work, "commands")
    with open(path, "w") as out:
        out.write("".join(" ".join(map(str, c)) + "\n" for c in commands))
    try:
        done = subprocess.run([binary, font_path, path], capture_output=True, timeout=ANSWER_SECONDS)
    except subprocess.TimeoutExpired:
        return "timeout", []
    lines = [line.split() for line in done.stdout.decode("latin-1").splitlines()]
    return done.returncode, lines


def shape(font, text, script, features):
    buf = hb.Buffer()
    buf.add_str(text)
    buf.script = script
    buf.direction = "rtl" if script == "Arab" else "ltr"
    hb.shape(font, buf, features)
    glyphs = [i.codepoint for i in buf.glyph_infos]
    advances = [p.x_advance for p in buf.glyph_positions]
    if script == "Arab":  # hand the glyphs back in logical order
        glyphs.reverse()
        advances.reverse()
    return glyphs, advances


def kerning_cases(font):
    for script, codes in PAIRS.items():
        covered = [c for c in codes if font.get_nominal_glyph(c)]
        for a in covered:
            for b in covered:
                nominal = [font.get_nominal_glyph(a), font.get_nominal_glyph(b)]
                glyphs, advances = shape(font, chr(a) + chr(b), script, QUIET)
                if glyphs == nominal:
                    # HarfBuzz puts the adjustment of an RTL pair on the logically first glyph too
                    yield script, (2, *nominal), advances[0] - font.get_glyph_h_advance(nominal[0])


def feature_cases(font):
    script = tag("latn")
    for code in range(33, 127):
        gid = font.get_nominal_glyph(code)
        if not gid or shape(font, chr(code), "Latn", {})[0] != [gid]:
            continue
        for name in FEATURES:
            glyphs, _ = shape(font, chr(code), "Latn", {name: True})
            if len(glyphs) == 1:
                yield name, (3, script, tag(name), gid), glyphs[0]
    for text in LIGATURES:
        parts = [font.get_nominal_glyph(ord(c)) for c in text]
        if all(parts):
            glyphs, _ = shape(font, text, "Latn", {})
            want = glyphs[0] if len(glyphs) == 1 else 0
            yield "liga", (4, script, tag("liga"), *parts), want
            yield "liga all scripts", (8, tag("liga"), *parts), want


def compare(binary, path, work):
    """(checked, wrong, {group: wrong}) of one font."""
    font = hb.Font(hb.Face(open(path, "rb").read()))
    cases = list(kerning_cases(font)) + list(feature_cases(font))
    code, lines = ask(binary, path, [c[1] for c in cases], work)
    if code == 3:  # outlines lib/font/ttf.fi does not open
        return 0, 0, {}
    if code != 0 or len(lines) != len(cases):
        return 0, 1, {"no answer (exit %d)" % code: 1}
    checked, wrong = 0, {}
    for (group, _, want), got in zip(cases, lines):
        if got[0] == "-":
            continue
        checked += 1
        if int(got[0]) != want:
            wrong[group] = wrong.get(group, 0) + 1
    return checked, sum(wrong.values()), wrong


def table_spans(blob):
    count = struct.unpack_from(">H", blob, 4)[0]
    for i in range(count):
        name, _, off, length = struct.unpack_from(">4sIII", blob, 12 + i * 16)
        if name in DAMAGED_TABLES and length > 4:
            yield 12 + i * 16, off, length


def damage(blob, rng, spans):
    """One broken copy: random words inside a layout table, or a file cut inside one."""
    record, off, length = rng.choice(spans)
    bad = bytearray(blob)
    kind = rng.randrange(3)
    if kind == 0:
        return bytes(bad[:off + rng.randrange(length)])
    for _ in range(rng.randrange(1, 40)):
        # the head of a table holds the offsets and counts everything else hangs on
        at = off + rng.randrange(min(length, 256) if kind == 1 else length)
        struct.pack_into(">H", bad, at & ~1, rng.choice((0, 1, 0x7FFF, 0xFFFF, rng.randrange(65536))))
    return bytes(bad)


def survive(binary, path, work):
    blob = open(path, "rb").read()
    spans = list(table_spans(blob))
    if not spans:
        return 0, []
    rng = random.Random(len(blob))
    commands = [(1, tag("latn"))] + [(2, a, b) for a in range(36, 48) for b in range(36, 48)]
    for g in range(36, 48):
        commands += [(3, tag("latn"), tag("smcp"), g), (4, tag("latn"), tag("liga"), g, g + 1), (5, g),
                     (6, g, g + 1), (3, tag("arab"), tag("init"), g)]
    broken = os.path.join(work, "broken.ttf")
    failures = []
    for round_ in range(DAMAGE_ROUNDS):
        with open(broken, "wb") as out:
            out.write(damage(blob, rng, spans))
        code, _ = ask(binary, broken, commands, work)
        if code not in (0, 3):  # 3 = the font was refused
            failures.append((round_, code))
            if os.environ.get("LAYOUT_KEEP"):
                shutil.copy(broken, os.path.join(os.environ["LAYOUT_KEEP"], "%d-%s" % (round_, os.path.basename(path))))
    return DAMAGE_ROUNDS, failures


def main():
    binary, fonts = sys.argv[1], sys.argv[2:]
    total, wrong_total, rounds, crashes = 0, 0, 0, 0
    with tempfile.TemporaryDirectory(prefix="layout-") as work:
        for path in fonts:
            checked, wrong, groups = compare(binary, path, work)
            total, wrong_total = total + checked, wrong_total + wrong
            if wrong:
                print("DIFF", os.path.basename(path), checked, groups, flush=True)
            done, failures = survive(binary, path, work)
            rounds, crashes = rounds + done, crashes + len(failures)
            if failures:
                print("CRASH", os.path.basename(path), failures[:5], flush=True)
    print("fonts %d checked %d differ %d, damaged %d crashed %d" % (len(fonts), total, wrong_total, rounds, crashes))
    sys.exit(1 if wrong_total or crashes else 0)


if __name__ == "__main__":
    main()
