# SPDX-License-Identifier: MPL-2.0
"""The theme chooser of the settings app in the browser: apply, back to standard, import by the
page's file chooser, a broken file.

Usage: themepick_web_live.py <site directory with settings.html> [<directory for screenshots>]
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "wasm"))
import cdp  # noqa: E402

W, H = 1100, 700
ROOT = os.path.realpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
# a background pixel of the content area, under every control
PROBE = (1000, 600)
# the chooser's controls (see the page's layout: buttons over a grid of five cards a row)
IMPORT = (302, 90)
USE_DEFAULT = (425, 90)
FIRST_CARD = (347, 190)
THEMES_NAV = (55, 277)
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


def stored(page, key):
    return page.js("localStorage.getItem('fui.theme/%s')" % key)


def save(page, folder, name):
    if folder:
        page.shot(W, H, save=os.path.join(folder, name + ".png"))


def open_themes(page, url):
    if not page.open(url):
        return False
    page.quiet()
    page.click(*THEMES_NAV)
    page.quiet()
    return True


def import_file(page, path):
    page.intercept_file_chooser()
    page.click(*IMPORT)
    page.choose_file(path)
    page.quiet()


def run(site, shots):
    server = cdp.StaticServer(site)
    page = cdp.Browser(window=(W, H))
    broken = os.path.join(os.path.realpath(site), "broken.theme")
    with open(broken, "w") as out:
        out.write("format = 1\nname = Bad\ntext = #ffffff\n")
    try:
        url = server.url("settings.html?w=%d&h=%d" % (W, H))
        page.set_viewport(W, H)
        check("the themes page opens", open_themes(page, url))
        plain = ground(page)
        save(page, shots, "web-1-themes")
        page.click(*FIRST_CARD)
        check("a card applies its theme", page.wait_until(lambda: ground(page) != plain, 15.0))
        themed = ground(page)
        check("and it is stored", bool(stored(page, "active")))
        save(page, shots, "web-2-applied")
        check("a reload keeps it", open_themes(page, url) and page.wait_until(lambda: ground(page) == themed, 15.0))
        page.click(*USE_DEFAULT)
        check("back to standard", page.wait_until(lambda: ground(page) == plain, 15.0))

        import_file(page, os.path.join(ROOT, "tools/fui/fixtures/themes/paper.preset"))
        check("the chooser stores an imported file",
              page.wait_until(lambda: "papier.theme" in (stored(page, "index") or ""), 15.0))
        check("importing does not apply", ground(page) == plain)
        save(page, shots, "web-3-imported")

        page.click(*FIRST_CARD)
        page.wait_until(lambda: ground(page) != plain, 15.0)
        kept, active = ground(page), stored(page, "active")
        import_file(page, broken)
        check("a broken file changes nothing", ground(page) == kept and stored(page, "active") == active
              and "bad" not in (stored(page, "index") or ""))
        save(page, shots, "web-4-broken-file")
        check("no page errors", not page.errors)
        for error in page.errors:
            print("   " + error[:400])
    finally:
        page.close()
        server.close()


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "")
    print("THEMEPICK WEB: %d/%d cases hold" % (total - len(failures), total))
    sys.exit(1 if failures else 0)
