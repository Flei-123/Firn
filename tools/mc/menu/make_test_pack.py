# Builds a resource pack that turns gold blocks magenta. Usage: make_test_pack.py <out.zip>
import io
import sys
import zipfile

from PIL import Image

MAGENTA = (255, 0, 255, 255)

texture = io.BytesIO()
Image.new("RGBA", (16, 16), MAGENTA).save(texture, "PNG")
with zipfile.ZipFile(sys.argv[1], "w") as pack:
    pack.writestr("pack.mcmeta", '{"pack":{"pack_format":15,"description":"gate"}}')
    pack.writestr("assets/minecraft/textures/block/gold_block.png", texture.getvalue())
