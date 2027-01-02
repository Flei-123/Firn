import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

from tpl_ref import icon, box, page
from tpl_ref import text
raw_text = text

NAMES = "Notes|Calculator|Browser|Mail|Calendar|Photos|Music|Videos|Terminal|Editor|Maps|Weather|Files|Camera|Clock|Contacts|Paint|Chess|Podcasts|Books|Drive|Chat|Recorder|Sketch".split("|")
SUBS = "Productivity|Utilities|Internet|Communication|Productivity|Media|Media|Media|Developer tools|Developer tools|Utilities|Utilities|System|Media|Utilities|Communication|Creative|Games|Media|Reading|Cloud|Communication|Media|Creative".split("|")
# symbol and tile colour per app, the same pairs as lib/fui/ds_tpl_demo_store.fi
ICONS = "document_text grid globe mail calendar image music video terminal code pin cloud folder camera clock user color games volume_2 book hard_drive chat mic edit".split()
TINTS = "9A5B00 546E7A 1565C0 00796B C62828 7B1FA2 C2185B BF360C 37474F 3949AB 2E7D32 0277BD 827717 6D4C41 5E35B1 00695C 00838F 616161 1F7A55 8C2F39 0D47A1 33691E D32F2F BF4500".split()
CATS = [("home", "Home"), ("apps", "Apps"), ("games", "Games"), ("sparkle", "Create")]
DESC = ["A fast and simple app for everyday use. It starts instantly, works offline and keeps your data on your device.",
        "Sync is optional and encrypted end to end. The interface follows your system theme and scales from phones",
        "to large desktop screens."]


def dtext(x, y, h, size, weight, color, s, w=None, align="left"):
    return raw_text(x, y + 1, h, size, weight, color, s, w, align)


DATA = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", "examples", "fui_apps", "data"))


def picture(c, x, y, name, nw, nh):
    # contain fit into the 296 x 148 picture area of a card, as ds_tpl_shots does
    k = min(296 / nw, 148 / nh)
    w, h = nw * k, nh * k
    return ("<img src='file://%s/%s' style='position:absolute;left:%spx;top:%spx;width:%spx;height:%spx;border-radius:6px'>"
            % (DATA, name, x + (296 - w) / 2, y + (148 - h) / 2, w, h)
            + box(x + (296 - w) / 2, y + (148 - h) / 2, w, h, None, 6, c["sep"]))


def placeholder(c, x, y):
    o = box(x, y, 320, 200, c["raised"], 8, c["sep"]) + box(x + 12, y + 12, 296, 176, c["surface"], 6)
    top = y + 12 + (176 - 60) / 2
    o += icon("image", x + 144, top, 32, c["muted"])
    return o + dtext(x + 12, top + 40, 20, 13, 400, c["muted"], "No screenshots yet", 296, "center")


def nav(c, h, cur, back, cats=None, foot=True):
    cats = cats or CATS
    o = box(0, 0, 240, h, c["surface"]) + box(239, 0, 1, h, c["sep"])
    y = 20
    if back:
        o += icon("back", 20, y - 2, 20, c["muted"]) + text(52, y - 2, 20, 14, 400, c["muted"], "Back")
        y += 44
    o += icon("list", 22, y, 16, c["muted"]) + text(52, y, 18, 14, 400, c["muted"], "Menu")
    y += 40 if not back else 40
    for i, (ico, name) in enumerate(cats):
        if i == cur:
            o += box(8, y, 223, 40, c["select"], 5) + box(0, y + 8, 4, 24, c["accent"], 2)
            o += icon(ico, 20, y + 10, 20, c["text"]) + text(52, y, 40, 14, 600, c["text"], name)
        else:
            o += icon(ico, 20, y + 10, 20, c["muted"]) + text(52, y, 40, 14, 400, c["muted"], name)
        y += 44
    if foot:
        o += icon("book", 20, h - 3 - 40 + 10, 20, c["muted"]) + text(52, h - 43, 40, 14, 400, c["muted"], "Library")
    return o


