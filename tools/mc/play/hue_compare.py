#!/usr/bin/env python3
# tools/mc/play/hue_compare.py <mine.png> <vanilla.png> <name> <x0> <y0> <x1> <y1> <tolerance> <colour...> -- bounding box and
# amount of saturated dye colours inside one region of both pictures; prints one line per colour and FAIL lines.
import colorsys
import sys

from PIL import Image

HUES = {"red": (350, 10), "yellow": (40, 55), "lime": (80, 100), "blue": (225, 245)}
MIN_SATURATION = 0.6
MIN_VALUE = 0.25
MIN_PIXELS = 6
# single texels bleed at face edges: leave out this share of the outermost pixels on every side
OUTLIERS = 0.005


def matches(pixel, low, high):
    h, s, v = colorsys.rgb_to_hsv(*(c / 255 for c in pixel))
    h *= 360
    inside = low <= h <= high if low <= high else h >= low or h <= high
    return inside and s >= MIN_SATURATION and v >= MIN_VALUE


def boxes(path, region, colour):
    img = Image.open(path).convert("RGB").load()
    points = [(x, y) for y in range(region[1], region[3]) for x in range(region[0], region[2]) if matches(img[x, y], *HUES[colour])]
    if not points:
        return 0, (0, 0, 0, 0)
    xs, ys = (sorted(v) for v in zip(*points))
    cut = int(len(points) * OUTLIERS)
    return len(points), (xs[cut], ys[cut], xs[-1 - cut], ys[-1 - cut])


def main():
    mine, reference, name = sys.argv[1:4]
    region = [int(v) for v in sys.argv[4:8]]
    tolerance = int(sys.argv[8])
    for colour in sys.argv[9:]:
        n, box = boxes(mine, region, colour)
        vn, vbox = boxes(reference, region, colour)
        print(f"  {name} {colour} mcplay {n} {box} vanilla {vn} {vbox}")
        if vn < MIN_PIXELS:
            print(f"  FAIL  vanilla shows no {colour} ({name})")
        elif n < vn // 2:
            print(f"  FAIL  {colour} missing ({name})")
        elif any(abs(a - b) > tolerance for a, b in zip(box, vbox)):
            print(f"  FAIL  {colour} misplaced ({name})")


if __name__ == "__main__":
    main()
