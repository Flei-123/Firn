#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""A running fUi window follows the user's theme (lib/fui/themeio/themefollow.fi).

Usage: themelive.py <form binary>   (examples/fui_apps/form; needs Xvfb, xwd, xdotool, Pillow)

The folder of the run is its own FUI_THEME_DIR. The test switches `active` from
outside, as another program would, and waits for the window to repaint.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import x11drv  # noqa: E402

NORD_BASE = (0x2E, 0x34, 0x40)
SOLARIZED_BASE = (0xEE, 0xE8, 0xD5)
IDLE_SECONDS = 3.0
# A window that follows a folder wakes twice a second to stat two files.
IDLE_TICK_LIMIT = 15

failures = []


def check(name, ok):
    print("  %-52s %s" % (name, "OK" if ok else "FAIL"))
    if not ok:
        failures.append(name)


def background(image):
    return max(image.getcolors(1 << 20))[1]


def switch(folder, theme_id):
    temp = os.path.join(folder, "active.new")
    with open(temp, "w") as f:
        f.write(theme_id)
    os.replace(temp, os.path.join(folder, "active"))


def start(binary, server, folder):
    env = dict(server.env, FUI_THEME_DIR=folder)
    program = subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    x11drv.watch(program)
    return program, server.find_window("Form")


def stop(program):
    program.terminate()
    program.wait()


def color_when(server, window, folder, want):
    """The background colour of the first picture that satisfies want (else the last one)."""
    take = lambda: server.shot(window, os.path.join(folder, "shot.png"))
    return background(x11drv.picture_when(take, lambda image: want(background(image))))


def follow(server, window, folder, program):
    x11drv.settle(1.0)
    first = color_when(server, window, folder, lambda c: True)
    switch(folder, "nord")
    check("nord appears in the running window",
          color_when(server, window, folder, lambda c: c == NORD_BASE) == NORD_BASE)
    switch(folder, "solarized-light")
    check("a second switch appears too",
          color_when(server, window, folder, lambda c: c == SOLARIZED_BASE) == SOLARIZED_BASE)
    switch(folder, "")
    check("no theme gives the app's own look back", color_when(server, window, folder, lambda c: c == first) == first)
    x11drv.settle(1.0)
    ticks = x11drv.cpu_ticks(program.pid)
    time.sleep(IDLE_SECONDS)
    used = x11drv.cpu_ticks(program.pid) - ticks
    print("  idle CPU ticks in %.0f s: %d" % (IDLE_SECONDS, used))
    check("following costs next to nothing", used <= IDLE_TICK_LIMIT)


def main():
    missing = x11drv.missing_tools()
    if missing:
        print("  SKIP: missing", " ".join(missing))
        return 0
    work = tempfile.mkdtemp()
    server = x11drv.Server(1280, 800)
    program = None
    try:
        program, window = start(sys.argv[1], server, work)
        check("the window opens", window != 0)
        follow(server, window, work, program)
        stop(program)
        switch(work, "nord")
        program, window = start(sys.argv[1], server, work)
        check("a program started later opens in the theme",
              color_when(server, window, work, lambda c: c == NORD_BASE) == NORD_BASE)
    finally:
        if program:
            stop(program)
        server.close()
        shutil.rmtree(work, ignore_errors=True)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
