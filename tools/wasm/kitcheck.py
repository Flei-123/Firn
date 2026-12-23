#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/kitcheck.py -- THE LAUNCHER KIT IN A REAL BROWSER.
#
# examples/fui/launcher_kit.fi is one source: natively an X11 window
# (tools/fui/kitlive.py proves that one on an Xvfb), built with
# --target=wasm32-browser a page that paints into a canvas. This script loads
# the module into a headless Chromium, operates it with the browser's own
# mouse and key events, and reads the SCREENSHOT:
#   * the first picture: the sidebar, the accent button, the page ground
#   * Mods: the tab underline, the avatar hues, a hovered tile's ring
#   * a clicked tile: the check badge and a toast at the bottom right
#   * the dialog: scrim, panel, the focus ring walking Tab / Tab / Tab and
#     wrapping, Escape closing it
#   * the Markdown page: text on the page, the wheel scrolls it
#   * idle: after the toasts are gone no new picture is painted
# The browser draws its own text (the page's font), so text pixels are not
# compared; colours of grounds, accents and rings are, because they come from
# the theme.
#
# Usage: kitcheck.py <launcher_kit.wasm> <demo dir with index.html + firn.js>
# Environment: W=<dir for the screenshots> (default /tmp/firn-kitcheck)
import os
import shutil
import sys
import tempfile
import time

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import Browser, StaticServer  # noqa: E402
from report import Report  # noqa: E402

WASM = os.path.abspath(sys.argv[1])
DEMO = os.path.abspath(sys.argv[2])
OUT = os.environ.get("W", "/tmp/firn-kitcheck")
os.makedirs(OUT, exist_ok=True)
report = Report("kitcheck")
verdict = report.verdict
W, H = 960, 640
# the dialog of the Settings page: focus is compared there only, a toast below it expires on its own clock
DIALOG = (270, 215, 690, 422)


def near(px, col, tol=3):
    return all(abs(int(a) - b) <= tol for a, b in zip(px, col))


def count(img, box, col, tol=3):
    x0, y0, x1, y1 = box
    reg = img[y0:y1, x0:x1]
    return int((np.abs(reg - np.array(col)) <= tol).all(axis=2).sum())


def changed(a, b, box=None):
    if box:
        x0, y0, x1, y1 = box
        a = a[y0:y1, x0:x1]
        b = b[y0:y1, x0:x1]
    return int((a != b).any(axis=2).sum())


def rgb(h):
    return ((h >> 16) & 255, (h >> 8) & 255, h & 255)


tmp = tempfile.mkdtemp(prefix="kitcheck")
for f in ("index.html", "firn.js", "DejaVuSans.ttf"):
    shutil.copy(os.path.join(DEMO, f), tmp)
shutil.copy(WASM, os.path.join(tmp, "launcher_kit.wasm"))
server = StaticServer(tmp)
b = Browser()


def shot(name):
    return b.shot(W, H, save=os.path.join(OUT, name + ".png"))


def move(x, y):
    b.mouse("mouseMoved", x, y)
    time.sleep(0.25)


def click(x, y):
    b.click(x, y, settle=0.5)


def key(k, code, vk):
    b.key(k, code, vk)
    time.sleep(0.3)


try:
    print("== launcher_kit.wasm (%d x %d, dark) ==" % (W, H))
    b.set_viewport(W, H)
    ok = b.open(server.url("index.html?w=%d&h=%d&theme=dark&wasm=launcher_kit.wasm" % (W, H)), timeout=40)
    if ok:
        time.sleep(0.5)
    verdict(ok, "the module starts and paints a first picture")
    if not ok:
        raise SystemExit("kitcheck: no picture")
    BASE, SURF, RAISED, ACCENT = rgb(0x202020), rgb(0x282828), rgb(0x303030), rgb(0x1BD96A)
    s1 = shot("web-kit-1-home")
    verdict(near(s1[600, 600], BASE), "the page has the base colour: %s" % (s1[600, 600],))
    verdict(near(s1[600, 100], SURF), "the sidebar has the surface colour: %s" % (s1[600, 100],))
    verdict(count(s1, (266, 82, 340, 114), ACCENT) > 1200, "the primary button (Play) is the launcher accent")
    verdict(count(s1, (0, 44, 5, 84), ACCENT, 40) > 40, "the active nav item has the accent mark on its left edge")
    f0 = b.frames()
    time.sleep(0.6)

    # Mods: tabs and tiles
    click(100, 108)
    s2 = shot("web-kit-2-mods")
    verdict(changed(s1, s2) > 20000, "clicking Mods changes the page")
    verdict(count(s2, (250, 38, 380, 46), ACCENT, 40) > 60, "the active tab has the accent underline")
    verdict(count(s2, (320, 150, 420, 220), rgb(0x7AA2F7)) > 1200, "the first tile shows its avatar hue (#7AA2F7)")
    move(380, 420)
    s3 = shot("web-kit-3-hover")
    verdict(count(s3, (252, 316, 480, 520), ACCENT, 60) > 300, "a hovered tile gets the accent ring")
    click(380, 420)
    s4 = shot("web-kit-4-click")
    verdict(count(s4, (595, 560, 945, 625), RAISED) > 8000, "a clicked tile raises a toast at the bottom right")

    # the dialog from Settings
    click(100, 232)
    s5 = shot("web-kit-5-settings")
    click(330, 310)
    time.sleep(0.4)
    s6 = shot("web-kit-6-dialog")
    verdict(changed(s5, s6, (0, 0, 240, 640)) > 20000, "the dialog's scrim covers even the sidebar")
    verdict(near(s6[400, 300], SURF, 6), "the dialog's panel is the surface colour: %s" % (s6[400, 300],))
    key("Tab", "Tab", 9)
    s7 = shot("web-kit-7-focus1")
    key("Tab", "Tab", 9)
    s8 = shot("web-kit-8-focus2")
    key("Tab", "Tab", 9)
    s9 = shot("web-kit-9-focus3")
    verdict(changed(s7, s8, DIALOG) > 50, "Tab moves the focus ring from one button to the other")
    verdict(changed(s7, s9, DIALOG) < 30, "the third Tab wraps round to the first: the focus cannot leave the dialog")
    key("Escape", "Escape", 27)
    s10 = shot("web-kit-10-closed")
    verdict(near(s10[5, 5], s5[5, 5], 2), "Escape closes the dialog (the corner has the page colour again)")

    # the Markdown page
    click(100, 152)
    s11 = shot("web-kit-11-docs")
    ink = int((np.abs(s11[10:80, 270:700].sum(axis=2) - s11[10, 270].sum()) > 200).sum())
    verdict(ink > 300, "the Markdown page paints its heading (%d ink pixels)" % ink)
    b.mouse("mouseWheel", 600, 400, deltaX=0, deltaY=300)
    time.sleep(0.4)
    s12 = shot("web-kit-12-scrolled")
    verdict(changed(s11, s12, (260, 0, 960, 640)) > 5000, "the wheel scrolls the Markdown page")

    # idle: the toasts are gone after 5 s, then nothing is painted
    time.sleep(6.5)
    f1 = b.frames()
    time.sleep(1.5)
    f2 = b.frames()
    verdict(f2 == f1, "idle: no new picture while nothing moves (frames %d -> %d)" % (f1, f2))
finally:
    b.close()
    server.close()
    shutil.rmtree(tmp, ignore_errors=True)

report.finish()
