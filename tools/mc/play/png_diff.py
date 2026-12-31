#!/usr/bin/env python3
"""png_diff.py A B [left top right bottom] -- prints how many pixels (of the box) differ by more than TOLERANCE levels in a channel."""
import sys

from PIL import Image, ImageChops

TOLERANCE = 8


def main() -> None:
    a = Image.open(sys.argv[1]).convert("RGB")
    b = Image.open(sys.argv[2]).convert("RGB")
    if a.size != b.size:
        sys.exit("picture sizes differ: %s %s" % (a.size, b.size))
    if len(sys.argv) > 3:
        box = tuple(int(v) for v in sys.argv[3:7])
        a, b = a.crop(box), b.crop(box)
    red, green, blue = ImageChops.difference(a, b).split()
    worst = ImageChops.lighter(ImageChops.lighter(red, green), blue)
    print(sum(worst.histogram()[TOLERANCE + 1:]))


if __name__ == "__main__":
    main()
