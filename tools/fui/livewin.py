#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/fui/livewin.py -- one program in a real window on its own Xvfb, driven from
# outside with xdotool and judged by what the SERVER shows (xwd). Shared by the popup
# gates (ctxlive.py, popwinlive.py).
#
# A program ending in .exe is a Windows build: it runs under wine on the same kind of
# Xvfb. Wine puts the window at a place of its own, and a gate may ask for one (`place`),
# so every coordinate and screenshot is shifted by the window's origin.
# Without Xvfb / xdotool / xwd / PIL (/ wine): "SKIP", exit 0.
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)


def _skip_unless_able(wine):
    for tool in ("Xvfb", "xdotool", "xwd") + (("wine",) if wine else ()):
        if shutil.which(tool) is None:
            print("SKIP: no %s -- no real window in this run" % tool)
            sys.exit(0)
    try:
        import PIL  # noqa: F401
    except Exception:
        print("SKIP: no PIL (python3-pil) -- the pictures cannot be read")
        sys.exit(0)


class LiveWindow:
    def __init__(self, prog, proof, title, place=None):
        """title: the window's name; place: screen position to move the X11 window to."""
        self.wine = prog.endswith(".exe")
        _skip_unless_able(self.wine)
        import xlive
        self.xlive = xlive
        self.proof = proof
        os.makedirs(proof, exist_ok=True)
        self.origin = (0, 0)
        self.bad = 0
        self.total = 0
        self.xvfb, self.disp = xlive.start_xvfb()
        self.env = dict(os.environ, DISPLAY=self.disp)
        cmd = [prog]
        if self.wine:
            self._boot_wine()
            cmd = ["wine", prog]
        self.wm = None
        self.app = subprocess.Popen(cmd, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        if self.wine or place:
            self._find_window(title, None if self.wine else place)

    def _boot_wine(self):
        prefix = tempfile.mkdtemp(prefix="livewin-wine-")
        self.env = dict(self.env, WINEPREFIX=prefix, WINEDEBUG="-all")
        subprocess.run(["wineboot", "-i"], env=self.env, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, timeout=300)

    def _find_window(self, title, place):
        deadline = time.time() + 90
        while time.time() < deadline:
            time.sleep(0.5)
            found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", title], env=self.env,
                                   capture_output=True, text=True).stdout.split()
            if not found:
                continue
            if place:
                subprocess.run(["xdotool", "windowmove", "--sync", found[0], str(place[0]), str(place[1])],
                               env=self.env, check=False)
            geometry = subprocess.run(["xdotool", "getwindowgeometry", found[0]], env=self.env,
                                      capture_output=True, text=True).stdout
            if "Position:" not in geometry:
                continue
            pos = geometry.split("Position:")[1].split()[0].split(",")
            self.origin = (int(pos[0]), int(pos[1]))
            subprocess.run(["xdotool", "windowfocus", found[0]], env=self.env, check=False)
            break
        print("  (window origin %d,%d)" % self.origin)

    def chk(self, text, ok, got="", want=""):
        self.total += 1
        if not ok:
            self.bad += 1
        print("  %-78s%s %s %s" % (text, "OK   " if ok else "WRONG", got, want), flush=True)

    def finish(self, name):
        """Print the verdict, take everything down, exit."""
        print("")
        print("%s %s (%d of %d)" % (name, "PASSED" if self.bad == 0 else "FAILED",
                                    self.total - self.bad, self.total))
        self.close()
        sys.exit(0 if self.bad == 0 else 1)

    def start_wm(self):
        """A window manager (openbox) on this display, for what only one does (minimise);
        false when none is installed."""
        if shutil.which("openbox") is None:
            return False
        self.wm = subprocess.Popen(["openbox"], env=self.env, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL)
        deadline = time.time() + 20
        while time.time() < deadline:
            check = subprocess.run(["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], env=self.env,
                                   capture_output=True, text=True).stdout
            if "window id" in check:
                return True
            time.sleep(0.2)
        return False

    def close(self):
        if self.wm:
            self.wm.terminate()
        self.app.terminate()
        try:
            self.app.wait(3)
        except Exception:
            self.app.kill()
        if self.wine:
            subprocess.run(["wineserver", "-k"], env=self.env, check=False)
            shutil.rmtree(self.env.get("WINEPREFIX", "/nonexistent-livewin"), ignore_errors=True)
        self.xvfb.terminate()
        try:
            self.xvfb.wait(3)
        except Exception:
            self.xvfb.kill()

    def xdo(self, *args):
        a = list(args)
        if a and a[0] == "mousemove" and len(a) >= 3:
            a[1] = str(int(a[1]) + self.origin[0])
            a[2] = str(int(a[2]) + self.origin[1])
        subprocess.run(["xdotool"] + a, env=self.env, check=False)

    def grab(self, name="live-probe"):
        img = self.xlive.capture(self.disp, self.proof, name)
        ox, oy = self.origin
        if ox or oy:
            from PIL import Image
            shifted = Image.new("RGB", img.size, (0, 0, 0))
            shifted.paste(img.crop((ox, oy, img.size[0], img.size[1])), (0, 0))
            img = shifted
        return img

    def await_state(self, name, pred, action=None, timeout=20.0, retry_after=5.0):
        img, _ = self.xlive.wait_until(self.grab, pred, action, timeout, retry_after)
        img.save(os.path.join(self.proof, name + ".png"))
        return img

    def diff(self, a, b, box):
        return self.xlive.count_diff(a, b, box)

    def settle(self, timeout=10.0):
        screen = (0, 0, self.xlive.SCREEN_W, self.xlive.SCREEN_H)
        prev = self.grab()
        deadline = time.time() + timeout
        while time.time() < deadline:
            time.sleep(0.3)
            cur = self.grab()
            if self.diff(prev, cur, screen) == 0:
                return cur
            prev = cur
        return prev

    def first_picture(self, name, box):
        """The window once it is up (the root is no longer black there)."""
        from PIL import Image
        black = Image.new("RGB", (self.xlive.SCREEN_W, self.xlive.SCREEN_H), (0, 0, 0))
        self.await_state(name, lambda i: self.diff(i, black, box) > 5000, timeout=45.0)
        if self.app.poll() is not None:
            self.chk("the program is running", False, "exit %s" % self.app.returncode,
                     self.app.stderr.read().decode()[:200])
            self.finish("LIVE")
        img = self.settle()
        img.save(os.path.join(self.proof, name + ".png"))
        self.chk("the program's window is up (the root is not all black)", self.diff(img, black, box) > 5000)
        return img
