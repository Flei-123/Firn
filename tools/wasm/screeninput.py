#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/screeninput.py -- the screen apps (examples/fui_apps) operated in a headless Chromium:
# click, type, wheel, Tab focus and a right click. Registry: SCENARIOS, one function per app.
# Coordinates are those of the 1100 x 700 picture that tools/wasm/screenapps.sh compares.
#
# Usage: screeninput.py <site with <app>.html + .wasm> <dir for pictures> [app ...]
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import StaticServer  # noqa: E402
from page import AppPage, changed  # noqa: E402
from report import Report  # noqa: E402

SIZE = (1100, 700)
report = Report("screeninput")


def check(app, ok, text):
    report.verdict(ok, "%s: %s" % (app.name, text))


def right_click_is_inert(app, x, y, what, box=None):
    """No screen app has a context menu: as natively the right button operates nothing."""
    before, after, kept = app.right_click(x, y)
    check(app, changed(before, after, box) == 0, "right click on %s operates nothing" % what)
    check(app, kept == "false", "right click: the browser's own menu appears (%s)" % kept)


def tab_shows_focus(app):
    start = app.snap("before-tab")
    app.tab()
    check(app, changed(start, app.snap("tab")) > 0, "the first Tab draws a focus ring")


def settings(app):
    content = (240, 0, 1100, 700)
    home = app.snap("home")
    app.click(68, 160)
    account = app.snap("account")
    check(app, changed(home, account, content) > 1000, "click on 'Account' shows that page")
    username = (800, 90, 1070, 132)
    app.click(1000, 110)
    focused = app.snap("field")
    app.browser.type_text("x")
    check(app, changed(focused, app.snap("typed"), username) > 0, "typing changes the user name field")
    app.click(68, 82)
    back = app.snap("back")
    check(app, changed(home, back, content) == 0, "click on 'General' brings the first page back")
    right_click_is_inert(app, 1014, 330, "a toggle")
    app.click(1014, 330)
    check(app, changed(back, app.snap("toggled"), (980, 310, 1050, 350)) > 0, "a left click flips that toggle")
    tab_shows_focus(app)


def notes(app):
    editor = (232, 0, 662, 700)
    start = app.snap("start")
    app.browser.mouse("mouseMoved", 450, 400)
    app.browser.wheel(450, 400, dy=300)
    scrolled = app.snap("scrolled")
    check(app, changed(start, scrolled, editor) > 1000, "the wheel scrolls the editor")
    app.browser.wheel(450, 400, dy=-300)
    check(app, changed(start, app.snap("scrolled-back"), editor) == 0, "and back to the same picture")
    app.click(420, 56)
    focused = app.snap("focused")
    app.browser.type_text("zz")
    typed = app.snap("typed")
    check(app, changed(focused, typed, editor) > 0, "typing changes the editor")
    check(app, changed(focused, typed, (670, 0, 1100, 700)) > 0, "and the Markdown preview follows")
    tab_shows_focus(app)
    right_click_is_inert(app, 65, 135, "another note")


def dash(app):
    start = app.snap("start")
    right_click_is_inert(app, 929, 43, "the '7d' segment")
    app.click(929, 43)
    check(app, changed(start, app.snap("7d")) > 1000, "a left click on '7d' changes the dashboard")


def chat(app):
    messages = (301, 72, 1099, 632)
    start = app.snap("start")
    app.browser.mouse("mouseMoved", 700, 300)
    app.browser.wheel(700, 300, dy=-300)
    older = app.snap("older")
    check(app, changed(start, older, messages) > 1000, "the wheel scrolls to older messages")
    app.browser.wheel(700, 300, dy=300)
    check(app, changed(start, app.snap("newest"), messages) == 0, "and back to the same picture")
    right_click_is_inert(app, 119, 163, "another contact")
    app.click(652, 666)
    empty = app.snap("empty")
    app.browser.type_text("hello")
    typed = app.snap("typed")
    check(app, changed(empty, typed, (322, 648, 984, 685)) > 0, "typing fills the message field")
    app.browser.key("Enter", "Enter", 13)
    check(app, changed(typed, app.snap("sent"), messages) > 500, "Enter sends the message")
    tab_shows_focus(app)


def form(app):
    first, last = (266, 299, 542, 337), (558, 299, 834, 337)
    app.click(404, 318)
    focused = app.snap("focused")
    app.browser.type_text("abcdef")
    typed = app.snap("typed")
    check(app, changed(focused, typed, first) > 0, "typing fills 'First name'")
    app.click(282, 318)
    app.browser.type_text("X")
    check(app, changed(typed, app.snap("caret"), first) > 0, "a click at the start of the text moves the caret")
    app.tab()
    moved = app.snap("tab")
    app.browser.type_text("zz")
    after = app.snap("typed-last")
    check(app, changed(moved, after, last) > 0 and changed(moved, after, first) == 0,
          "Tab moves the focus to 'Last name' and typing lands there")
    # the step bar and title only: the caret of the focused field blinks
    right_click_is_inert(app, 787, 515, "'Next'", box=(231, 136, 869, 280))


def gallery(app):
    start = app.snap("start")
    app.click(1063, 667)
    flipped = changed(start, app.snap("theme"))
    # the whole page changes its colours, not only the icon of the button
    check(app, flipped > 200000, "the first click on the theme button switches the theme (%d px)" % flipped)


SCENARIOS = {"settings": settings, "notes": notes, "dash": dash, "chat": chat, "form": form, "gallery": gallery}


def main():
    site, shots = sys.argv[1], sys.argv[2]
    os.makedirs(shots, exist_ok=True)
    server = StaticServer(os.path.abspath(site))
    try:
        for name in sys.argv[3:] or SCENARIOS:
            with AppPage(server, name, SIZE, shots) as app:
                SCENARIOS[name](app)
                check(app, not app.browser.errors, "no script error %s" % app.browser.errors[:2])
    finally:
        server.close()
    report.finish()


main()
