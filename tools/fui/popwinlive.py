#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/fui/popwinlive.py -- the tooltip and the drop-down list on a real X server
# (roadmap r172): tools/fui/popwinlive/main.fi has a 420 x 240 window, both reach
# outside it. Windows build (.exe) under wine, see livewin.py.
#
#     python3 tools/fui/popwinlive.py <popwinlive program> <proof folder>
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import livewin

# away from the screen's corner: a click in a popup has to be translated by the window's origin
live = livewin.LiveWindow(sys.argv[1], sys.argv[2], "Popups", place=(104, 123))
chk, xdo, await_state, diff = live.chk, live.xdo, live.await_state, live.diff

RIGHT_OF_WINDOW = (450, 0, 800, 130)
BELOW_WINDOW = (0, 265, 700, 620)
HELP = (218, 83)
NUMBER = (218, 166)
LABEL = (110, 112, 330, 138)
CHOSEN = (125, 151, 250, 181)


def click_at(x, y):
    xdo("mousemove", str(x), str(y))
    time.sleep(0.1)
    xdo("click", "1")


def window_id(*query):
    out = subprocess.run(["xdotool", "search"] + list(query), env=live.env, capture_output=True, text=True)
    return out.stdout.split()[0]


def open_list(ref, name):
    click_at(*NUMBER)
    return await_state(name, lambda i: diff(ref, i, BELOW_WINDOW) > 1500)


print("== tooltip and drop-down list in windows of their own (Xvfb %s) ==" % live.disp)
A = live.first_picture("pop-0-closed", (0, 0, 420, 240))

xdo("mousemove", str(HELP[0]), str(HELP[1]))
B = await_state("pop-1-tooltip", lambda i: diff(A, i, RIGHT_OF_WINDOW) > 300)
n = diff(A, B, RIGHT_OF_WINDOW)
chk("the tooltip reaches past the right edge of the window", n > 300, "%d px" % n)
xdo("mousemove", "20", "220")
C = await_state("pop-2-tooltip-gone", lambda i: diff(A, i, RIGHT_OF_WINDOW) < 50)
chk("... and its window goes with the pointer", diff(A, C, RIGHT_OF_WINDOW) < 50)

D = open_list(A, "pop-3-list")
n = diff(A, D, BELOW_WINDOW)
chk("the drop-down list reaches below the window", n > 1500, "%d px" % n)
xdo("key", "Escape")
E = await_state("pop-4-escaped", lambda i: diff(A, i, BELOW_WINDOW) < 50)
chk("Esc closes it", diff(A, E, BELOW_WINDOW) < 50)

open_list(A, "pop-5-list")
xdo("key", "End")
time.sleep(0.2)
xdo("key", "Return")
F = await_state("pop-6-keyboard", lambda i: diff(A, i, BELOW_WINDOW) < 50 and diff(A, i, LABEL) > 40)
chk("End + Enter chooses the last entry: the label changed", diff(A, F, LABEL) > 40)

xdo("key", "Escape")
G = live.settle()
open_list(G, "pop-7-list")
# the fourth row lies outside the program's window
click_at(NUMBER[0], 299)
H = await_state("pop-8-picked", lambda i: diff(A, i, BELOW_WINDOW) < 50 and diff(G, i, CHOSEN) > 40)
chk("a click on a row outside the window chooses it", diff(G, H, CHOSEN) > 40)
chk("... and closes the list", diff(A, H, BELOW_WINDOW) < 50)

open_list(live.settle(), "pop-9-list")
if live.wine:
    print("  NOT TESTED wine: a click on the empty screen (no window manager, no activation change)")
    xdo("key", "Escape")
else:
    click_at(800, 600)
    I = await_state("pop-10-outside", lambda i: diff(A, i, BELOW_WINDOW) < 50)
    chk("a click on the empty screen closes the list", diff(A, I, BELOW_WINDOW) < 50)

if not live.wine:
    xdo("windowfocus", window_id("--name", "Popups"))
    open_list(live.settle(), "pop-11-list")
    # the focus goes to the root window: the program's window loses it
    xdo("windowfocus", window_id("--maxdepth", "0", "--name", ""))
    J = await_state("pop-12-unfocused", lambda i: diff(A, i, BELOW_WINDOW) < 50)
    chk("the list closes when the window loses the focus", diff(A, J, BELOW_WINDOW) < 50)

chk("the program is still running", live.app.poll() is None)
live.finish("POPWINLIVE")
