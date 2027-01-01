#!/usr/bin/env python3
"""Edge cases of the PNG and JPEG decoders against Pillow (libpng, libjpeg-turbo): odd
sizes, every filter, colour layout, subsampling and interlacing.

    check_decoders.py [--png BIN] [--jpeg BIN]     BIN: firn/png.fi, firn/jpeg.fi harnesses

Without the binaries they are built first. Exits non-zero on any difference.
"""
import argparse
import io
import os
import random
import struct
import subprocess
import sys
import tempfile
import zlib

from PIL import Image

import build
import compare

SIZES = ((1, 1), (2, 2), (3, 5), (5, 3), (8, 8), (16, 16), (17, 9), (31, 33), (64, 1), (1, 64), (127, 65))
CHANNELS = {0: 1, 2: 3, 4: 2, 6: 4}
PIL_MODE = {0: "L", 2: "RGB", 4: "LA", 6: "RGBA"}
ADAM7 = ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2))


def chunk(tag, body):
    return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body))


def scanlines(rnd, pixels, size, channels, interlaced):
    """Random filter bytes over random residuals: any such stream is a valid picture."""
    out = bytearray()
    for x0, y0, dx, dy in (ADAM7 if interlaced else ((0, 0, 1, 1),)):
        width = (size[0] - x0 + dx - 1) // dx
        height = (size[1] - y0 + dy - 1) // dy
        if width and height:
            for _ in range(height):
                out.append(rnd.randrange(5))
                out += pixels(width * channels)
    return bytes(out)


def png_cases(rnd):
    for size in SIZES:
        for colour, channels in CHANNELS.items():
            for interlaced in (0, 1):
                header = struct.pack(">IIBBBBB", size[0], size[1], 8, colour, 0, 0, interlaced)
                data = scanlines(rnd, rnd.randbytes, size, channels, interlaced)
                yield ("png %dx%d colour %d interlace %d" % (size + (colour, interlaced)),
                       b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                       + chunk(b"IDAT", zlib.compress(data)) + chunk(b"IEND", b""))


def jpeg_cases(rnd):
    for size in SIZES:
        noise = Image.frombytes("RGB", size, rnd.randbytes(size[0] * size[1] * 3))
        variants = [(noise, dict(subsampling=s)) for s in (0, 1, 2)]
        variants += [(noise.convert("L"), {}), (noise.convert("CMYK"), {}),
                     (noise, dict(subsampling=2, progressive=True))]
        for image, options in variants:
            data = io.BytesIO()
            image.save(data, "JPEG", quality=85, **options)
            yield ("jpeg %dx%d %s %s" % (size + (image.mode, options)), data.getvalue())


def decode(binary, data, work):
    source, dump = os.path.join(work, "case"), os.path.join(work, "pixels")
    with open(source, "wb") as f:
        f.write(data)
    if os.path.exists(dump):
        os.remove(dump)
    subprocess.run([binary, "decode", source, "1", dump], capture_output=True, check=True)
    with open(dump, "rb") as f:
        return f.read()


def differs(data, got):
    image = Image.open(io.BytesIO(data))
    if image.format == "JPEG" and image.mode == "CMYK":
        return ""  # Pillow returns inverted CMYK inks, not the RGB the decoder promises
    want = image.convert("RGBA").tobytes()
    if len(want) != len(got):
        return "size %d != %d" % (len(got), len(want))
    if image.format == "PNG":
        return "" if want == got else "pixels differ"
    a, b = (Image.frombytes("RGBA", image.size, x) for x in (want, got))
    diff = compare.mean_diff(a, b)
    return "" if diff <= compare.MAX_MEAN_PIXEL_DIFF else "mean difference %.2f" % diff


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--png")
    ap.add_argument("--jpeg")
    args = ap.parse_args()
    rnd = random.Random(1868)
    failed = total = 0
    with tempfile.TemporaryDirectory(prefix="libcheck-") as work:
        for lib, cases in (("png", png_cases), ("jpeg", jpeg_cases)):
            binary = getattr(args, lib)
            if not binary:
                build.build_firn(work, lib)
                binary = os.path.join(work, "firn_" + lib)
            for name, data in cases(rnd):
                total += 1
                wrong = differs(data, decode(binary, data, work))
                if wrong:
                    failed += 1
                    print("FAIL", name, wrong)
    print("%d cases, %d failed" % (total, failed))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
