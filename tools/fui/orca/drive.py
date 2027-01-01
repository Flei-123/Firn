#!/usr/bin/env python3
"""Operates the atspilive window with the keyboard and checks what a real Orca would say.
Orca writes every utterance to its debug log as `SPEECH OUTPUT: '...'`; no audio is needed.
usage: drive.py <out-dir>; the expected window is tools/fui/atspilive_main.fi with FUI_ATSPI_EXTRA=1."""
import re
import subprocess
import sys
import time

OUT = sys.argv[1]
SPEECH = re.compile(r"SPEECH OUTPUT: '(.*?)' \{")
# Orca echoes the key before it speaks what the key did
ECHO = re.compile(r"^(tab|space|shift|left shift|down|left)$")
# a loaded build server needs seconds per Orca event
WAIT = 60.0
MAX_TABS = 30
bad = 0


class Log:
    def __init__(self, path):
        self.file = open(path, encoding="utf-8", errors="replace")
        self.tail = ""

    def new_speech(self):
        lines = (self.tail + self.file.read()).split("\n")
        self.tail = lines.pop()
        return [m.group(1) for m in map(SPEECH.search, lines) if m]


def xdotool(*args):
    return subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=30).stdout.split()


def settle(log, quiet=3.0):
    """Everything said until Orca has been silent for `quiet` seconds."""
    said, last, end = [], time.time(), time.time() + WAIT
    while time.time() < end and time.time() - last < quiet:
        fresh = log.new_speech()
        if fresh:
            said, last = said + fresh, time.time()
        time.sleep(0.1)
    return said


def hear(log, want, said):
    end = time.time() + WAIT
    while time.time() < end:
        said += log.new_speech()
        if re.search(want, " | ".join(said), re.I):
            return True
        time.sleep(0.1)
    return False


def report(ok, what, said):
    global bad
    bad += not ok
    print(("  ok    " if ok else "  WRONG ") + what + "\n          said: " + " | ".join(said), flush=True)


def step(log, what, want, *action):
    settle(log)
    xdotool(*action)
    said = []
    report(hear(log, want, said), what, said)
    return said


def press_tab(log, *keys):
    """Presses Tab and returns what was said once something beyond the key echo came."""
    settle(log)
    xdotool("key", *keys)
    said, end = [], time.time() + WAIT
    while time.time() < end and all(ECHO.match(line) for line in said):
        said += log.new_speech()
        time.sleep(0.1)
    return said + settle(log)


def tab_to(log, what, want):
    for _ in range(MAX_TABS):
        said = press_tab(log, "Tab")
        if re.search(want, " | ".join(said), re.I):
            report(True, what, said)
            return said
    report(False, what + " (not reached with Tab)", [])
    return []


def main():
    # nothing is discarded before the first check: the window may have the focus, and Orca may have
    # said so, before this script starts
    log = Log(OUT + "/orca.log")
    win = xdotool("search", "--sync", "--name", "Settings")[0]
    xdotool("windowfocus", "--sync", win)
    said = []
    report(hear(log, r"Settings frame", said), "window takes the focus", said)
    # Orca looks the focus up itself on the first key after a window takes it, and then says nothing
    # about the focus event that follows: go to the second control and come back
    press_tab(log, "Tab")
    press_tab(log, "Tab")
    said = press_tab(log, "shift+Tab")
    report(re.search(r"Dark mode.*check box.*not checked", " | ".join(said), re.I) is not None,
           "shift+Tab reaches the check box", said)
    said = step(log, "space checks it", r"(?<!not )checked", "key", "space")
    report(hear(log, r"Action done", said), "the announcement after the action is spoken", said)

    tab_to(log, "text field is named", r"Search")
    xdotool("type", "--delay", "200", "hello")
    step(log, "caret left reads the character", r"(^|\| )o($| \|)", "key", "Left")
    tab_to(log, "virtual list is named with its whole length", r"Big list.*50 items")
    step(log, "arrow down speaks the first row and its description", r"Row 00.*ready to send", "key", "Down")
    step(log, "arrow down speaks the next row", r"Row 01", "key", "Down")
    tab_to(log, "table is entered", r"People|Anna")
    step(log, "arrow down speaks the first table row", r"Anna", "key", "Down")
    step(log, "arrow down speaks the next table row", r"Bruno", "key", "Down")
    said = tab_to(log, "password field is named", r"Password")
    xdotool("type", "--delay", "200", "zq")
    said = said + settle(log, 8.0)
    report(not re.search(r"hunter2|(^|\| )[zq]($| \|)", " | ".join(said)), "neither the password nor what is typed is spoken", said)

    print("ORCA TEST " + ("PASSED" if bad == 0 else "FAILED (%d)" % bad))
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
