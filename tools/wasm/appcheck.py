#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/appcheck.py -- THE fui.app EXAMPLES IN A REAL BROWSER.
#
# examples/fui/{hello_window,counter,form}.fi are ONE source each; natively
# they open an X11 window (lib/@linux/fui/apphost.fi), built with
# --target=wasm32-browser they paint into a canvas (lib/@web/fui/apphost.fi).
# This script loads the three modules of demos/webapp/ into a headless
# Chromium and
#   * compares the first picture PIXEL FOR PIXEL with the PNG that
#     tools/fui/app_main.fi paints natively for the same program
#     (same pixels = same code, as tools/wasm/webcheck.py does for gallery9)
#   * operates each page through the browser's own input events:
#     hello   Close is clicked -> the page goes blank (a tab cannot close)
#     counter + three times -> the picture changes; the number is read back
#             by comparing with the native picture of "3"
#     form    click into the name field, type, Tab, type, click Send ->
#             the answer appears (picture differs from the empty form and
#             matches the native filled form)
#   * idle: 1 s without input paints nothing.
#
# Usage: appcheck.py <demo dir> <dir with the native PNGs of app_main>
# Environment: W=<dir for the screenshots> (default /tmp/firn-appcheck)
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
OUT = os.environ.get("W", "/tmp/firn-appcheck")
os.makedirs(OUT, exist_ok=True)
report = Report("appcheck")
verdict = report.verdict


def diff(a, b):
    if a.shape != b.shape:
        return -1
    return int((a != b).any(axis=2).sum())


def ref(name):
    return np.asarray(Image.open(os.path.join(REF, name)).convert("RGB")).astype(np.int32)


server = StaticServer(DEMO)
b = Browser()


def shot(w, h, name):
    return b.shot(w, h, save=os.path.join(OUT, name + ".png"))


def load(wasm, w, h):
    b.set_viewport(w, h)
    if not b.open(server.url("index.html?w=%d&h=%d&theme=light&wasm=%s" % (w, h, wasm))):
        return False
    time.sleep(0.2)
    return True


try:
    print("== hello_window.wasm (400 x 250) ==")
    ok = load("hello_window.wasm", 400, 250)
    verdict(ok, "the module starts and paints a first picture")
    s = shot(400, 250, "web-hello")
    d = diff(s, ref("app-hello.png"))
    verdict(d == 0, "first picture vs native app-hello.png: %d px differ" % d)
    f0 = b.frames()
    time.sleep(1.0)
    verdict(b.frames() == f0, "idle 1 s: no new picture (frames %d -> %d)" % (f0, b.frames()))
    b.click(200, 140)
    s2 = shot(400, 250, "web-hello-closed")
    blank = int((s2 != s2[0, 0]).any(axis=2).sum())
    verdict(blank == 0, "Close clicked: the page is blank (%d px not background)" % blank)

    print("== counter.wasm (300 x 200) ==")
    ok = load("counter.wasm", 300, 200)
    verdict(ok, "the module starts")
    c0 = shot(300, 200, "web-counter-0")
    for _ in range(2):
        b.click(182, 130)
    c2 = shot(300, 200, "web-counter-2")
    d = diff(c2, ref("app-counter.png"))
    verdict(diff(c0, c2) > 0, "two clicks on + change the picture")
    verdict(d == 0, "after two + it is the native picture of 2: %d px differ" % d)

    print("== form.wasm (420 x 300) ==")
    ok = load("form.wasm", 420, 300)
    verdict(ok, "the module starts")
    e0 = shot(420, 300, "web-form-empty")
    d = diff(e0, ref("app-form-empty.png"))
    verdict(d == 0, "empty form vs native app-form-empty.png: %d px differ" % d)
    b.click(210, 103)
    b.type_text("Justin Fleischerx")
    b.key("Backspace", "Backspace", 8)
    b.key("Tab", "Tab", 9)
    b.type_text("justin@fleitec.com")
    b.click(168, 196)
    e1 = shot(420, 300, "web-form-filled")
    d = diff(e1, ref("app-form-filled.png"))
    verdict(diff(e0, e1) > 0, "typing and Send change the picture")
    verdict(d == 0, "filled form vs native app-form-filled.png: %d px differ" % d)

    print("== notes.wasm (420 x 360): a text area ==")
    ok = load("notes.wasm", 420, 360)
    verdict(ok, "the module starts")
    n0 = shot(420, 360, "web-notes-empty")
    d = diff(n0, ref("app-notes-empty.png"))
    verdict(d == 0, "empty notes vs native app-notes-empty.png: %d px differ" % d)
    b.click(210, 140)
    b.type_text("first line")
    b.key("Enter", "Enter", 13)
    b.type_text("second line")
    b.click(168, 238)
    n1 = shot(420, 360, "web-notes-counted")
    d = diff(n1, ref("app-notes-counted.png"))
    verdict(diff(n0, n1) > 0, "typing two lines (Enter between them) and Count change the picture")
    verdict(d == 0, "notes with two lines + Count vs native app-notes-counted.png: %d px differ" % d)

    print("== files.wasm (380 x 300): a list of rows with symbols ==")
    ok = load("files.wasm", 380, 300)
    verdict(ok, "the module starts")
    f0 = shot(380, 300, "web-files-empty")
    d = diff(f0, ref("app-files.png"))
    verdict(d == 0, "file list vs native app-files.png: %d px differ" % d)
    b.click(190, 110)
    b.click(190, 138)
    f1 = shot(380, 300, "web-files-chosen")
    d = diff(f1, ref("app-files-chosen.png"))
    verdict(diff(f0, f1) > 0, "two clicks on rows change the picture")
    verdict(d == 0, "second row chosen vs native app-files-chosen.png: %d px differ" % d)
finally:
    b.close()
    server.close()

report.finish()