def search(c, x, y, w):
    return (box(x, y, w, 38, c["button"], 4, c["border"]) + icon("search", x + 12, y + 11, 16, c["muted"])
            + text(x + 36, y, 38, 14, 400, c["disabled"], "Search apps"))


def app_tile(x, y, size, radius, i):
    glyph = size // 2
    inset = (size - glyph) // 2
    return box(x, y, size, size, "#" + TINTS[i], radius) + icon(ICONS[i], x + inset, y + inset, glyph, "#FFFFFF")


def card(c, x, y, w, i, state):
    o = box(x, y, w, 132, c["raised"], 8, c["sep"]) + app_tile(x + 16, y + 16, 56, 8, i % 24)
    o += text(x + 84, y + 16, 20, 15, 700, c["text"], NAMES[i % 24])
    o += text(x + 84, y + 36, 18, 12, 400, c["muted"], SUBS[i % 24])
    o += text(x + 84, y + 54, 18, 12, 400, c["muted"], "4.8 stars")
    if state:
        o += box(x + 16, y + 84, 104, 32, c["button"], 4, c["sep"]) + text(x + 16, y + 84, 32, 14, 600, c["text"], "Open", 104, "center")
    else:
        o += box(x + 16, y + 84, 104, 32, c["accent"], 4) + text(x + 16, y + 84, 32, 14, 600, c["on_accent"], "Install", 104, "center")
    return o


def store_catalog(c, w, h):
    o = nav(c, h, 0, False)
    o += text(264, 24, 40, 28, 700, c["text"], "Home") + search(c, 756, 25, 320)
    cw = (800 - 24) / 3
    for i in range(15):
        r, k = divmod(i, 3)
        o += card(c, 264 + k * (cw + 12), 96 + r * 144, cw, i, i == 1)
    o += box(1093, 75, 2, 328, c["muted"], 1)
    return page(o, w, h, c)


def detail_head(c, w, h, i):
    o = nav(c, h, 0, True)
    o += icon("back", 272, 32, 16, c["text"])
    o += app_tile(264, 68, 96, 12, i)
    o += dtext(376, 74, 40, 28, 700, c["text"], NAMES[i]) + dtext(376, 117, 20, 14, 400, c["muted"], SUBS[i])
    o += dtext(376, 139, 20, 14, 400, c["muted"], "4.8 stars")
    o += box(264, 184, 160, 40, c["accent"], 4) + dtext(264, 184, 40, 14, 400, c["on_accent"], "Open" if i == 1 else "Install", 160, "center")
    return o + dtext(264, 254, 20, 16, 700, c["text"], "Screenshots")


def description(c):
    o = dtext(264, 514, 20, 16, 700, c["text"], "Description")
    for k, ln in enumerate(DESC):
        o += dtext(264, 544 + k * 22, 22, 14, 400, c["text"], ln)
    return o


def store_detail(c, w, h):
    return page(detail_head(c, w, h, 1) + placeholder(c, 264, 284) + description(c), w, h, c)


def store_detail_shots(c, w, h):
    o = detail_head(c, w, h, 12)
    shots = (("store-files.png", 500, 250), ("store-files-grid.png", 500, 250), ("store-settings-phone.png", 195, 390))
    for k, (name, nw, nh) in enumerate(shots):
        x = 264 + k * 332
        o += box(x, 284, 320, 200, c["raised"], 8, c["sep"]) + picture(c, x + 12, 296, name, nw, nh)
        o += dtext(x + 12, 450, 20, 12, 400, c["muted"], "Screenshot %d" % (k + 1))
    return page(o + description(c), w, h, c)


def store_phone(c, w, h):
    o = box(0, 0, w, 48, c["surface"]) + icon("list", 12, 12, 24, c["text"])
    o += text(16, 65, 40, 28, 700, c["text"], "Home") + search(c, 16, 108, w - 32)
    for i in range(5):
        o += card(c, 24, 178 + i * 144, w - 60, i, i == 1)
    o += box(383, 156, 2, 120, c["muted"], 1)
    return page(o, w, h, c)


TARGETS = {"store_phone": store_phone, "store": store_catalog, "store_detail": store_detail,
           "store_detail_shots": store_detail_shots}
