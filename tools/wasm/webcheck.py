#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/webcheck.py -- THE WEB DEMO IN A REAL BROWSER (round WASM, step 6).
#
# Loads demos/webdemo/ into a headless Chromium, takes screenshots through
# the DevTools protocol and compares them PIXEL FOR PIXEL with the PNGs
# that tools/fui/run.sh --images paints natively for the same page. Same
# pixels = same code: the page is described by the same two functions of
# tools/fui/gallery9_main.fi and painted by the same fUi, once compiled for
# x86-64, once for wasm32.
#
# Then it OPERATES the page, the way a person would -- through the browser's
# own input events, not by calling the module:
#   * idle        no event, no new picture (the frame counter stands still)
#   * hover       the pointer over a button changes its colour; away again,
#                 the page is the reference again, pixel for pixel
#   * click       a checkbox flips and flips back; a click into empty space
#                 takes the focus away -- the reference again
#   * wheel       the list scrolls one notch and back -- the reference again
#   * keyboard    Tab puts a focus ring on the first control, the arrow keys
#                 scroll the list under the pointer, space toggles
#   * resize      without a fixed size the page follows the window: 1240
#                 wide, then 980 -- each picture is ITS reference
#   * device px   devicePixelRatio 2: the canvas has 2x the pixels, fUi
#                 paints with theme scale 2000, and the picture, averaged
#                 back down 2x2, is the reference again -- up to the
#                 anti-aliasing of glyphs rasterised at twice the size
#
# Usage: webcheck.py <demo dir> <reference dir (run.sh --images belege)>
#        exit 0 = everything held
# Environment: WASM=<file in the demo dir> loads another build of the page,
#              PICTURES_ONLY=1 stops after the four pictures.
import os
import sys
import time

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import Browser, StaticServer  # noqa: E402
from report import Report  # noqa: E402


DEMO = os.path.abspath(sys.argv[1])
REF = os.path.abspath(sys.argv[2])
OUT = os.environ.get("W", "/tmp/firn-webcheck")
WASM = os.environ.get("WASM", "gallery9.wasm")
PICTURES_ONLY = os.environ.get("PICTURES_ONLY", "") == "1"
os.makedirs(OUT, exist_ok=True)
report = Report("webcheck")
verdict = report.verdict


def diff(a, b):
    if a.shape != b.shape:
        return -1
    return int((a != b).any(axis=2).sum())


def shot(w, h, name):
    return b.shot(w, h, save=os.path.join(OUT, name + ".png"))


def ref(name):
    return np.asarray(Image.open(os.path.join(REF, name)).convert("RGB")).astype(np.int32)


