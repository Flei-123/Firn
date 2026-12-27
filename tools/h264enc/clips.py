#!/usr/bin/env python3
"""Raw BGRA test clips that behave like a desktop: typing, scrolling, dragging, video.

usage: clips.py <kind> <w> <h> <frames> <out.bgra>
"""
import random
import sys

from PIL import Image, ImageDraw, ImageFont

WORDS = "kernel window driver packet frame buffer stream encoder scroll button panel status system update".split()


def font(size):
    for name in ("DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


def page(w, h, seed=1):
    rnd = random.Random(seed)
    img = Image.new("RGB", (w, h), (250, 250, 252))
    draw = ImageDraw.Draw(img)
    text = font(15)
    y = 8
    while y < h:
        if rnd.random() < 0.08:
            color = tuple(rnd.randrange(40, 220) for _ in range(3))
            draw.rectangle((20, y, 20 + rnd.randrange(80, 400), y + 40), fill=color)
            y += 52
            continue
        line = " ".join(rnd.choice(WORDS) for _ in range(rnd.randrange(3, max(4, w // 70))))
        draw.text((20, y), line, font=text, fill=(30, 30, 40))
        y += 22
    return img


def gradient(w, h):
    img = Image.linear_gradient("L").resize((w, h))
    return Image.merge("RGB", (img, img.transpose(Image.Transpose.ROTATE_180), Image.new("L", (w, h), 120)))


def typing(w, h, n):
    img = page(w, h)
    draw = ImageDraw.Draw(img)
    for i in range(n):
        if i % 3 == 0 and i < n * 2 // 3:
            draw.text((30 + (i * 3) % (w - 60), h // 2), WORDS[i % len(WORDS)][0], font=font(15), fill=(200, 0, 0))
        yield img


def scrolling(w, h, n):
    tall = page(w, h * 3)
    y = 0
    for i in range(n):
        yield tall.crop((0, y, w, y + h))
        y = min(y + (0, 3, 17, 40, 120, 121)[i % 6], 2 * h)


def dragging(w, h, n):
    back = gradient(w, h)
    win = page(w // 2, h // 2, 7)
    for i in range(n):
        img = back.copy()
        img.paste(win, (min(i * 11, w // 2), min(i * 7, h // 2)))
        yield img


def noise(w, h, n):
    rnd = random.Random(3)
    small = [Image.frombytes("RGB", (w // 4 + 1, h // 4 + 1), rnd.randbytes((w // 4 + 1) * (h // 4 + 1) * 3)) for _ in range(3)]
    for i in range(n):
        yield small[i % 3].resize((w, h), Image.Resampling.BILINEAR)


KINDS = {"typing": typing, "scrolling": scrolling, "dragging": dragging, "noise": noise}


def main():
    kind, w, h, n, path = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
    with open(path, "wb") as out:
        for img in KINDS[kind](w, h, n):
            out.write(img.convert("RGBA").tobytes("raw", "BGRA"))


if __name__ == "__main__":
    main()
