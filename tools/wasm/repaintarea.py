#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""tools/wasm/repaintarea.py <site dir> <page> -- the AREA lines of tools/fui/repaintarea_main.fi run in Chromium.

Prints them and fails when the program never says "AREA done"."""
import sys
import time

from cdp import Browser, StaticServer

TIMEOUT = 60.0
SIZE = (800, 600)


def main(site, page):
    server = StaticServer(site)
    browser = Browser(window=SIZE)
    try:
        browser.set_viewport(*SIZE)
        if not browser.open(server.url(page)):
            print("repaintarea: the page did not start", file=sys.stderr)
            return 1
        start = time.time()
        while time.time() - start < TIMEOUT and "AREA done" not in browser.errors:
            browser.js("1")  # console events arrive only while a call is being answered
            time.sleep(0.1)
        print("\n".join(e for e in browser.errors if e.startswith("AREA ")))
        return 0 if "AREA done" in browser.errors else 1
    finally:
        browser.close()
        server.close()


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:3]))
