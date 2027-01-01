#!/usr/bin/env python3
# tools/mc/play/skin_fixture.py <hash> <mcplay cache dir> <vanilla assets dir> -- a skin whose head has a dye colour per
# face, written where both clients look before they download; prints the "textures" property value that names it.
import base64
import hashlib
import json
import os
import sys

from PIL import Image, ImageDraw

RED, LIME, YELLOW, BLUE = (176, 46, 38), (128, 199, 31), (254, 216, 61), (60, 68, 170)


def picture():
    img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    # head box at (0, 0), 8 x 8 x 8: top, bottom / right side, front (two halves), left side, back
    for box, colour in [((8, 0, 15, 7), LIME), ((16, 0, 23, 7), YELLOW), ((0, 8, 7, 15), BLUE), ((8, 8, 11, 15), RED),
                        ((12, 8, 15, 15), YELLOW), ((16, 8, 23, 15), BLUE), ((24, 8, 31, 15), LIME)]:
        draw.rectangle(box, fill=colour + (255,))
    return img


def main():
    name, mine, assets = sys.argv[1:4]
    os.makedirs(mine, exist_ok=True)
    picture().save(os.path.join(mine, name), "PNG")
    # SkinManager: the file is named by the SHA-1 of the hash's UTF-16LE characters
    digest = hashlib.sha1(name.encode("utf-16-le")).hexdigest()
    folder = os.path.join(assets, "skins", digest[:2])
    os.makedirs(folder, exist_ok=True)
    picture().save(os.path.join(folder, digest), "PNG")
    value = {"textures": {"SKIN": {"url": "http://textures.minecraft.net/texture/" + name}}}
    print(base64.b64encode(json.dumps(value).encode()).decode())


if __name__ == "__main__":
    main()
