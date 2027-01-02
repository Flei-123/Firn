#!/usr/bin/env python3
"""Pictures of run_chat_options.sh: chat text size, queued message line, text backdrops. GUI scale 2, window 854x480."""
import sys
from PIL import Image

work = sys.argv[1]
failed = []


def check(label, good, detail):
    print(f"  {'ok  ' if good else 'FAIL'}  {label} ({detail})")
    if not good:
        failed.append(label)


def pixels(name, box):
    image = Image.open(f"{work}/{name}.png").convert("RGB")
    for y in range(box[1], box[3]):
        for x in range(box[0], box[2]):
            yield x, y, image.getpixel((x, y))


def extent(name, box, wanted):
    hits = [(x, y) for x, y, c in pixels(name, box) if wanted(c)]
    if not hits:
        return None
    xs = [x for x, _ in hits]
    ys = [y for _, y in hits]
    return min(xs), min(ys), max(xs) + 1, max(ys) + 1


def yellow(c):
    return c[0] > 180 and c[1] > 180 and c[2] < 110


def white(c):
    return min(c) > 110


def black(c):
    return max(c) < 12


def chat_size():
    big = extent("normal-chat", (0, 250, 500, 420), yellow)
    small = extent("changed-chat", (0, 250, 500, 420), yellow)
    if not big or not small:
        check("chat text size", False, "no chat text found")
        return
    ratio = (small[2] - small[0]) / (big[2] - big[0])
    check("chat text size 50% halves the text", 0.45 < ratio < 0.55 and small[0] < big[0], f"width {big[2] - big[0]} -> {small[2] - small[0]}")


def queue_line():
    # under the newest row of the half size chat
    count = sum(1 for *_, c in pixels("changed-queue", (4, 401, 150, 409)) if white(c))
    after = sum(1 for *_, c in pixels("changed-queue-gone", (4, 401, 150, 409)) if white(c))
    check("pending messages are announced under the chat", count > 20 and after < count // 4, f"{count} text pixels, {after} afterwards")


def plate(run):
    text = extent(f"{run}-actionbar", (370, 334, 485, 352), white)
    if not text:
        return None
    return sum(1 for *_, c in pixels(f"{run}-actionbar", (text[0] - 3, text[1], text[0] - 1, text[3])) if black(c))


def backdrops():
    normal, changed = plate("normal"), plate("changed")
    good = normal == 0 and changed is not None and changed > 10
    check("text background everywhere puts a plate behind the action bar", good, f"black pixels beside the text {normal} -> {changed}")
    side = [sum(1 for *_, c in pixels(f"{run}-actionbar", (640, 150, 854, 330)) if black(c)) for run in ("normal", "changed")]
    check("the same plate behind the sidebar", side[0] < 100 and side[1] > 1000, f"black pixels {side[0]} -> {side[1]}")


chat_size()
queue_line()
backdrops()
sys.exit(1 if failed else 0)
