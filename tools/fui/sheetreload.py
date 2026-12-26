#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""A saved stylesheet or page changes the running window: colour, layout, a broken file, back again -- with the time each took.

usage: sheetreload.py <explorer binary> <explorer.fss> [picture.png]
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

from PIL import ImageGrab

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x11drv

SIZE = (1920, 1080)
NEW_BUTTON = (270, 200)  # the left edge of the button "Neu"
SIDEBAR_EDGE = (520, 860)  # right of the sidebar, below the tiles
TIMEOUT_S = 5.0
ROUNDS = 5
NEW_CLASS = "button.tool.new"  # in the page: without the class the button is not blue
NEW_RULE = "linear-gradient(120deg, #0a78d8, #11a9c6); padding: 0 13px"
RED_RULE = "linear-gradient(120deg, #d81e1e, #d81e1e); padding: 0 13px"


class Window:
    def __init__(self, server, binary, sheet, page, log):
        self.server = server
        self.proc = subprocess.Popen([binary, "--fss", sheet, "--page", page], env=server.env, stdout=log, stderr=log)
        if not server.find_window("Explorer"):
            raise SystemExit("the window did not open")

    def pixel(self, at):
        box = (at[0], at[1], at[0] + 1, at[1] + 1)
        return ImageGrab.grab(box, xdisplay=":%d" % self.server.n).convert("RGB").getpixel((0, 0))

    def until(self, at, wanted, start=None):
        """Milliseconds from `start` (now) until the pixel satisfies `wanted`; None when it never does."""
        start = start or time.monotonic()
        while time.monotonic() - start < TIMEOUT_S:
            if wanted(self.pixel(at)):
                return (time.monotonic() - start) * 1000
            time.sleep(0.002)
        return None


def save(path, text):
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def is_red(p):
    return p[0] > 180 and p[2] < 80


def is_blue(p):
    return p[2] > 180 and p[0] < 80


def check(ok, what):
    print("  %s %s" % ("ok   " if ok else "WRONG", what))
    return ok


def colour_rounds(win, sheet, plain):
    """Red and back, ROUNDS times: the milliseconds from the save to the changed pixel."""
    red, times = plain.replace(NEW_RULE, RED_RULE), []
    for i in range(ROUNDS):
        for text, wanted in ((red, is_red), (plain, is_blue)):
            start = time.monotonic()  # before the save: on a busy disk the write itself is part of the wait
            save(sheet, text)
            times.append(win.until(NEW_BUTTON, wanted, start))
            time.sleep(0.07 * i)  # another phase of the watcher's interval
    return times


def page_rounds(win, page):
    """The page file saved into the running window: a change, a broken file, back again."""
    plain = open(page, encoding="utf-8").read()
    assert NEW_CLASS in plain, "the page changed: adapt NEW_CLASS"
    save(page, plain.replace(NEW_CLASS, "button.tool"))
    good = check(win.until(NEW_BUTTON, lambda p: not is_blue(p)) is not None, "a saved page changes the window")
    save(page, plain)
    good &= check(win.until(NEW_BUTTON, is_blue) is not None, "and the old page brings the button back")
    save(page, plain.replace(NEW_CLASS, "button.tool") + "\nnosuchpart\n")
    time.sleep(1.0)
    good &= check(is_blue(win.pixel(NEW_BUTTON)), "a page with an error keeps the last good one")
    save(page, plain)
    return good


def copy_page(source_sheet, scratch):
    """The page beside the sheet, with the files it `use`s."""
    folder = os.path.dirname(source_sheet)
    for name in os.listdir(folder):
        if name.endswith(".page"):
            shutil.copy(os.path.join(folder, name), scratch)
    return os.path.join(scratch, "explorer.page")


def run(server, binary, source, picture, scratch):
    plain = open(source, encoding="utf-8").read()
    assert NEW_RULE in plain, "the sheet changed: adapt NEW_RULE"
    sheet, log_path = os.path.join(scratch, "live.fss"), os.path.join(scratch, "log")
    save(sheet, plain)
    page = copy_page(source, scratch)
    good = True
    with open(log_path, "w", encoding="utf-8") as log:
        win = Window(server, binary, sheet, page, log)
        try:
            good &= check(win.until(NEW_BUTTON, is_blue) is not None, "the window shows the sheet")
            times = colour_rounds(win, sheet, plain)
            good &= check(None not in times, "a new colour is on the screen after a save, and the old one again")
            if None not in times:
                times.sort()
                print("SHEETRELOAD save_to_screen_ms median=%.0f min=%.0f max=%.0f" % (times[len(times) // 2], times[0], times[-1]))
            before = win.pixel(SIDEBAR_EDGE)
            save(sheet, plain.replace("columns: 236px 1fr", "columns: 336px 1fr"))
            good &= check(win.until(SIDEBAR_EDGE, lambda p: p != before) is not None, "a new column width moves the page")
            save(sheet, plain)
            good &= check(win.until(SIDEBAR_EDGE, lambda p: p == before) is not None, "and the old width brings it back")
            save(sheet, plain.replace(NEW_RULE, RED_RULE) + "\n.broken { nonsense: 1 }\n")
            time.sleep(1.0)
            good &= check(is_blue(win.pixel(NEW_BUTTON)), "a sheet with an error keeps the last good look")
            save(sheet, plain)
            good &= check(win.until(NEW_BUTTON, is_blue) is not None, "the fixed sheet is taken again")
            good &= page_rounds(win, page)
            if picture:
                ImageGrab.grab((0, 0) + SIZE, xdisplay=":%d" % server.n).save(picture)
        finally:
            win.proc.terminate()
            win.proc.wait()
    said = open(log_path, encoding="utf-8").read()
    good &= check("nonsense" in said, "and says which line is wrong")
    good &= check("explorer.page:" in said and "nosuchpart" in said, "the page's error names file and line")
    return good


def main():
    if len(sys.argv) < 3:
        raise SystemExit(__doc__)
    missing = x11drv.missing_tools()
    if missing:
        print("SHEETRELOAD SKIPPED: no " + ", ".join(missing))
        return 0
    server = x11drv.Server(*SIZE, "-dpi", "96")  # one design point is one pixel
    try:
        with tempfile.TemporaryDirectory() as scratch:
            good = run(server, sys.argv[1], sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else "", scratch)
    finally:
        server.close()
    print("SHEETRELOAD " + ("PASSED" if good else "FAILED"))
    return 0 if good else 1


if __name__ == "__main__":
    sys.exit(main())
