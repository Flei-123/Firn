# SPDX-License-Identifier: MPL-2.0
"""The saved theme in the browser: two windows of one origin, apply / undo / reload / broken theme.

Usage: themeweb_live.py <site directory with themeweb.html> [<directory for screenshots>]
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "wasm"))
import cdp  # noqa: E402

W, H = 420, 360
# a background pixel right of every widget
PROBE = (W - 6, H - 6)
failures = []
total = 0


def check(name, ok):
    global total
    total += 1
    print("%-62s %s" % (name, "OK" if ok else "FAIL"))
    if not ok:
        failures.append(name)


def ground(page):
    return tuple(int(v) for v in page.shot(W, H)[PROBE[1], PROBE[0]])


def settles_on(page, want):
    return page.wait_until(lambda: ground(page) == want, 15.0)


def press(page, tabs):
    """Focus the first button, move `tabs` further, press it."""
    for _ in range(tabs):
        page.key("Tab", code="Tab", vk=9)
    page.key("Enter", code="Enter", vk=13, text="\r")


def save(page, folder, name):
    if folder:
        page.shot(W, H, save=os.path.join(folder, name + ".png"))


def run(site, shots):
    server = cdp.StaticServer(site)
    first = cdp.Browser(window=(W, H))
    try:
        url = server.url("themeweb.html?w=%d&h=%d&theme=light" % (W, H))
        first.set_viewport(W, H)
        check("first window paints", first.open(url))
        first.quiet()
        second = first.new_window()
        second.set_viewport(W, H)
        check("second window paints", second.open(url))
        second.quiet()
        plain = ground(first)
        save(first, shots, "web-1-plain")
        check("both start with the built-in look", ground(second) == plain)

        press(first, 1)
        check("apply repaints the window that applied", first.wait_until(lambda: ground(first) != plain, 15.0))
        themed = ground(first)
        check("and the other window follows without any input", settles_on(second, themed))
        save(first, shots, "web-2-nord-applying-window")
        save(second, shots, "web-3-nord-other-window")

        check("a reload starts with the saved theme", second.open(url) and settles_on(second, themed))

        # Tab order: Nord, Classic, Undo -- the focus is on Nord
        press(first, 2)
        check("undo restores the look", settles_on(first, plain))
        check("in the other window too", settles_on(second, plain))
        save(second, shots, "web-4-after-undo")

        first.js("localStorage.setItem('fui.theme/themes/bad.theme', 'format = 1\\nname = Bad\\ntext = #ffffff\\n');"
                 "localStorage.setItem('fui.theme/active', 'bad')")
        second.quiet()
        check("an unreadable theme is not painted while running", ground(second) == plain)
        check("and a start with it uses the built-in look", second.open(url) and second.quiet()
              and ground(second) == plain)
        first.js("localStorage.setItem('fui.theme/themes/bad.theme', '\\u0000garbage[');")
        check("nor is a damaged file", second.open(url) and second.quiet() and ground(second) == plain)
        save(second, shots, "web-5-broken-theme")
        check("no page errors", not first.errors and not second.errors)
    finally:
        first.close()
        server.close()


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "")
    print("THEME WEB: %d/%d cases hold" % (total - len(failures), total))
    sys.exit(1 if failures else 0)
