#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""One screenshot of a page, taken when the page says its picture is complete.

    shot.py SITE_DIR PAGE OUT.png W H       a Firn page of SITE_DIR (PAGE may carry a query)
    shot.py --static FILE.html OUT.png W H  a plain HTML file: loaded, with its fonts

Exit 1 and no OUT when the page never gets there or the picture is one flat colour.
"""
import os
import pathlib
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import Browser, StaticServer  # noqa: E402
from picture import is_blank  # noqa: E402

# generous on purpose: the wait ends with the signal, and a loaded build server is slow
TIMEOUT = float(os.environ.get("SHOT_TIMEOUT", "120"))
STATIC_READY = "document.readyState === 'complete' && document.fonts.status === 'loaded'"


def open_static(browser, path):
    browser.navigate(pathlib.Path(path).resolve().as_uri())
    return browser.wait_until(lambda: browser.js(STATIC_READY), TIMEOUT)


def take(browser, url_or_path, static, w, h, out):
    browser.set_viewport(w, h)
    if static:
        if not open_static(browser, url_or_path):
            return "the page never finished loading"
    elif not browser.open(url_or_path, TIMEOUT):
        return "the page never painted a complete picture"
    else:
        browser.quiet()
    picture = browser.capture(clip={"x": 0, "y": 0, "width": w, "height": h, "scale": 1})
    if is_blank(picture):
        return "the picture is blank"
    picture.save(out)
    return None


def main(args):
    static = args[:1] == ["--static"]
    args = args[1:] if static else args
    if len(args) != (4 if static else 5):
        print(__doc__, file=sys.stderr)
        return 2
    out, w, h = args[-3], int(args[-2]), int(args[-1])
    if os.path.exists(out):
        os.remove(out)  # an old picture must not pass for this run's
    server = None if static else StaticServer(args[0])
    browser = Browser(window=(w, h), extra_args=["--allow-file-access-from-files"] if static else [])
    try:
        error = take(browser, args[0] if static else server.url(args[1]), static, w, h, out)
    finally:
        browser.close()
        if server:
            server.close()
    if error:
        print("shot: %s: %s" % (out, error), file=sys.stderr)
    return 1 if error else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
