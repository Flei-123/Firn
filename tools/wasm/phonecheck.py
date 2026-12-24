#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
# tools/wasm/phonecheck.py -- the apps on an emulated phone (mobile viewport, touch) and with modifier keys held.
# The keyboard itself cannot be seen headless: what is proven is that the page's hidden text field gets the focus
# from inside the release of a finger (the only call a phone answers), receives typed and composed text, and
# loses the focus again. Also: Shift / Ctrl / Cmd + click reach fui.app and screen apps.
#
# Usage: phonecheck.py <site with form, chat, mods_app, mods_screen .html + .wasm> <dir for pictures>
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # also under python3 -I
from cdp import CTRL, META, SHIFT, StaticServer  # noqa: E402
from page import AppPage, changed  # noqa: E402
from report import Report  # noqa: E402

PHONE = (390, 700)
# every focus() of the hidden field, with the DOM event it was called from ('frame' = none)
WATCH_FOCUS = """
(() => {
    window.firnFocus = [];
    const focus = HTMLTextAreaElement.prototype.focus;
    HTMLTextAreaElement.prototype.focus = function (o) {
        window.firnFocus.push(window.event ? window.event.type : 'frame');
        return focus.call(this, o);
    };
})();
"""
report = Report("phonecheck")


def check(app, ok, text):
    report.verdict(ok, "%s: %s" % (app.name, text))


class Phone(AppPage):
    def __enter__(self):
        w, h = self.size
        self.browser.set_viewport(w, h, mobile=True)
        self.browser.enable_touch()
        if not self.browser.open(self.server.url("%s.html?w=%d&h=%d&theme=light" % (self.name, w, h))):
            self.browser.close()
            raise SystemExit("page: %s paints no picture" % self.name)
        self.browser.js(WATCH_FOCUS)
        return self

    def tap(self, x, y):
        self.browser.js("window.firnFocus = []")
        self.browser.touch("touchStart", [(1, x, y)])
        self.browser.touch("touchEnd", [])
        self.browser.quiet(4.0)

    def focused(self):
        return self.browser.js("document.activeElement.tagName")

    def focus_calls(self):
        return self.browser.js("window.firnFocus.join(',')")

    def commit(self, text):
        """What a soft keyboard or an input method hands over: text without key events."""
        self.browser.call("Input.insertText", text=text)

    def compose(self, text):
        n = len(text)
        self.browser.call("Input.imeSetComposition", text=text, selectionStart=n, selectionEnd=n)


def tap_opens_keyboard(app, x, y, what):
    app.tap(x, y)
    check(app, app.focused() == "TEXTAREA", "tap on %s focuses the hidden text field (%s)" % (what, app.focused()))
    check(app, app.focus_calls().split(",")[-1] == "pointerup",
          "... and calls focus() inside the release of the finger (%s)" % app.focus_calls())


def form(app):
    first, last = (33, 165, 357, 201), (33, 247, 357, 283)
    empty_ground = (195, 640)
    tap_opens_keyboard(app, 195, 183, "'First name'")
    focused = app.snap("focused")
    app.commit("abc")
    typed = app.snap("typed")
    check(app, changed(focused, typed, first) > 0, "committed text arrives in the field")
    tap_opens_keyboard(app, 195, 183, "the focused field again")
    app.tap(*empty_ground)
    check(app, app.focused() == "CANVAS", "tap outside blurs the field (%s)" % app.focused())
    tap_opens_keyboard(app, 195, 265, "'Last name'")
    app.compose("ab")
    app.commit("abc")
    composed = app.snap("composed")
    app.tap(*empty_ground)
    one, two = app.snap("one"), None
    check(app, changed(typed, composed, last) > 0, "composed text arrives in 'Last name'")
    two = one[last[1]:last[3], last[0]:last[2]]
    abc = one[first[1]:first[3], first[0]:first[2]]
    check(app, two.shape == abc.shape and int((two != abc).any(axis=2).sum()) == 0,
          "composing 'ab' and committing 'abc' gives the same field as 'abc' (nothing doubled)")


def chat(app):
    check(app, app.focused() != "TEXTAREA", "a field focused by default opens no keyboard by itself")
    app.tap(195, 163)
    check(app, app.focused() != "TEXTAREA", "tap on a contact opens no keyboard (%s)" % app.focus_calls())