# ------------------------------------------------------------ the server
server = StaticServer(DEMO)
b = Browser(window=(1400, 900))
try:
    def load(theme, w, h, dpr=1):
        b.set_viewport(w, h, dpr)
        return b.open(server.url("index.html?w=%d&h=%d&theme=%s&wasm=%s" % (w, h, theme, WASM)))

    print("== the page against the PNGs of tools/fui/run.sh --images ==")
    total = 0
    for theme, w, png in [("dark", 1240, "fui-deklarativ-dunkel.png"),
                          ("light", 1240, "fui-deklarativ-hell.png"),
                          ("dark", 980, "fui-deklarativ-schmal-dunkel.png"),
                          ("light", 980, "fui-deklarativ-schmal-hell.png")]:
        if not load(theme, w, 720):
            verdict(False, "%s %d: no picture within 30 s" % (theme, w))
            continue
        d = diff(shot(w, 720, "web-%s-%d" % (theme, w)), ref(png))
        total += max(d, 0)
        verdict(d == 0, "%-5s %4d x 720 vs %-32s %d px differ" % (theme, w, png, d))
    print("   differing pixels over all four pictures: %d" % total)
    if PICTURES_ONLY:
        raise SystemExit(1 if report.failures else 0)

    print("== operating the page (dark, 1240 x 720) ==")
    load("dark", 1240, 720)
    base = ref("fui-deklarativ-dunkel.png")
    mouse = b.mouse

    def settle():
        time.sleep(0.15)

    # idle: nothing changes, nothing is painted
    f0 = b.frames()
    time.sleep(1.0)
    verdict(b.frames() == f0, "idle for 1 s: no new picture (frames %d -> %d)" % (f0, b.frames()))

    # hover over "Neu" in the toolbar, then away
    f0 = b.frames()
    mouse("mouseMoved", 77, 124)
    painted = b.wait_frame(f0)
    d_hover = diff(shot(1240, 720, "op-hover"), base)
    verdict(painted and d_hover > 0, "pointer over 'Neu': repainted, %d px changed" % d_hover)
    f0 = b.frames()
    mouse("mouseMoved", 1000, 705)
    b.wait_frame(f0)
    settle()
    d = diff(shot(1240, 720, "op-hover-away"), base)
    verdict(d == 0, "pointer away again: the reference again (%d px differ)" % d)

    # click the checkbox "Zebrastreifen" twice, then into empty space
    click = lambda x, y: b.click(x, y, move=False, settle=0)
    f0 = b.frames()
    click(587, 423)
    b.wait_frame(f0)
    settle()
    d_click = diff(shot(1240, 720, "op-click"), base)
    verdict(d_click > 0, "click on the checkbox: it flips, %d px changed" % d_click)
    f0 = b.frames()
    click(587, 423)
    b.wait_frame(f0)
    f0 = b.frames()
    click(1000, 705)
    b.wait_frame(f0)
    mouse("mouseMoved", 1000, 705)
    settle()
    d = diff(shot(1240, 720, "op-click-back"), base)
    verdict(d == 0, "click again, click into empty space: the reference (%d px)" % d)

    # the wheel over the list: one notch down, one up
    mouse("mouseMoved", 280, 400)
    settle()
    f0 = b.frames()
    mouse("mouseWheel", 280, 400, deltaX=0, deltaY=100)
    b.wait_frame(f0)
    settle()
    d_wheel = diff(shot(1240, 720, "op-wheel"), base)
    verdict(d_wheel > 0, "wheel one notch down over the list: scrolled, %d px" % d_wheel)
    f0 = b.frames()
    mouse("mouseWheel", 280, 400, deltaX=0, deltaY=-100)
    b.wait_frame(f0)
    mouse("mouseMoved", 1000, 705)
    settle()
    d = diff(shot(1240, 720, "op-wheel-back"), base)
    verdict(d == 0, "one notch up again: the reference (%d px)" % d)

    # the keyboard
    key = b.key
    b.js("document.getElementById('firn').focus()")
    f0 = b.frames()
    key("Tab", "Tab", 9)
    b.wait_frame(f0)
    settle()
    shot_tab = shot(1240, 720, "op-tab")
    d_tab = diff(shot_tab, base)
    verdict(d_tab > 0, "Tab: a focus ring on the first control, %d px changed" % d_tab)
    verdict(b.js("document.activeElement && document.activeElement.id") == "firn",
            "Tab stays inside the canvas (the module used the key)")
    mouse("mouseMoved", 280, 400)
    settle()
    f0 = b.frames()
    key("ArrowDown", "ArrowDown", 40)
    b.wait_frame(f0)
    settle()
    d_down = diff(shot(1240, 720, "op-arrow"), shot_tab)
    verdict(d_down > 0, "ArrowDown over the list: scrolled one step, %d px" % d_down)
    f0 = b.frames()
    key("ArrowUp", "ArrowUp", 38)
    b.wait_frame(f0)
    # A click into empty space takes the focus ring away again.
    f0 = b.frames()
    click(1000, 705)
    b.wait_frame(f0)
    mouse("mouseMoved", 1000, 705)
    settle()
    d_kb = diff(shot(1240, 720, "op-keys-back"), base)
    verdict(d_kb == 0, "ArrowUp, click into empty space: the reference (%d px)" % d_kb)

    # space on the toggle "Weich auslaufen": focus it with a click, press space
    f0 = b.frames()
    click(592, 467)
    b.wait_frame(f0)
    settle()
    after_click = shot(1240, 720, "op-toggle-click")
    f0 = b.frames()
    key(" ", "Space", 32)
    b.wait_frame(f0)
    settle()
    d_space = diff(shot(1240, 720, "op-space"), after_click)
    verdict(d_space > 0, "space on the focused toggle: it flips back, %d px" % d_space)

    print("== the page follows the window ==")
    b.set_viewport(1240, 720)
    b.open(server.url("index.html?theme=dark&wasm=%s" % WASM))
    settle()
    d_wide = diff(shot(1240, 720, "resize-1240"), base)
    f0 = b.frames()
    b.set_viewport(980, 720)
    painted = b.wait_frame(f0)
    settle()
    d_narrow = diff(shot(980, 720, "resize-980"), ref("fui-deklarativ-schmal-dunkel.png"))
    verdict(painted and d_wide == 0 and d_narrow == 0,
            "window 1240 -> 980 wide: repainted, %d and %d px from the references"
            % (d_wide, d_narrow))

    print("== device pixels: devicePixelRatio 2 ==")
    load("dark", 1240, 720, dpr=2)
    cw = b.js("document.getElementById('firn').width")
    chh = b.js("document.getElementById('firn').height")
    verdict(cw == 2480 and chh == 1440,
            "the canvas has %s x %s device pixels for 1240 x 720 CSS" % (cw, chh))
    big = b.capture()
    big.save(os.path.join(OUT, "web-dpr2.png"))
    # The same page with the same layout at twice the resolution: averaged
    # back down 2x2, it has to be the 1x reference, except where a glyph
    # or an edge is rasterised finer. Measured when this check was
    # written: 0.86 % of the pixels off by more than 64 of 255, mean 1.06.
    # Before scene.fi scaled its lengths through render.len_of it was
    # 17.4 % and 25.1 -- the layout stayed at 1x while the text doubled.
    A = np.asarray(big).astype(np.float64)
    h2, w2 = (A.shape[0] // 2) * 2, (A.shape[1] // 2) * 2
    small = A[:h2, :w2].reshape(h2 // 2, 2, w2 // 2, 2, 3).mean(axis=(1, 3))
    R = base.astype(np.float64)
    if small.shape != R.shape:
        verdict(False, "ratio 2 averaged down has the size %s, not %s" % (small.shape, R.shape))
    else:
        off = np.abs(small - R).max(axis=2)
        share = 100.0 * float((off > 64).sum()) / off.size
        mean = float(np.abs(small - R).mean())
        verdict(share < 2.0 and mean < 3.0,
                "ratio 2, averaged down 2x2: %.2f %% of pixels off by >64, mean %.2f" % (share, mean))
    print("   screenshot at ratio 2: %s" % os.path.join(OUT, "web-dpr2.png"))
finally:
    b.close()
    server.close()

print()
report.finish()
