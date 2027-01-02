#!/usr/bin/env python3
"""usage: option_effects_check.py <dir> [--ground-drawn <shot>] -- compares the screenshots and logs of run_option_effects.sh."""
import re
import sys

from PIL import Image, ImageChops

ENTITY_BOX = (370, 90, 485, 170)  # the head
folder = sys.argv[1]
failed = False


def check(label, good, detail):
    global failed
    print(f"  {'ok   ' if good else 'FAIL '} {label} ({detail})")
    failed = failed or not good


def picture(name):
    return Image.open(f"{folder}/{name}.png").convert("RGB")


GROUND = (0, 290, 600, 340)


def ground_drawn(name):
    # grass is greener than blue everywhere, the sky behind a missing chunk is not
    image = picture(name).crop(GROUND)
    return all(g > b for _, g, b in image.getdata())


if sys.argv[2:3] == ["--ground-drawn"]:
    sys.exit(0 if ground_drawn(sys.argv[3]) else 1)


def log(run):
    return open(f"{folder}/{run}.out", errors="replace").read()


def mean(image, box):
    pixels = list(image.crop(box).get_flattened_data())
    return [sum(p[i] for p in pixels) / len(pixels) for i in range(3)]


def border_contrast(run):
    # the biome border runs down the picture at a seed dependent place: the hardest colour step of the ground strip
    image = picture(f"{run}-ground")
    strips = [mean(image, (x, 290, x + 20, 340)) for x in range(0, 600, 20)]
    return max(sum(abs(a - b) for a, b in zip(left, right)) for left, right in zip(strips, strips[2:]))


def moved(run):
    box = ENTITY_BOX
    difference = ImageChops.difference(picture(f"{run}-glint1").crop(box), picture(f"{run}-glint2").crop(box))
    return sum(1 for p in difference.get_flattened_data() if max(p) > 12)


def toast_ms(run):
    found = re.findall(r"toast gone after_ms=(\d+)", log(run))
    return int(found[0]) if found else 0


def debug_strip(run):
    # the background of the fifth F3 line ("Block: ..."), which reduced debug info leaves empty
    a = picture(f"{run}-plain").getpixel((3, 90))
    b = picture(f"{run}-debug").getpixel((3, 90))
    return sum(abs(x - y) for x, y in zip(a, b))


sharp, blended = border_contrast("normal"), border_contrast("changed")
check("biome blend softens the border", sharp > 20 and blended < sharp * 0.65, f"radius 0: {sharp:.0f}, radius 7: {blended:.0f}")

warps = [log(run).count("nausea warp_milli=") for run in ("normal", "changed")]
check("distortion effects at 0 stop the nausea warp", warps[0] > 0 and warps[1] == 0, f"warp reports {warps}")

running, frozen = moved("normal"), moved("changed")
check("glint speed 0 freezes the glint", running > 150 and frozen < running / 5, f"changed pixels {running} / {frozen}")

# the dark run keeps the default speed: only an invisible glint stands still
shining, dull = moved("normal"), moved("dark")
check("glint strength 0 removes the glint", shining > 150 and dull < shining / 5, f"changed pixels {shining} / {dull}")

short, long = toast_ms("normal"), toast_ms("changed")
check("notification time stretches the toast", 5000 < short < 8000 and long > 14000, f"{short} ms / {long} ms")

seen = [f"chat line=<Screener> hello{run}" in log(run) for run in ("normal", "changed")]
check("only secure chat hides unsigned messages", seen == [True, False], f"shown {seen}")

full, reduced = debug_strip("normal"), debug_strip("changed")
check("reduced debug info drops the coordinates", full > 30 and reduced < 12, f"line background {full} / {reduced}")

sys.exit(1 if failed else 0)