def mods_app_phone(app):
    tap_opens_keyboard(app, 195, 300, "the fui.app text field")
    before = app.snap("focused")
    app.commit("hi")
    check(app, changed(before, app.snap("typed"), (75, 285, 315, 316)) > 0, "committed text arrives")
    app.tap(195, 600)
    check(app, app.focused() == "CANVAS", "tap outside blurs the field (%s)" % app.focused())


def click_with(app, x, y, modifiers):
    app.browser.click(x, y, modifiers=modifiers, settle=0.2)
    app.browser.quiet(4.0)


def snap_blurred(app, outside, label):
    """The picture without the blinking caret: a click beside everything takes the focus away first."""
    click_with(app, *outside, 0)
    return app.snap(label)


def extend_selection(app, box, start, end, outside):
    """'abc', caret to the start, Shift+click at the end, type 'Z': the field must read 'Z'."""
    field_y = (box[1] + box[3]) // 2
    empty = snap_blurred(app, outside, "empty")
    click_with(app, start, field_y, 0)
    app.browser.type_text("Z")
    only_z = snap_blurred(app, outside, "only-z")
    check(app, changed(empty, only_z, box) > 0, "a click focuses the field and typing shows")
    click_with(app, end, field_y, 0)
    app.browser.key("Backspace", "Backspace", 8)
    app.browser.type_text("abc")
    click_with(app, start, field_y, 0)
    click_with(app, end, field_y, SHIFT)
    app.browser.type_text("Z")
    replaced = snap_blurred(app, outside, "replaced")
    check(app, changed(only_z, replaced, box) == 0, "Shift+click extends the selection, typing replaces it")


def mods_app(app):
    button, named = (200, 146), (60, 170, 340, 225)

    def press(mods, label):
        click_with(app, *button, mods)
        return app.snap(label)

    plain = press(0, "plain")
    shift = press(SHIFT, "shift")
    control = press(CTRL, "ctrl")
    meta = press(META, "meta")
    check(app, changed(plain, shift, named) > 0, "Shift+click is seen by app.pointer_mods")
    check(app, changed(plain, control, named) > 0 and changed(shift, control, named) > 0, "so is Ctrl+click")
    check(app, changed(control, meta, named) == 0, "Cmd+click counts as Ctrl+click")
    check(app, changed(plain, press(0, "plain-again"), named) == 0, "and a plain click has no modifier")
    extend_selection(app, (80, 85, 320, 117), 84, 310, (200, 270))


def mods_screen(app):
    def bar(mods):
        click_with(app, 200, 200, mods)
        shot = app.snap("mods-%d" % mods)
        return int((shot[10, :, 0] > 200).sum() - (shot[10, :, 1] > 200).sum())

    check(app, bar(0) == 0, "a plain click shows no modifier")
    check(app, bar(SHIFT) == 40, "Shift+click reaches screen.pointer_mods")
    check(app, bar(CTRL) == 160, "Ctrl+click reaches it")
    check(app, bar(META) == 160, "Cmd+click counts as Ctrl+click")


def form_desktop(app):
    # the right end of a filled field is its clear button: stop short of it
    extend_selection(app, (270, 301, 540, 335), 282, 460, (60, 60))


SIZE = (400, 300)
PHONE_RUNS = (("form", form), ("chat", chat), ("mods_app", mods_app_phone))
MOUSE_RUNS = (("mods_app", SIZE, mods_app), ("mods_screen", SIZE, mods_screen), ("form", (1100, 700), form_desktop))


def run(kind, server, name, size, shots, scenario):
    with kind(server, name, size, shots) as app:
        scenario(app)
        check(app, not app.browser.errors, "no script error %s" % app.browser.errors[:2])


def main():
    site, shots = sys.argv[1], sys.argv[2]
    os.makedirs(shots, exist_ok=True)
    server = StaticServer(os.path.abspath(site))
    try:
        for name, scenario in PHONE_RUNS:
            run(Phone, server, name, PHONE, shots, scenario)
        for name, size, scenario in MOUSE_RUNS:
            run(AppPage, server, name, size, shots, scenario)
    finally:
        server.close()
    report.finish()


main()
