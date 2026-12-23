# SPDX-License-Identifier: MPL-2.0
"""One fUi app page in the headless browser, for the input checks: open, settled pictures, input."""
import os

import numpy as np

from cdp import Browser

# records, per contextmenu event, whether the page kept the browser's own menu away
WATCH_MENUS = ("window.firnMenus = []; document.addEventListener('contextmenu',"
               " (e) => window.firnMenus.push(e.defaultPrevented));")


def changed(a, b, box=None):
    """Differing pixels of two pictures, inside box = (x0, y0, x1, y1)."""
    if box:
        x0, y0, x1, y1 = box
        a, b = a[y0:y1, x0:x1], b[y0:y1, x0:x1]
    return int(np.any(a != b, axis=2).sum())


class AppPage:
    def __init__(self, server, name, size, shots, theme="light", download_dir=None, init_script=None):
        self.name, self.size, self.shots, self.theme = name, size, shots, theme
        self.server = server
        self.browser = Browser(window=size, download_dir=download_dir)
        if init_script:
            self.browser.on_new_page(init_script)

    def __enter__(self):
        w, h = self.size
        self.browser.set_viewport(w, h)
        if not self.browser.open(self.server.url("%s.html?w=%d&h=%d&theme=%s" % (self.name, w, h, self.theme))):
            self.browser.close()
            raise SystemExit("page: %s paints no picture" % self.name)
        self.browser.js(WATCH_MENUS)
        return self

    def __exit__(self, *exc):
        self.browser.close()

    def snap(self, label):
        """The picture once nothing moves any more (also kept as <shots>/<app>-<label>.png)."""
        self.browser.quiet(4.0)
        path = os.path.join(self.shots, "%s-%s.png" % (self.name, label))
        return self.browser.shot(*self.size, save=path)

    def click(self, x, y, **kw):
        self.browser.click(x, y, settle=0.2, **kw)

    def tab(self):
        self.browser.key("Tab", "Tab", 9)

    def right_click(self, x, y):
        """Right click at (x, y); returns the pictures before and after and whether the browser menu was kept away."""
        self.browser.mouse("mouseMoved", x, y)
        before = self.snap("before-right")
        self.browser.js("window.firnMenus = []")
        self.click(x, y, button="right", move=False)
        after = self.snap("after-right")
        return before, after, self.browser.js("window.firnMenus.join(',')")
