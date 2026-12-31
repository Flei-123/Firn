#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/fui/toastlive.py -- toasts in windows of their own on a real X server
# (roadmap r172): tools/fui/toastlive/main.fi has a 300 x 170 window, its stack of
# toasts is wider and taller; openbox joins at the end to minimise it. Windows build (.exe) under wine, see livewin.py.
#
#     python3 tools/fui/toastlive.py <toastlive program> <proof folder>
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import livewin

PLACE = (500, 400)
MOVED = (600, 450)

live = livewin.LiveWindow(sys.argv[1], sys.argv[2], "Toasts", place=PLACE)
chk, xdo = live.chk, live.xdo


def shot():
    """The whole screen: the toasts reach left of and above the window."""
    return live.xlive.capture(live.disp, live.proof, "toast-probe")


def await_screen(name, pred, hold=2):
    img, _ = live.xlive.wait_until(shot, pred, None, 20.0, 5.0, hold)
    img.save(os.path.join(live.proof, name + ".png"))
    return img


def window_size():
    """The window's size in device pixels: X11 scales it, wine does not."""
    words = tool("getwindowgeometry", tool("search", "--onlyvisible", "--name", "Toasts")[0])
    w, h = words[words.index("Geometry:") + 1].split("x")
    return int(w), int(h)


def around(origin):
    """""(left of the window, above the window, the bar of the program)."""
    x, y = origin
    return ((x - 96, y, x, y + 154), (x, y - 22, x + 284, y), (x, y + HEIGHT - 12, x + 120, y + HEIGHT))


def click_screen(x, y):
    # xdo() adds the window's origin to mousemove
    xdo("mousemove", str(x - live.origin[0]), str(y - live.origin[1]))
    time.sleep(0.2)
    xdo("click", "1")


def tool(*args):
    return subprocess.run(["xdotool"] + list(args), env=live.env, capture_output=True, text=True).stdout.split()


def move_window(at):
    win = tool("search", "--onlyvisible", "--name", "Toasts")[0]
    tool("windowmove", "--sync", win, str(at[0]), str(at[1]))
    pos = tool("getwindowgeometry", win)
    at = pos[pos.index("Position:") + 1].split(",")
    live.origin = (int(at[0]), int(at[1]))


print("== toasts in windows of their own (Xvfb %s) ==" % live.disp)
# wine keeps its own idea of where a fresh window is: start where it came up
home = live.origin
WIDTH, HEIGHT = window_size()
left, above, bar = around(live.origin)
live.settle()
A = shot()
focus = tool("getwindowfocus")

xdo("key", "s")
B = await_screen("toast-1-stack", lambda i: live.diff(A, i, left) > 2000)
live.settle()
B = shot()
B.save(os.path.join(live.proof, "toast-1-stack.png"))
chk("the toasts reach left of the window", live.diff(A, B, left) > 2000, "%d px" % live.diff(A, B, left))
chk("... and above it", live.diff(A, B, above) > 1000, "%d px" % live.diff(A, B, above))
chk("they take no focus", tool("getwindowfocus") == focus)

x, y = live.origin
# the margin right of the stack
click_screen(x + WIDTH - 6, y + 90)
C = await_screen("toast-2-beside", lambda i: live.diff(B, i, bar) > 50)
chk("a click beside them reaches the program", live.diff(B, C, bar) > 50)

# the body of the middle toast, left of the window
click_screen(x - 70, y + HEIGHT - 104)
D = await_screen("toast-3-body", lambda i: live.diff(C, i, bar) > 50)
chk("a click on a toast outside the window reaches it", live.diff(C, D, bar) > 50)

# the close button of the top toast, above the window
click_screen(x + WIDTH - 38, y - 10)
E = await_screen("toast-4-closed", lambda i: live.diff(D, i, above) > 1000)
chk("its close button above the window dismisses it", live.diff(D, E, above) > 1000)

move_window(MOVED)
left2, above2, bar2 = around(live.origin)
F = await_screen("toast-5-moved", lambda i: live.diff(A, i, left2) > 1000)
chk("the toasts follow the window", live.diff(A, F, left2) > 1000, "%d px" % live.diff(A, F, left2))

move_window(home)
x, y = live.origin
# dismiss the two that stay, each by its close button (the lower one slides down)
for _ in range(2):
    click_screen(x + WIDTH - 38, y + HEIGHT - 40)
    time.sleep(0.8)
G = await_screen("toast-6-empty", lambda i: live.diff(A, i, left) < 50)
chk("dismissed toasts leave no window behind", live.diff(A, G, left) < 50)

xdo("key", "t")
# one capture proves it: on a loaded machine a second one may come after the toast has left
H = await_screen("toast-7-brief", lambda i: live.diff(A, i, left) > 500, hold=1)
chk("a timed toast appears", live.diff(A, H, left) > 500)
I = await_screen("toast-8-timed-out", lambda i: live.diff(A, i, left) < 50)
chk("... and goes by itself", live.diff(A, I, left) < 50)

xdo("key", "s")
await_screen("toast-9-again", lambda i: live.diff(A, i, left) > 2000)

# a modal dialog: the stack goes back into the page, under it (WIDTH is 300 points)
x, y = live.origin
scale = WIDTH / 300.0
xdo("key", "m")
K = await_screen("toast-9m-dialog", lambda i: live.diff(A, i, left) < 50)
chk("an open dialog takes the toasts back into the window", live.diff(A, K, left) < 50, "%d px" % live.diff(A, K, left))
# the dialog's close button, where a floating toast lay
click_screen(x + WIDTH - int(60 * scale), y + int(60 * scale))
L = await_screen("toast-9n-dialog-closed", lambda i: live.diff(A, i, left) > 2000)
chk("its close button is reachable, then the toasts float again", live.diff(A, L, left) > 2000,
    "%d px" % live.diff(A, L, left))

if live.start_wm():
    win = tool("search", "--onlyvisible", "--name", "Toasts")[0]
    tool("windowminimize", "--sync", win)
    M = await_screen("toast-9a-minimised", lambda i: live.diff(A, i, left) < 50)
    chk("a minimised window takes its toasts along", live.diff(A, M, left) < 50, "%d px" % live.diff(A, M, left))
    tool("windowmap", "--sync", win)
    tool("windowactivate", "--sync", win)
    # the window manager put a frame around the window: ask where it is now
    move_window(home)
    left3 = around(live.origin)[0]
    R = await_screen("toast-9b-restored", lambda i: live.diff(A, i, left3) > 2000)
    chk("... and they come back with it", live.diff(A, R, left3) > 2000, "%d px" % live.diff(A, R, left3))
else:
    print("  SKIP: no window manager (openbox) -- minimising not checked")
xdo("key", "q")
try:
    live.app.wait(10)
except subprocess.TimeoutExpired:
    pass
chk("the program ends", live.app.poll() == 0, "exit %s" % live.app.returncode)
J = await_screen("toast-10-gone", lambda i: live.diff(A, i, left) < 50)
chk("its toasts go with it", live.diff(A, J, left) < 50)
live.finish("TOASTLIVE")
