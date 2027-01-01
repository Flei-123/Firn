#!/usr/bin/env python3
"""Deterministic inputs of the library benchmarks. Usage: gen_inputs.py <outdir>"""
import io
import os
import random
import subprocess
import sys
import zlib

from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
JSON_GEN = os.path.join(HERE, "..", "..", "tools", "jsonbench", "gen.py")
WIDTH, HEIGHT = 1280, 720


def text_corpus(rnd, size):
    words = ["".join(rnd.choice("etaoinshrdlucmfwyp") for _ in range(rnd.randrange(1, 10)))
             for _ in range(4000)] + ["the", "and", "value", "description"] * 200
    lines, total = [], 0
    while total < size:
        line = " ".join(rnd.choice(words) for _ in range(rnd.randrange(3, 16)))
        lines.append(line)
        total += len(line) + 1
    return ("\n".join(lines) + "\n").encode()


def photo(rnd):
    """Smooth colour fields plus sensor-like noise, the hard case for filters and DCT."""
    small = Image.frombytes("RGB", (40, 23), rnd.randbytes(40 * 23 * 3))
    base = small.resize((WIDTH, HEIGHT), Image.BICUBIC)
    noise = Image.frombytes("RGB", (WIDTH, HEIGHT), rnd.randbytes(WIDTH * HEIGHT * 3))
    return Image.blend(base, noise, 0.08)


def screenshot(rnd):
    """Flat areas and sharp edges like a user interface."""
    im = Image.new("RGBA", (WIDTH, HEIGHT), (246, 246, 248, 255))
    draw = ImageDraw.Draw(im)
    for _ in range(600):
        x, y = rnd.randrange(WIDTH), rnd.randrange(HEIGHT)
        colour = tuple(rnd.randrange(256) for _ in range(3)) + (rnd.choice([255, 255, 128]),)
        draw.rectangle([x, y, x + rnd.randrange(8, 160), y + rnd.randrange(4, 40)], fill=colour)
        draw.text((x + 2, y + 2), "label %d" % rnd.randrange(10000), fill=(20, 20, 20, 255))
    return im


def save(path, data):
    with open(path, "wb") as f:
        f.write(data)


def main(out):
    rnd = random.Random(1868)
    subprocess.run([sys.executable, JSON_GEN, out, "0.2"], check=True, stdout=subprocess.DEVNULL)
    text = text_corpus(rnd, 8 << 20)
    save(os.path.join(out, "text.txt"), text)
    save(os.path.join(out, "text.zz"), zlib.compress(text, 6))
    with open(os.path.join(out, "mixed.json"), "rb") as f:
        save(os.path.join(out, "json.zz"), zlib.compress(f.read(), 6))
    shot, pic = screenshot(rnd), photo(rnd)
    shot.save(os.path.join(out, "screen.png"))
    pic.save(os.path.join(out, "photo.png"))
    pic.save(os.path.join(out, "photo420.jpg"), quality=90, subsampling=2)
    pic.save(os.path.join(out, "photo444.jpg"), quality=90, subsampling=0)
    pic.save(os.path.join(out, "progressive.jpg"), quality=90, subsampling=2, progressive=True)
    save(os.path.join(out, "photo.rgba"), pic.convert("RGBA").tobytes())


if __name__ == "__main__":
    main(sys.argv[1])
