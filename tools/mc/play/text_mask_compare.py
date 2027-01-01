#!/usr/bin/env python3
"""text_mask_compare.py mine.png vanilla.png name x0 y0 x1 y1 dark|white min_percent

The text pixels of one region in both pictures have to cover each other (one pixel of tolerance)."""
import sys

from PIL import Image, ImageFilter

MIN_TEXT_PIXELS = 40
IS_TEXT = {
    "dark": lambda r, g, b: r < 60 and g < 50 and b < 45,
    "white": lambda r, g, b: r > 220 and g > 220 and b > 220,
}


def pixels(image):
    return zip(*[iter(image.tobytes())] * len(image.getbands())) if image.mode == "RGB" else image.tobytes()


def mask(path, box, test):
    image = Image.open(path).convert("RGB").crop(box)
    out = Image.new("L", image.size)
    out.putdata([255 if test(*p) else 0 for p in pixels(image)])
    return out


def covered(of, by):
    near = by.filter(ImageFilter.MaxFilter(3))
    wanted = [n for o, n in zip(pixels(of), pixels(near)) if o]
    return 100.0 * sum(1 for n in wanted if n) / len(wanted) if wanted else 0.0


def main():
    mine_path, vanilla_path, name = sys.argv[1:4]
    box = tuple(int(v) for v in sys.argv[4:8])
    test, limit = IS_TEXT[sys.argv[8]], float(sys.argv[9])
    mine, vanilla = mask(mine_path, box, test), mask(vanilla_path, box, test)
    count = sum(1 for p in pixels(vanilla) if p)
    if count < MIN_TEXT_PIXELS:
        print(f"{name}: FAIL no text in the vanilla picture ({count} pixels)")
        return
    match = min(covered(vanilla, mine), covered(mine, vanilla))
    verdict = "ok" if match >= limit else "FAIL text differs"
    print(f"{name}: match {match:.1f}% of {count} pixels {verdict}")


main()
