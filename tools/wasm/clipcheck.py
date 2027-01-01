# SPDX-License-Identifier: MPL-2.0
"""Copy and paste of fui.app fields in the browser, where reading the clipboard answers later.

    python3 -I tools/wasm/clipcheck.py <site with clip_app.html> <shot dir>

Headless Chromium refuses every clipboard read, whatever is granted: both halves are a stand-in on
window.clipText; window.clipDelay holds a read back so that the focus can move in between.
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import Browser, StaticServer  # noqa: E402

CTRL = 2
STAND_IN = """
(() => {
    window.clipText = ''; window.clipDelay = 0;
    navigator.clipboard.writeText = (t) => { window.clipText = t; return Promise.resolve(); };
    navigator.clipboard.readText = () => new Promise((done) =>
        setTimeout(() => done(window.clipText), window.clipDelay));
})();
"""
FAILED = []


def verdict(ok, what):
    print("%-90s %s" % (what, "OK" if ok else "FAILED"))
    if not ok:
        FAILED.append(what)


class Page:
    def __init__(self, browser):
        self.b = browser

    def system(self, text):
        self.b.js("window.clipText = %r" % text)

    def held(self):
        return self.b.js("window.clipText")

    def settle(self):
        self.b.quiet()
        time.sleep(0.3)

    def tab(self):
        self.b.key("Tab", "Tab", 9)
        self.settle()

    def ctrl(self, letter):
        self.b.key(letter, "Key" + letter.upper(), ord(letter.upper()), modifiers=CTRL)
        self.settle()

    def copy_all(self):
        """What the focused field holds, through the system clipboard."""
        self.system("")
        self.ctrl("a")
        self.ctrl("c")
        return self.held()


def run(page):
    page.tab()
    page.system("web \u2713 text")
    page.ctrl("v")
    page.b.type_text("!")
    page.settle()
    got = page.copy_all()
    verdict(got == "web \u2713 text!", "one line: Ctrl+V takes the system text, Ctrl+C gives it back %r" % got)
    page.ctrl("x")
    verdict(page.held() == "web \u2713 text!" and page.copy_all() == "", "one line: Ctrl+X empties the field")
    page.tab()
    page.system("a\nb")
    page.ctrl("v")
    got = page.copy_all()
    verdict(got == "a\nb", "several lines: the line break survives %r" % got)
    page.b.key("Delete", "Delete", 46)
    page.b.js("window.clipDelay = 1500")
    page.system("late")
    page.ctrl("v")
    page.b.key("Tab", "Tab", 9, modifiers=8)  # back to the one-line field before the answer
    time.sleep(2.5)
    page.b.js("window.clipDelay = 0")
    got = page.copy_all()
    verdict(got == "", "a late answer does not land in another field %r" % got)


def main():
    site = os.path.abspath(sys.argv[1])
    server = StaticServer(site)
    browser = Browser()
    try:
        browser.on_new_page(STAND_IN)
        if browser.open(server.url("clip_app.html")):
            run(Page(browser))
        else:
            verdict(False, "the page draws its first frame")
        verdict(not browser.errors, "no script error %s" % browser.errors[:2])
    finally:
        browser.close()
        server.close()
    print("clipcheck: %d failed" % len(FAILED))
    sys.exit(1 if FAILED else 0)


main()
