#!/usr/bin/env python3
"""usage: f3_debug_check.py <dir> -- the screenshots of run_f3_debug.sh."""
import sys

from PIL import Image, ImageChops

folder = sys.argv[1]
failed = False


def check(label, good, detail):
    global failed
    print(f"  {'ok   ' if good else 'FAIL '} {label} ({detail})")
    failed = failed or not good


def picture(name):
    return Image.open(f"{folder}/{name}.png").convert("RGB")


def count(name, test):
    # the chat messages of the combinations stand at the bottom left
    image = picture(name)
    return sum(1 for p in image.crop((0, 0, image.width, 300)).getdata() if test(*p))


def white(r, g, b):
    return r > 240 and g > 240 and b > 240


def warm(r, g, b):
    return r > 180 and b < 80


added = count("hitboxes", white) - count("plain", white)
check("hitbox lines appear", added > 60, f"{added} white pixels more")

added = count("borders", warm) - count("plain", warm)
check("chunk border lines appear", added > 500, f"{added} red and yellow pixels more")

changed = sum(1 for p in ImageChops.difference(picture("tooltip-plain"), picture("tooltip-advanced")).getdata() if max(p) > 40)
check("advanced tooltips add lines", changed > 400, f"{changed} pixels differ")

sky = count("reloaded", lambda r, g, b: g > r and g > b + 20)
before = count("plain", lambda r, g, b: g > r and g > b + 20)
check("the world is back after the reload", sky >= before * 0.9, f"ground pixels {before} / {sky}")

sys.exit(1 if failed else 0)
