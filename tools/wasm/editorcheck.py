#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
import json
import os
import sys
import tempfile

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
# The left text and the "modified" mark; the caret position (right of it) changes while typing.
STATUS_LEFT_WIDTH = 990
STATUS_BOTTOM = 696
EDGE = 3
TEXT_TOP = 160
TEXT_BOTTOM = 660
GUTTER_RIGHT = 60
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
    # right of the gutter: its rule runs down the whole field and would count every row
    area = img[top:bottom, GUTTER_RIGHT:WIDTH - EDGE]
    background = area[0, -5]
    return int((area != background).any(axis=2).any(axis=1).sum())


def status_changed(before, after):
    return region_diff(before, after, STATUS_TOP, STATUS_BOTTOM, EDGE, STATUS_LEFT_WIDTH) > 0


def text_changed(before, after):
    return region_diff(before, after, TEXT_TOP, TEXT_BOTTOM) > 0


def save_debug_shots(**shots):
    folder = os.environ.get("EDITORCHECK_DEBUG")
    if folder:
        for name, img in shots.items():
            Image.fromarray(img.astype(np.uint8)).save(os.path.join(folder, name + ".png"))


def check_start_and_save(browser):
    def look(cond):
        return browser.shot_when(WIDTH, HEIGHT, cond)

    start = look(lambda s: ink_rows(s, TEXT_TOP, TEXT_BOTTOM) > 100)
    verdict(ink_rows(start, TEXT_TOP, TEXT_BOTTOM) > 100, "start: the sample document is shown")

    browser.click(*TEXT_CLICK)
    browser.type_text("x")
    edited = look(lambda s: status_changed(start, s) and text_changed(start, s))
    verdict(status_changed(start, edited), "typing: the status bar shows the modified flag")
    verdict(text_changed(start, edited), "typing: the text changed")

    browser.click(*BUTTON_SAVE)
    verdict(browser.wait_until(lambda: (browser.js("(window.firnDownloads || []).length") or 0) >= 1), "Save: the browser got a download")
    saved = look(lambda s: not status_changed(start, s))
    save_debug_shots(start=start, edited=edited, saved=saved)
    download = json.loads(browser.js("JSON.stringify((window.firnDownloads || [])[0] || {})") or "{}")
    verdict(download.get("name") == "editor_sample.fi", "Save: the download carries the document name (%s)" % download.get("name"))
    verdict(not status_changed(start, saved), "Save: the modified flag is gone again")
    return saved


def check_open_and_new(browser, work, saved):
    def look(cond):
        return browser.shot_when(WIDTH, HEIGHT, cond)

    opened = os.path.join(work, OPENED_NAME)
    with open(opened, "w") as f:
        f.write(OPENED_BODY)
    browser.intercept_file_chooser()
    browser.click(*BUTTON_OPEN)
    verdict(browser.choose_file(opened), "Open: the browser file picker appeared")
    shown = look(lambda s: ink_rows(s, TEXT_TOP, TEXT_BOTTOM) < 60 and status_changed(saved, s))
    verdict(ink_rows(shown, TEXT_TOP, TEXT_BOTTOM) < 60, "Open: the short file replaced the sample document")
    verdict(status_changed(saved, shown), "Open: the status bar shows the new file")

    browser.click(*TEXT_CLICK)
    browser.type_text("z")
    typed = look(lambda s: text_changed(shown, s))
    browser.click(*BUTTON_NEW)
    asked = look(lambda s: region_diff(typed, s, 200, 500) > 0)
    verdict(region_diff(typed, asked, 200, 500) > 0, "New: a modified document asks before it is dropped")


def run(browser, server, work):
    browser.set_viewport(WIDTH, HEIGHT)
    browser.navigate(server.url("%s.html?w=%d&h=%d" % (APP, WIDTH, HEIGHT)))
    verdict(browser.wait_until(lambda: browser.frames() >= 1), "the editor starts and paints")
    saved = check_start_and_save(browser)
    check_open_and_new(browser, work, saved)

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
