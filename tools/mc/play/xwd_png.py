"""xwd_png.py <in.xwd> <out.png> <width> <height>: top left part of a 32 bpp Xvfb root window dump as PNG."""
import struct
import sys

from PIL import Image

data = open(sys.argv[1], "rb").read()
head = struct.unpack(">25I", data[:100])
header_size, line_bytes, colors = head[0], head[12], head[19]
pixels = data[header_size + colors * 12:]
image = Image.frombuffer("RGB", (head[4], head[5]), pixels, "raw", "BGRX", line_bytes, 1)
image.crop((0, 0, int(sys.argv[3]), int(sys.argv[4]))).save(sys.argv[2])
