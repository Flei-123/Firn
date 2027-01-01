#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""The editor in real X11 windows: every question about unsaved changes, on every way to lose them.

Usage: python3 -I tools/fui/editor_live.py <editor binary> [shot dir]
The file pickers are played by a fake `zenity`; the question itself is drawn by the editor.
"""
import os
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import x11drv  # noqa: E402
from PIL import ImageChops  # noqa: E402
from Xlib import X, display, protocol  # noqa: E402

MAIN = "Editor"
EXTRA = r"Editor \(new window\)"
# the question and its two buttons repaint this many pixels; a caret or a few typed letters far fewer
DIALOG_PIXELS = 5000
bad = []


def check(ok, what):
    print("  %-5s %s" % ("ok" if ok else "WRONG", what), flush=True)
    if not ok:
        bad.append(what)


class Editor:
    def __init__(self, server, binary, work, shots):
        self.s = server
        self.shots = shots
        self.n = 0
        self.disk = os.path.join(work, "picked.txt")
        with open(self.disk, "w") as f:
            f.write("from disk\n")
        fake = os.path.join(work, "zenity")
        with open(fake, "w") as f:
            f.write("#!/bin/sh\necho '%s'\n" % self.disk)
        os.chmod(fake, 0o755)
        env = dict(server.env, HOME=work, XDG_CONFIG_HOME=work, XDG_DATA_HOME=work,
                   PATH=work + ":" + os.environ["PATH"], FIRN_DIALOG="zenity")
        data = os.path.abspath("examples/fui_apps/data")
        self.proc = subprocess.Popen([binary, "--data", data], env=env, cwd=work)
        self.d = display.Display(server.env["DISPLAY"])
        self.main = server.find_window(MAIN)

    def picture(self, wid):
        time.sleep(0.4)
        self.n += 1
        return self.s.shot(wid, os.path.join(self.shots, "%02d.png" % self.n))

    def keys(self, wid, *names):
        self.s.focus(wid)
        self.s.key(*names)
        time.sleep(0.3)

    def type(self, wid, text):
        self.s.focus(wid)
        self.s.type_text(text)
        time.sleep(0.3)

    def request_close(self, wid):
        window = self.d.create_resource_object("window", wid)
        event = protocol.event.ClientMessage(
            window=window, client_type=self.d.intern_atom("WM_PROTOCOLS"),
            data=(32, [self.d.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0]))
        window.send_event(event, event_mask=0)
        self.d.flush()
        time.sleep(0.6)

    def exists(self, title):
        return bool(self.s.xdo("search", "--name", "^%s$" % title).split())

    def asks(self, wid, before):
        diff = ImageChops.difference(before, self.picture(wid)).convert("L")
        changed = sum(diff.histogram()[4:])
        return changed > DIALOG_PIXELS

    def read_disk(self):
        with open(self.disk) as f:
            return f.read()

    def stop(self):
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()
        self.d.close()


def main_window_questions(e):
    w = e.main
    e.keys(w, "ctrl+Home")
    e.type(w, "dirty ")
    before = e.picture(w)
    e.keys(w, "ctrl+n")
    check(e.asks(w, before), "new: asks about the changes")
    e.keys(w, "Escape")
    check(not e.asks(w, before), "new: escape keeps the text")
    e.keys(w, "ctrl+o")
    check(e.asks(w, before), "open: asks about the changes")
    e.keys(w, "Return")
    e.keys(w, "ctrl+End")
    e.type(w, "added")
    e.keys(w, "ctrl+s")
    check(e.read_disk() == "from disk\nadded", "open + save: the picked file is loaded and written back")
    e.type(w, "!")
    before = e.picture(w)
    e.request_close(w)
    check(e.proc.poll() is None and e.asks(w, before), "close: a modified document asks first")
    e.keys(w, "Escape")
    check(e.proc.poll() is None and not e.asks(w, before), "close: escape keeps the editor")
    e.keys(w, "ctrl+s")


def second_window_questions(e):
    e.keys(e.main, "ctrl+shift+w")
    extra = e.s.find_window(EXTRA)
    check(extra != 0, "new window: opens")
    if not extra:
        return
    # no window manager: side by side, or one window hides the other
    e.s.xdo("windowmove", str(extra), "1200", "0")
    e.type(extra, "second")
    before = e.picture(extra)
    e.request_close(extra)
    check(e.exists(EXTRA) and e.asks(extra, before), "second window: closing it asks first")
    if not e.exists(EXTRA):
        return
    e.keys(extra, "Escape")
    check(e.exists(EXTRA) and not e.asks(extra, before), "second window: escape keeps it")
    before_main = e.picture(e.main)
    e.request_close(e.main)
    check(e.proc.poll() is None and e.asks(e.main, before_main),
          "close main: asks for the changes of the second window")
    e.keys(e.main, "Escape")
    e.request_close(extra)
    e.keys(extra, "Return")
    check(not e.exists(EXTRA) and e.proc.poll() is None, "second window: yes closes only this one")


def quit_questions(e):
    e.type(e.main, "?")
    e.request_close(e.main)
    e.keys(e.main, "Return")
    end = time.time() + 5
    while e.proc.poll() is None and time.time() < end:
        time.sleep(0.1)
    check(e.proc.poll() == 0, "close: yes ends the program")


def main():
    if x11drv.missing_tools():
        print("SKIP editor live: needs " + ", ".join(x11drv.missing_tools()))
        return 0
    binary = os.path.abspath(sys.argv[1])
    with tempfile.TemporaryDirectory() as work:
        shots = sys.argv[2] if len(sys.argv) > 2 else work
        os.makedirs(shots, exist_ok=True)
        server = x11drv.Server(2400, 800)
        editor = Editor(server, binary, work, shots)
        try:
            if editor.main:
                main_window_questions(editor)
                second_window_questions(editor)
                quit_questions(editor)
            else:
                check(False, "start: the window appears")
        finally:
            editor.stop()
            server.close()
    print("editor live: %s" % ("FAILED" if bad else "all checks passed"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
