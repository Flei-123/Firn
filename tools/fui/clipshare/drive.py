# SPDX-License-Identifier: MPL-2.0
"""Copy and paste between two running fui.app programs and a foreign X client (xclip).

    python3 -I drive.py <binary of main.fi> <scratch dir>

A *.exe is run under Wine (WINEPREFIX from the caller), which bridges its clipboard to the X selection.
"""
import os
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import x11drv  # noqa: E402

ENTRY, AREA, PASSWORD = 0, 1, 2
ENTRY_CAP = 256          # app_state.TEXT_CAP: a one-line app field holds this many octets
WAIT_S = 8.0
WINE = "/usr/lib/wine/wine64"
BAD = []


def check(ok, what):
    print("  %s %s" % ("ok   " if ok else "WRONG", what), flush=True)
    if not ok:
        BAD.append(what)


class App:
    def __init__(self, server, binary, scratch, name, at_x):
        self.server = server
        self.command = os.path.join(scratch, name + ".cmd")
        open(self.command, "w").close()
        self.fields = {ENTRY: "", AREA: "", PASSWORD: ""}
        self.boxes = {}
        self.answers = []
        self.ready = threading.Event()
        before = set(server.xdo("search", "--name", "^Clipshare$").split())
        command, seen_as = [binary], self.command
        if binary.endswith(".exe"):
            command, seen_as = [WINE, binary], "Z:" + self.command
        self.proc = subprocess.Popen(command, env=dict(server.env, CLIP_CMD=seen_as),
                                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        x11drv.watch(self.proc)
        threading.Thread(target=self._read, daemon=True).start()
        if not self.ready.wait(240):  # a cold Wine takes minutes on a loaded machine
            raise SystemExit("clipshare: %s did not come up" % name)
        self.window = x11drv.wait_for(
            lambda: set(server.xdo("search", "--name", "^Clipshare$").split()) - before, 30).pop()
        server.xdo("windowmove", self.window, str(at_x), "0")

    def _read(self):
        for raw in self.proc.stdout:
            parts = raw.decode(errors="replace").split()
            if len(parts) < 2 or parts[0] != "CLIP":
                continue
            parts = parts[1:]
            if parts[0] == "BOX":
                self.boxes[int(parts[1])] = (int(parts[2]), int(parts[3]))
            elif parts[0] == "F":
                data = bytes.fromhex(parts[2]) if len(parts) > 2 else b""
                self.fields[int(parts[1])] = data.decode(errors="replace")
            elif parts[0] == "CMD":
                self.answers.append(parts[1])
            elif parts[0] == "READY":
                self.ready.set()

    def click(self, field, button=1):
        self.server.focus(self.window)
        x, y = self.boxes[field]
        self.server.xdo("mousemove", "--window", self.window, str(x), str(y))
        self.server.xdo("click", str(button))
        time.sleep(0.2)

    def keys(self, *names):
        self.server.key(*names)

    def type(self, text):
        self.server.type_text(text)

    def holds(self, field, text):
        """Waits for the field to hold `text`; the last value stays readable in self.fields."""
        end = time.time() + WAIT_S
        while time.time() < end and self.fields[field] != text:
            time.sleep(0.05)
        return self.fields[field] == text

    def clear(self, field):
        self.click(field)
        self.keys("ctrl+a", "Delete")
        self.holds(field, "")

    def put(self, field, text):
        self.clear(field)
        self.type(text)
        self.holds(field, text)

    def screen_reader(self, op):
        count = len(self.answers)
        with open(self.command, "w") as f:
            f.write(op)
        x11drv.wait_for(lambda: len(self.answers) > count, WAIT_S)
        return self.answers[count] if len(self.answers) > count else "no answer"

    def close(self):
        self.proc.kill()
        self.proc.wait()


class Foreign:
    """xclip: a client of the X clipboard that knows nothing about Firn."""

    def __init__(self, server):
        self.server = server

    def copy(self, text):
        self.server.set_clipboard(text)

    def paste(self):
        try:
            r = subprocess.run(["xclip", "-selection", "clipboard", "-o"], env=self.server.env,
                               capture_output=True, timeout=WAIT_S)
        except subprocess.TimeoutExpired:
            return None
        return r.stdout.decode(errors="replace")


def between_programs(a, b, other):
    print("between two programs")
    text = "alpha äöü € 😀"
    a.put(ENTRY, "alpha ")
    other.copy(text)
    a.clear(ENTRY)
    a.keys("ctrl+v")
    check(a.holds(ENTRY, text), "xclip -> A: Ctrl+V takes a foreign text (UTF-8)")
    text = "typed in a"
    a.put(ENTRY, text)
    other.copy("stale")
    a.keys("ctrl+a", "ctrl+c")
    check(other.paste() == text, "A -> xclip: Ctrl+C is readable by a foreign client")
    b.clear(ENTRY)
    b.keys("ctrl+v")
    check(b.holds(ENTRY, text), "A -> B: Ctrl+C in A, Ctrl+V in B")
    b.put(ENTRY, "from b")
    b.keys("ctrl+a", "ctrl+x")
    check(b.holds(ENTRY, ""), "B: Ctrl+X empties the field")
    a.clear(ENTRY)
    a.keys("ctrl+v")
    check(a.holds(ENTRY, "from b"), "B -> A: Ctrl+X in B, Ctrl+V in A")


def several_lines(a, b, other):
    print("several lines")
    other.copy("one\ntwo\r\nthree")
    b.clear(AREA)
    b.keys("ctrl+v")
    check(b.holds(AREA, "one\ntwo\nthree"), "multi-line field keeps the lines (CR LF becomes LF)")
    b.keys("ctrl+a", "ctrl+c")
    check(other.paste() == "one\ntwo\nthree", "multi-line copy reaches a foreign client")
    a.clear(ENTRY)
    a.keys("ctrl+v")
    check(a.holds(ENTRY, "one two three"), "one-line field turns line breaks into spaces")


def large_texts(a, b, other):
    print("large texts")
    big = "längere Zeile €\n" * 400
    other.copy(big)
    b.clear(AREA)
    b.keys("ctrl+v")
    # the default text area holds 4 KB; what does not fit is cut at a character boundary
    held = b.fields[AREA] if x11drv.wait_for(lambda: b.fields[AREA] != "", WAIT_S) else ""
    check(big.startswith(held) and len(held.encode()) > 3000,
          "a large paste fills the text area up to its capacity (%d octets)" % len(held.encode()))
    other.copy("€" * 200)
    a.clear(ENTRY)
    a.keys("ctrl+v")
    fit = "€" * (ENTRY_CAP // 3)
    check(a.holds(ENTRY, fit), "a paste longer than the field is cut between characters")


def password(a, other):
    print("password field")
    other.copy("untouched")
    a.put(PASSWORD, "hunter2")
    a.keys("ctrl+a", "ctrl+c")
    check(other.paste() == "untouched", "Ctrl+C gives nothing out of a password field")
    a.keys("ctrl+x")
    time.sleep(0.5)
    check(other.paste() == "untouched" and a.fields[PASSWORD] == "hunter2",
          "Ctrl+X gives nothing out and keeps the password")
    other.copy("pasted secret")
    a.keys("ctrl+a", "ctrl+v")
    check(a.holds(PASSWORD, "pasted secret"), "Ctrl+V fills a password field")


def screen_reader(a, b, other):
    print("screen reader actions (app.text_clip)")
    a.put(ENTRY, "read aloud")
    other.copy("stale")
    check(a.screen_reader("c") == "ok" and other.paste() == "read aloud", "CopyText reaches a foreign client")
    other.copy("spoken ")
    check(a.screen_reader("p") == "ok" and a.holds(ENTRY, "spoken read aloud"), "PasteText takes a foreign text")


def context_menu(a, other):
    print("context menu")
    a.put(ENTRY, "by menu")
    other.copy("stale")
    a.keys("ctrl+a")
    a.click(ENTRY, button=3)
    a.keys("c")  # the mnemonics of the edit menu: Copy, Paste
    check(x11drv.wait_for(lambda: other.paste() == "by menu", WAIT_S), "menu Copy reaches a foreign client")
    other.copy("pasted by menu")
    a.keys("ctrl+a")
    a.click(ENTRY, button=3)
    a.keys("p")
    check(a.holds(ENTRY, "pasted by menu"), "menu Paste takes a foreign text")


def empty_clipboard(a, other):
    print("empty clipboard")
    a.put(ENTRY, "old copy")
    a.keys("ctrl+a", "ctrl+c")
    other.copy("")
    a.put(ENTRY, "stays")
    a.keys("ctrl+v")
    time.sleep(1.0)
    check(a.fields[ENTRY] == "stays", "an empty clipboard pastes nothing, not an older copy of this program")


def main(binary, scratch):
    server = x11drv.Server(1000, 600)
    apps = []
    try:
        a = App(server, binary, scratch, "a", 0)
        apps.append(a)
        b = App(server, binary, scratch, "b", 500)
        apps.append(b)
        other = Foreign(server)
        between_programs(a, b, other)
        several_lines(a, b, other)
        large_texts(a, b, other)
        password(a, other)
        screen_reader(a, b, other)
        context_menu(a, other)
        empty_clipboard(a, other)
    finally:
        for app in apps:
            app.close()
        server.close()
    print("clipshare: %d failed" % len(BAD))
    return 1 if BAD else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
