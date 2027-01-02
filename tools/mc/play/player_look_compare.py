#!/usr/bin/env python3
"""player_look_compare.py mine.png vanilla.png name x0 y0 x1 y1 color|shape|outline limit

color: the mean colour of the region differs by at most `limit` per channel. shape: at most `limit` percent of the region's
pixels differ (one pixel of tolerance). outline: the translucent selection lines cover each other to `limit` percent and
mine has no opaque black ones."""
import sys

from PIL import Image

STRONG_DIFFERENCE = 40
# a line is this much darker than the wall around it: opaque black lies below the range, the wall above it
OUTLINE_RANGE = (0.45, 0.82)
BLACK_BELOW = 0.3
MIN_OUTLINE_PIXELS = 60


def grid(path, box):
    image = Image.open(path).convert("RGB").crop(box)
    pixels = image.load()
    return {(x, y): pixels[x, y] for y in range(image.height) for x in range(image.width)}


def near(cells, x, y):
    return [cells[p] for p in ((x + i, y + j) for i in (-1, 0, 1) for j in (-1, 0, 1)) if p in cells]


def color(mine, vanilla, limit):
    means = [[sum(p[c] for p in cells.values()) / len(cells) for c in range(3)] for cells in (mine, vanilla)]
    worst = max(abs(a - b) for a, b in zip(*means))
    shown = " vs ".join("/".join(f"{v:.0f}" for v in m) for m in means)
    return worst <= limit, f"mean colour {shown}"


def shape(mine, vanilla, limit):
    def differs(at):
        return min(max(abs(a - b) for a, b in zip(mine[at], p)) for p in near(vanilla, *at)) > STRONG_DIFFERENCE

    share = 100.0 * sum(1 for at in mine if differs(at)) / len(mine)
    return share <= limit, f"{share:.1f}% of the pixels differ"


def ratios(cells):
    wall = sorted(sum(p) for p in cells.values())[len(cells) // 2] or 1
    return {at: sum(p) / wall for at, p in cells.items()}


def covered(of, by):
    wanted = [at for at, on in of.items() if on]
    return 100.0 * sum(1 for at in wanted if any(near(by, *at))) / len(wanted) if wanted else 0.0


def outline(mine, vanilla, limit):
    low, high = OUTLINE_RANGE
    mine_ratio, vanilla_ratio = ratios(mine), ratios(vanilla)
    lines = [{at: low < v < high for at, v in r.items()} for r in (mine_ratio, vanilla_ratio)]
    if sum(lines[1].values()) < MIN_OUTLINE_PIXELS:
        return False, f"no outline in the vanilla picture ({sum(lines[1].values())} pixels)"
    match = min(covered(lines[0], lines[1]), covered(lines[1], lines[0]))
    black = sum(1 for v in mine_ratio.values() if v < BLACK_BELOW)
    return match >= limit and black == 0, f"match {match:.1f}%, {black} black pixels"


def main():
    mine_path, vanilla_path, name = sys.argv[1:4]
    box = tuple(int(v) for v in sys.argv[4:8])
    test = {"color": color, "shape": shape, "outline": outline}[sys.argv[8]]
    passed, detail = test(grid(mine_path, box), grid(vanilla_path, box), float(sys.argv[9]))
    print(f"{name}: {detail} {'ok' if passed else 'FAIL differs'}")


main()
