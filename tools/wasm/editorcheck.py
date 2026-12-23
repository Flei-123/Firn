#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
import json
import os
import sys
import tempfile
import time

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import Browser, StaticServer  # noqa: E402
from report import Report  # noqa: E402

SITE = os.path.abspath(sys.argv[1])
APP = sys.argv[2] if len(sys.argv) > 2 else "editor"
WIDTH = 1100
HEIGHT = 700
STATUS_TOP = 672
STATUS_LEFT_WIDTH = 900
STATUS_BOTTOM = 696
EDGE = 3
TEXT_TOP = 160
TEXT_BOTTOM = 660
BUTTON_Y = 54
BUTTON_NEW = (36, BUTTON_Y)
BUTTON_OPEN = (110, BUTTON_Y)
BUTTON_SAVE = (184, BUTTON_Y)
TEXT_CLICK = (550, 300)
OPENED_NAME = "opened.md"
OPENED_BODY = "# Title\nline two\n"
report = Report("editorcheck")
verdict = report.verdict


def region_diff(a, b, top, bottom, left=0, right=WIDTH):
    return int((a[top:bottom, left:right] != b[top:bottom, left:right]).any(axis=2).sum())


def ink_rows(img, top, bottom):
    area = img[top:bottom, EDGE:WIDTH - EDGE]
    background = area[0, -5]
    return int((area != background).any(axis=2).any(axis=1).sum())


def run(browser, server, work):
    browser.set_viewport(WIDTH, HEIGHT)
    browser.navigate(server.url("%s.html?w=%d&h=%d" % (APP, WIDTH, HEIGHT)))
    verdict(browser.wait_until(lambda: browser.frames() >= 1), "the editor starts and paints")
    time.sleep(0.5)
    start = browser.shot(WIDTH, HEIGHT)
    verdict(ink_rows(start, TEXT_TOP, TEXT_BOTTOM) > 100, "start: the sample document is shown")

    browser.click(*TEXT_CLICK)
    browser.type_text("x")
    edited = browser.shot(WIDTH, HEIGHT)
    verdict(region_diff(start, edited, STATUS_TOP, STATUS_BOTTOM, EDGE, STATUS_LEFT_WIDTH) > 0, "typing: the status bar shows the modified flag")
    verdict(region_diff(start, edited, TEXT_TOP, TEXT_BOTTOM) > 0, "typing: the text changed")

    browser.click(*BUTTON_SAVE)
    verdict(browser.wait_until(lambda: (browser.js("(window.firnDownloads || []).length") or 0) >= 1), "Save: the browser got a download")
    time.sleep(0.6)
    saved = browser.shot(WIDTH, HEIGHT)
    if os.environ.get("EDITORCHECK_DEBUG"):
        Image.fromarray(saved.astype(np.uint8)).save(os.path.join(os.environ["EDITORCHECK_DEBUG"], "saved.png"))
        Image.fromarray(start.astype(np.uint8)).save(os.path.join(os.environ["EDITORCHECK_DEBUG"], "start.png"))
        Image.fromarray(edited.astype(np.uint8)).save(os.path.join(os.environ["EDITORCHECK_DEBUG"], "edited.png"))
    info = browser.js("JSON.stringify((window.firnDownloads || [])[0] || {})") or "{}"
    download = json.loads(info)
    verdict(download.get("name") == "editor_sample.fi", "Save: the download carries the document name (%s)" % download.get("name"))
    verdict(region_diff(start, saved, STATUS_TOP, STATUS_BOTTOM, EDGE, STATUS_LEFT_WIDTH) == 0, "Save: the modified flag is gone again")

    opened = os.path.join(work, OPENED_NAME)
    with open(opened, "w") as f:
        f.write(OPENED_BODY)
    browser.intercept_file_chooser()
    browser.click(*BUTTON_OPEN)
    verdict(browser.choose_file(opened), "Open: the browser file picker appeared")
    time.sleep(1.0)
    shown = browser.shot(WIDTH, HEIGHT)
    verdict(ink_rows(shown, TEXT_TOP, TEXT_BOTTOM) < 60, "Open: the short file replaced the sample document")
    verdict(region_diff(saved, shown, STATUS_TOP, STATUS_BOTTOM, EDGE, STATUS_LEFT_WIDTH) > 0, "Open: the status bar shows the new file")

    browser.click(*TEXT_CLICK)
    browser.type_text("z")
    browser.click(*BUTTON_NEW)
    asked = browser.shot(WIDTH, HEIGHT)
    verdict(region_diff(shown, asked, 200, 500) > 0, "New: a modified document asks before it is dropped")


def main():
    server = StaticServer(SITE)
    with tempfile.TemporaryDirectory() as work:
        browser = Browser(window=(WIDTH, HEIGHT), download_dir=work)
        try:
            run(browser, server, work)
        finally:
            browser.close()
            server.close()
    report.finish()


main()
