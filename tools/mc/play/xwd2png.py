#!/usr/bin/env python3
"""xwd2png.py <in.xwd> <out.png> [width height] -- converts a 32 bit ZPixmap X window dump, optionally cropped."""
import struct
import sys

from PIL import Image

data = open(sys.argv[1], "rb").read()
header = struct.unpack(">25I", data[:100])
size, width, height, stride, colors = header[0], header[4], header[5], header[12], header[19]
pixels = data[size + colors * 12:]
image = Image.frombytes("RGB", (width, height), pixels, "raw", "BGRX", stride)
if len(sys.argv) > 4:
    image = image.crop((0, 0, int(sys.argv[3]), int(sys.argv[4])))
image.save(sys.argv[2])
