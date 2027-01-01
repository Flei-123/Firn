#!/usr/bin/env python3
# tools/mc/play/quadrants.py <png> -- bounding box and pixel count of the four map colours of map_fixture.py and the white
# pixels of the marker name; one line "<colour> <count> <x0> <y0> <x1> <y1>" each.
import sys

from PIL import Image

# hue classes that survive the light of the game
CLASSES = {
    "red": lambda r, g, b: r > 100 and g < r * 0.5 and abs(g - b) < 12,
    "blue": lambda r, g, b: b > 180 and abs(r - g) < 10 and r < b * 0.4,
    "green": lambda r, g, b: g > 130 and b < g * 0.45 and g * 0.55 < r < g * 0.85,
    "yellow": lambda r, g, b: r > 160 and abs(r - g) < 8 and b < r * 0.32,
}


def main():
    img = Image.open(sys.argv[1]).convert("RGB")
    w = img.size[0]
    hits = {k: [] for k in CLASSES}
    px = img.load()
    for y in range(img.size[1]):
        for x in range(w):
            for key, match in CLASSES.items():
                if match(*px[x, y]):
                    hits[key].append((x, y))
    for key, points in hits.items():
        xs = [p[0] for p in points] or [0]
        ys = [p[1] for p in points] or [0]
        print(key, len(points), min(xs), min(ys), max(xs), max(ys))


if __name__ == "__main__":
    main()
