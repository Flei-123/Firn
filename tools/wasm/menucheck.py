#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/menucheck.py -- fUi context menus in the browser (examples/fui/context.fi): right click,
# long press, keyboard, a click on an entry, and the browser's own menu kept away only while one is open.
#
# Usage: menucheck.py <site with context.html + .wasm> <dir for pictures>
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import SHIFT, StaticServer  # noqa: E402
from page import AppPage, changed  # noqa: E402
from report import Report  # noqa: E402

SIZE = (420, 360)
# the row "notes.txt" of the file list, and a point right of the list where nothing lies
ROW, BESIDE = (150, 150), (390, 340)
# a menu covers far more than this many pixels, a selection highlight or focus ring far fewer
MENU_PIXELS = 8000
# longer than the long-press deadline of lib/fui/event.fi (500 ms)
HOLD_S = 1.2
report = Report("menucheck")
verdict = report.verdict


def close_menu(app):
    app.browser.key("Escape", "Escape", 27)
    return app.snap("closed")


def right_click(app):
    before, menu, kept = app.right_click(*ROW)
    verdict(changed(before, menu) > MENU_PIXELS, "right click on a row opens its menu (%d px)" % changed(before, menu))
    verdict(kept == "true", "the browser's own menu stays away while the app shows one (%s)" % kept)
    closed = close_menu(app)
    verdict(changed(menu, closed) > MENU_PIXELS, "Escape closes it")
    return closed


def keyboard(app, idle):
    app.browser.key("F10", "F10", 121, modifiers=SHIFT)
    verdict(changed(idle, app.snap("shift-f10")) > MENU_PIXELS, "Shift+F10 opens a menu")
    close_menu(app)


def click_entry(app):
    before, menu, _kept = app.right_click(*BESIDE)
    verdict(changed(before, menu) > MENU_PIXELS, "right click beside the list opens the window menu")
    app.click(*BESIDE)
    verdict(changed(menu, app.snap("clicked-away")) > MENU_PIXELS, "a left click outside the menu closes it")


def long_press(app, idle):
    app.browser.enable_touch()
    app.browser.touch("touchStart", [(1, *ROW)])
    time.sleep(HOLD_S)
    held = app.snap("held")
    app.browser.touch("touchEnd", [])
    released = app.snap("released")
    verdict(changed(idle, held) > MENU_PIXELS, "a long press opens the menu (%d px)" % changed(idle, held))
    verdict(changed(idle, released) > MENU_PIXELS, "and it stays open when the finger lifts")


def main():
    site, shots = sys.argv[1], sys.argv[2]
    os.makedirs(shots, exist_ok=True)
    server = StaticServer(os.path.abspath(site))
    try:
        with AppPage(server, "context", SIZE, shots) as app:
            idle = right_click(app)
            keyboard(app, idle)
            click_entry(app)
            long_press(app, close_menu(app))
            verdict(not app.browser.errors, "no script error %s" % app.browser.errors[:2])
    finally:
        server.close()
    report.finish()


main()
