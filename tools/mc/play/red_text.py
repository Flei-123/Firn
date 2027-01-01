#!/usr/bin/env python3
"""red_text.py PNG X0 Y0 X1 Y1 -- counts pixels of the vanilla chat colour `red` (FF5555) in a box."""
import sys
from PIL import Image

img = Image.open(sys.argv[1]).convert("RGB").crop(tuple(int(v) for v in sys.argv[2:6]))
print(sum(n for n, (r, g, b) in img.getcolors(1 << 24) if r > 235 and 65 < g < 105 and 65 < b < 105))
