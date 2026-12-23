#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/servicecheck.py -- the services demo (examples/fui_apps/svcdemo) in a headless Chromium:
# open, save, copy, paste, message, confirm, each proven on the browser's side and on the page.
#
# Usage: servicecheck.py <site with svcdemo.html + .wasm> <dir for pictures>
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import StaticServer  # noqa: E402
from page import AppPage, changed  # noqa: E402
from report import Report  # noqa: E402

SIZE = (640, 520)
# button centres in the order svcdemo/main.fi adds them; "Open many" (320, 208) is not driven here
OPEN, SAVE, COPY, PASTE = (320, 162), (320, 254), (320, 300), (320, 346)
MESSAGE, CONFIRM = (320, 392), (320, 438)
# the two text lines under the title: what happened, and with what
STATUS, DETAIL = (0, 68, 640, 100), (0, 106, 640, 136)
# what the demo saves (SAVE_NAME, SAVE_TEXT, the clipboard text in svcdemo/main.fi)
SAVED_NAME, SAVED_TEXT, COPIED = "svcdemo.txt", "saved by svcdemo", "copied by svcdemo"
# Headless Chromium lets a page write the clipboard but refuses every read, whatever is granted: the
# reading half is a stand-in that answers with the last text written (the real writeText still runs).
CLIPBOARD_STAND_IN = """
(() => {
    const write = navigator.clipboard.writeText.bind(navigator.clipboard);
    window.clipText = '';
    navigator.clipboard.writeText = (t) => { window.clipText = t; return write(t); };
    navigator.clipboard.readText = () => Promise.resolve(window.clipText);
})();
"""
report = Report("servicecheck")
verdict = report.verdict


def read_text(path):
    with open(path) as f:
        return f.read()


def save(app, downloads):
    start = app.snap("start")
    app.click(*SAVE)
    path = os.path.join(downloads, SAVED_NAME)
    got = app.browser.wait_until(lambda: os.path.exists(path))
    verdict(got and read_text(path) == SAVED_TEXT, "save: the browser downloads %s with the text" % SAVED_NAME)
    saved = app.snap("saved")
    verdict(changed(start, saved, STATUS) > 0, "save: the page says so")
    return saved


def open_file(app, work, saved):
    # the file holds its own name, which is what "saved" left in the detail line: same text, same pixels
    path = os.path.join(work, SAVED_NAME)
    with open(path, "w") as f:
        f.write(SAVED_NAME)
    app.browser.intercept_file_chooser()
    app.click(*OPEN)
    verdict(app.browser.choose_file(path), "open: the browser's file picker appears")
    opened = app.snap("opened")
    verdict(changed(saved, opened, STATUS) > 0 and changed(saved, opened, DETAIL) == 0,
            "open: the page shows the content of the chosen file")


def clipboard(app):
    app.click(*COPY)
    copied = app.snap("copied")
    text = app.browser.js("window.clipText")
    verdict(text == COPIED, "copy: the page hands %r to the browser's clipboard" % text)
    app.browser.js("window.clipText = 'from outside'")
    app.click(*PASTE)
    pasted = app.snap("pasted")
    verdict(changed(copied, pasted, DETAIL) > 0, "paste: foreign clipboard text shows up")
    app.browser.js("window.clipText = '%s'" % COPIED)
    app.click(*PASTE)
    again = app.snap("pasted-own")
    verdict(changed(copied, again, DETAIL) == 0, "paste: exactly the clipboard's text is shown")


def dialogs(app):
    app.click(*MESSAGE)
    heard = app.browser.dialogs[-1:] == ["Services demo\n\nHello from svcdemo"]
    verdict(heard, "message: an alert with title and text %s" % app.browser.dialogs[-1:])
    app.click(*CONFIRM)
    yes = app.snap("confirm-yes")
    app.browser.dialog_answer = False
    app.click(*CONFIRM)
    no = app.snap("confirm-no")
    verdict(app.browser.dialogs[-1:] == ["Services demo\n\nProceed?"], "confirm: the question is asked")
    verdict(changed(yes, no, STATUS) > 0, "confirm: yes and no give different answers")


def main():
    site, shots = sys.argv[1], sys.argv[2]
    os.makedirs(shots, exist_ok=True)
    server = StaticServer(os.path.abspath(site))
    try:
        with tempfile.TemporaryDirectory() as work:
            downloads = os.path.join(work, "downloads")
            with AppPage(server, "svcdemo", SIZE, shots, download_dir=downloads,
                         init_script=CLIPBOARD_STAND_IN) as app:
                open_file(app, work, save(app, downloads))
                clipboard(app)
                dialogs(app)
                verdict(not app.browser.errors, "no script error %s" % app.browser.errors[:2])
    finally:
        server.close()
    report.finish()


main()
