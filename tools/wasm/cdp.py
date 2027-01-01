# SPDX-License-Identifier: MPL-2.0
"""The one headless Chromium driver of tools/wasm: DevTools protocol, static file server, input, screenshots.

Every browser check imports this module; tools/wasm/onedriver.sh turns red on a second copy.
"""
import base64
import copy
import functools
import http.server
import io
import json
import socket
import subprocess
import threading
import time
import urllib.request

import numpy as np
import websocket
from PIL import Image

SOFTWARE_2D = ["--disable-gpu"]
# WebGL2 on SwiftShader needs the software GL explicitly allowed
SOFTWARE_GL = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"]
# DevTools names of the modifier keys
ALT, CTRL, META, SHIFT = 1, 2, 4, 8
# on a loaded build server Chromium can take far longer than a second to open its debugging port
STARTUP_TRIES, STARTUP_PAUSE = 600, 0.1


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


class _Files(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


class _IsolatedFiles(_Files):
    # SharedArrayBuffer (wasm threads) exists only on a cross-origin isolated page
    def end_headers(self):
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        super().end_headers()


class StaticServer:
    """One directory over HTTP on a free local port, served from a thread."""

    def __init__(self, directory, isolated=False):
        handler = functools.partial(_IsolatedFiles if isolated else _Files, directory=directory)
        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.port = self.httpd.server_address[1]
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def url(self, path):
        return "http://127.0.0.1:%d/%s" % (self.port, path)

    def close(self):
        self.httpd.shutdown()
        self.httpd.server_close()


class Browser:
    def __init__(self, window=(1000, 800), gl=False, download_dir=None, extra_args=()):
        self.next_id = 0
        self.events = []
        self.errors = []
        self.dialogs = []
        self.dialog_answer = True
        self.port = port = free_port()
        self.proc = subprocess.Popen(
            ["chromium", "--headless=new", "--no-sandbox", "--hide-scrollbars",
             "--force-color-profile=srgb", *(SOFTWARE_GL if gl else SOFTWARE_2D), *extra_args,
             "--remote-debugging-port=%d" % port, "--window-size=%d,%d" % window, "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.ws = self._connect(port)
        self.call("Page.enable")
        self.call("Runtime.enable")
        if download_dir:
            self.call("DOM.enable")
            # the Browser.* twin is accepted on a page session but saves nothing
            self.call("Page.setDownloadBehavior", behavior="allow", downloadPath=download_dir)

    def _targets(self):
        with urllib.request.urlopen("http://127.0.0.1:%d/json" % self.port) as r:
            return json.load(r)

    def _connect(self, port):
        for _ in range(STARTUP_TRIES):
            try:
                with urllib.request.urlopen("http://127.0.0.1:%d/json" % port) as r:
                    pages = [t for t in json.load(r) if t["type"] == "page"]
                if pages:
                    return websocket.create_connection(
                        pages[0]["webSocketDebuggerUrl"], timeout=60, suppress_origin=True)
            except OSError:
                pass
            time.sleep(STARTUP_PAUSE)
        self.proc.terminate()
        raise SystemExit("cdp: chromium did not come up")

    def new_window(self):
        """A second page of the same browser (same origin storage), driven like this one."""
        # Target.createTarget would give a headless window a profile (and storage) of its own;
        # only a window the page opens itself shares this one
        before = {t["id"] for t in self._targets()}
        self.call("Runtime.evaluate", expression="window.open('about:blank', '_blank', 'popup')", userGesture=True)
        fresh = []
        if not self.wait_until(lambda: fresh.extend(
                t for t in self._targets() if t["type"] == "page" and t["id"] not in before) or fresh):
            raise SystemExit("cdp: the second window did not open")
        other = copy.copy(self)
        other.events, other.errors, other.dialogs = [], [], []
        other.ws = websocket.create_connection(fresh[0]["webSocketDebuggerUrl"],
                                               timeout=60, suppress_origin=True)
        other.call("Page.enable")
        other.call("Runtime.enable")
        return other

    def call(self, method, **params):
        self.next_id += 1
        me = self.next_id
        self.ws.send(json.dumps({"id": me, "method": method, "params": params}))
        while True:
            m = json.loads(self.ws.recv())
            if m.get("id") == me:
                if "error" in m:
                    raise SystemExit("cdp: %s: %s" % (method, m["error"]))
                return m.get("result", {})
            self._note(m)

    def _note(self, m):
        if "method" not in m:
            return
        self.events.append(m)
        if m["method"] == "Page.javascriptDialogOpening":
            self._answer_dialog(m["params"])
        elif m["method"] == "Runtime.exceptionThrown":
            d = m["params"]["exceptionDetails"]
            self.errors.append(d.get("exception", {}).get("description") or d.get("text", "?"))
        elif m["method"] == "Runtime.consoleAPICalled" and m["params"].get("type") == "error":
            args = m["params"].get("args", [])
            self.errors.append(" ".join(str(a.get("value", a.get("description", ""))) for a in args))

    def _answer_dialog(self, params):
        # alert/confirm stops the page, and the input call that raised it returns only afterwards:
        # answer at once, without waiting for the reply
        self.dialogs.append(params.get("message", ""))
        self.next_id += 1
        self.ws.send(json.dumps({"id": self.next_id, "method": "Page.handleJavaScriptDialog",
                                 "params": {"accept": self.dialog_answer}}))

    def on_new_page(self, script):
        """Run `script` in every page loaded from now on, before the page's own scripts."""
        self.call("Page.addScriptToEvaluateOnNewDocument", source=script)

    def intercept_file_chooser(self):
        self.call("DOM.enable")
        self.call("Page.setInterceptFileChooserDialog", enabled=True)

    def choose_file(self, path, seconds=10.0):
        """Answer the intercepted file picker with `path`; False when none appeared."""
        def chosen():
            for event in list(self.events):
                if event["method"] == "Page.fileChooserOpened":
                    self.events.remove(event)
                    self.call("DOM.setFileInputFiles", files=[path],
                              backendNodeId=event["params"]["backendNodeId"])
                    return True
            self.js("0")  # pumps the pending events into self.events
            return False
        return self.wait_until(chosen, seconds)

    def js(self, expr, wait=False):
        r = self.call("Runtime.evaluate", expression=expr, returnByValue=True, awaitPromise=wait)
        return r.get("result", {}).get("value")

    # -- the page ------------------------------------------------------------

    def set_viewport(self, w, h, dpr=1, mobile=False):
        self.call("Emulation.setDeviceMetricsOverride", width=w, height=h,
                  deviceScaleFactor=dpr, mobile=mobile)

    def navigate(self, url):
        self.call("Page.navigate", url=url)

    def open(self, url, timeout=30.0):
        """Navigate and wait for the first complete picture; False (and the page's error) when none comes."""
        self.navigate(url)
        t0 = time.time()
        while time.time() - t0 < timeout:
            if self.ready():
                return True
            err = self.page_error()
            if err:
                print("   page error: %s" % err)
                return False
            time.sleep(0.05)
        return False

    def ready(self):
        return self.js("document.body && document.body.dataset.ready") == "yes"

    def page_error(self):
        return self.js("document.body && document.body.dataset.error")

    def frames(self):
        return self.js("window.firnFrames || 0") or 0

    def wait_frame(self, before, timeout=5.0):
        return self.wait_until(lambda: self.frames() > before, timeout, step=0.02)

    def quiet(self, timeout=6.0):
        """Painted, and then no new picture for 400 ms."""
        t0 = time.time()
        last, since = -1, time.time()
        while time.time() - t0 < timeout:
            n = self.frames()
            if n != last:
                last, since = n, time.time()
            elif n > 0 and time.time() - since > 0.4:
                return True
            time.sleep(0.05)
        return last > 0

    def wait_until(self, cond, seconds=10.0, step=0.1):
        end = time.time() + seconds
        while time.time() < end:
            if cond():
                return True
            time.sleep(step)
        return False

    def capture(self, **params):
        """The window as a PIL image (device pixels)."""
        r = self.call("Page.captureScreenshot", format="png", **params)
        return Image.open(io.BytesIO(base64.b64decode(r["data"]))).convert("RGB")

    def shot(self, w, h, save=None):
        """The top left w x h CSS pixels as an int32 array (signed, so that differences work)."""
        img = self.capture(clip={"x": 0, "y": 0, "width": w, "height": h, "scale": 1})
        if save:
            img.save(save)
        return np.asarray(img).astype(np.int32)

    def shot_when(self, w, h, cond, seconds=15.0):
        """The first picture that satisfies cond, else the last one after the timeout, for the verdict to judge."""
        # WHY no fixed pause: on a loaded machine the app paints long after the event was sent.
        end = time.time() + seconds
        while True:
            img = self.shot(w, h)
            if cond(img) or time.time() >= end:
                return img
            time.sleep(0.1)

    # -- input ---------------------------------------------------------------

    def mouse(self, kind, x, y, **kw):
        self.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, **kw)

    def click(self, x, y, button="left", move=True, settle=0.4, modifiers=0):
        held = {"left": 1, "right": 2, "middle": 4}[button]
        if move:
            self.mouse("mouseMoved", x, y, modifiers=modifiers)
        self.mouse("mousePressed", x, y, button=button, buttons=held, clickCount=1, modifiers=modifiers)
        self.mouse("mouseReleased", x, y, button=button, buttons=0, clickCount=1, modifiers=modifiers)
        time.sleep(settle)

    def wheel(self, x, y, dx=0, dy=0):
        self.mouse("mouseWheel", x, y, deltaX=dx, deltaY=dy)

    def key(self, name, code=None, vk=0, text=None, modifiers=0):
        up = {"key": name, "code": code or name, "modifiers": modifiers}
        if vk:
            up["windowsVirtualKeyCode"] = vk
        down = dict(up, text=text) if text is not None else up
        self.call("Input.dispatchKeyEvent", type="keyDown", **down)
        self.call("Input.dispatchKeyEvent", type="keyUp", **up)

    def type_text(self, text, settle=0.2):
        for ch in text:
            self.key(ch, "Key" + ch.upper() if ch.isalpha() else "Digit0", 0, ch)
        time.sleep(settle)

    def touch(self, kind, points):
        """points: [(id, x, y)] -- the fingers that are on the glass after the event."""
        self.call("Input.dispatchTouchEvent", type=kind,
                  touchPoints=[{"x": x, "y": y, "id": i} for (i, x, y) in points])

    def enable_touch(self, fingers=5):
        self.call("Emulation.setTouchEmulationEnabled", enabled=True, maxTouchPoints=fingers)

    def close(self):
        try:
            self.ws.close()
        finally:
            self.proc.terminate()
            self.proc.wait()
