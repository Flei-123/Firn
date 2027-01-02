#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Shortest form of an SVG path string, without changing a coordinate.

The icon strings are linked into every program, so their length is binary size.
All arithmetic is on integer thousandths (the precision the generator writes),
so converting between absolute and relative form is exact.
"""
import re

TOKEN = re.compile(r"[MmLlHhVvCcSsQqTtAaZz]|-?(?:\d+\.?\d*|\.\d+)")
# Per argument: "x"/"y" moves with the current point, "-" does not, "f" is an arc flag.
ARGS = {"M": "xy", "L": "xy", "H": "x", "V": "y", "C": "xyxyxy", "S": "xyxy", "Q": "xyxy", "T": "xy",
        "A": "---ffxy", "Z": ""}
SCALE = 1000


def units(token):
    return int(round(float(token) * SCALE))


def parse(d):
    """[(upper-case command, absolute values in thousandths)]"""
    tokens = TOKEN.findall(d)
    out, i, cmd = [], 0, ""
    x = y = start_x = start_y = 0
    while i < len(tokens):
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
        kinds = ARGS[cmd.upper()]
        base = {"x": x, "y": y} if cmd.islower() else {"x": 0, "y": 0}
        vals = [units(tokens[i + n]) + base.get(k, 0) for n, k in enumerate(kinds)]
        i += len(kinds)
        out.append((cmd.upper(), vals))
        for kind, val in zip(kinds, vals):
            x, y = (val if kind == "x" else x), (val if kind == "y" else y)
        if cmd.upper() == "M":
            start_x, start_y = x, y
            cmd = "l" if cmd == "m" else "L"
        elif cmd.upper() == "Z":
            x, y = start_x, start_y
    return out


def number(value):
    sign = "-" if value < 0 else ""
    whole, frac = divmod(abs(value), SCALE)
    digits = ("%03d" % frac).rstrip("0")
    if not digits:
        return sign + str(whole)
    return sign + (str(whole) if whole else "") + "." + digits


def join(numbers, previous):
    """The numbers with only the separators the reader needs after `previous`."""
    out = ""
    for text, is_flag in numbers:
        if previous is not None:
            runs_on = text.startswith("-") or (text.startswith(".") and "." in previous[0])
            if is_flag or previous[1] or not runs_on:
                out += " "
        out += text
        previous = (text, is_flag)
    return out, previous


def smooth_control(mirror, x, y):
    """The first control point an S takes over at the current point (x, y)."""
    return [2 * x - mirror[0], 2 * y - mirror[1]] if mirror else [x, y]


def minify(d):
    out, implied, previous = "", None, None
    x = y = start_x = start_y = 0
    mirror = None  # second control point of the previous C/S, for the S shorthand
    for cmd, vals in parse(d):
        if cmd == "C" and vals[:2] == smooth_control(mirror, x, y):
            cmd, vals = "S", vals[2:]
        mirror = vals[-4:-2] if cmd in ("C", "S") else None
        kinds = ARGS[cmd]
        choices = []
        for letter, base in ((cmd, {}), (cmd.lower(), {"x": x, "y": y})):
            numbers = [(number(v - base.get(k, 0)), k == "f") for v, k in zip(vals, kinds)]
            # A repeated command needs no letter; Z has no arguments to repeat.
            bare = letter == implied and bool(kinds)
            text, last = join(numbers, previous if bare else None)
            choices.append((len(text) + (0 if bare else 1), text if bare else letter + text, letter, last))
        _, text, letter, previous = min(choices, key=lambda c: c[0])
        out += text
        implied = {"M": "L", "m": "l"}.get(letter, letter)
        for kind, val in zip(kinds, vals):
            x, y = (val if kind == "x" else x), (val if kind == "y" else y)
        if cmd == "M":
            start_x, start_y = x, y
        elif cmd == "Z":
            x, y = start_x, start_y
    return out
