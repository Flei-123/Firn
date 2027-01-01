#!/usr/bin/env python3
# tools/mc/play/region_compare.py <mine.png> <vanilla.png> <name> <x0> <y0> <x1> <y1> <max mean difference> -- mean absolute
# colour difference of one region of both pictures after bringing both to the same mean brightness (entity light is not the
# subject here); prints the value and a FAIL line when it is too large.
import sys

from PIL import Image, ImageChops, ImageStat


def main():
    mine, reference, name = sys.argv[1:4]
    region = tuple(int(v) for v in sys.argv[4:8])
    limit = float(sys.argv[8])
    a, b = (Image.open(p).convert("RGB").crop(region) for p in (mine, reference))
    level = sum(ImageStat.Stat(b).mean) / max(sum(ImageStat.Stat(a).mean), 1)
    a = a.point(lambda v: min(255, int(v * level)))
    mean = sum(ImageStat.Stat(ImageChops.difference(a, b)).mean) / 3
    print(f"  {name} mean difference {mean:.1f} (limit {limit})")
    if mean > limit:
        print(f"  FAIL  {name} differs")


if __name__ == "__main__":
    main()
