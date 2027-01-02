# SPDX-License-Identifier: MPL-2.0
"""What a screen reader gets from a canvas program in the browser: Chromium's own AX tree.

    python3 -I tools/wasm/ariacheck.py <site with aria_app.html and settings.html> [shot dir]

Elements are found in the AX tree and operated through their DOM node, as assistive technology
does (click for the default action, focus, input for a new value). No real screen reader runs.
"""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cdp import Browser, StaticServer  # noqa: E402

CANARY = "SECRETCANARY"
TYPED_SECRET = "hunter2x"
ENABLE = "Enable screen reader support"
FAILED = []


def verdict(ok, what):
    print("%-90s %s" % (what, "OK" if ok else "FAILED"))
    if not ok:
        FAILED.append(what)


def value_of(field):
    return field.get("value", "") if field else ""


class Node:
    def __init__(self, raw):
        self.role = value_of(raw.get("role"))
        self.name = value_of(raw.get("name"))
        self.value = value_of(raw.get("value"))
        self.props = {p["name"]: p["value"].get("value") for p in raw.get("properties", [])}
        self.dom = raw.get("backendDOMNodeId")


class Page:
    def __init__(self, browser):
        self.b = browser

    def tree(self):
        raw = self.b.call("Accessibility.getFullAXTree")["nodes"]
        return [Node(n) for n in raw if not n.get("ignored")]

    def find(self, role, name=None, seconds=8.0):
        found = []

        def look():
            found[:] = [n for n in self.tree() if n.role == role and (name is None or n.name == name)]
            return bool(found)

        self.b.wait_until(look, seconds)
        return found[0] if found else None

    def wait(self, cond, seconds=8.0):
        return self.b.wait_until(cond, seconds)

    def on(self, node, body):
        """Run `body` (a function of the element as `this`) on an AX node's DOM element."""
        if node is None:
            return None
        obj = self.b.call("DOM.resolveNode", backendNodeId=node.dom)["object"]["objectId"]
        r = self.b.call("Runtime.callFunctionOn", objectId=obj, functionDeclaration=body, returnByValue=True)
        return r["result"].get("value")

    def click(self, node):
        self.on(node, "function() { this.click(); }")

    def focus(self, node):
        self.on(node, "function() { this.focus(); }")

    def enter_value(self, node, value):
        self.on(node, "function() { this.value = %s; this.dispatchEvent(new Event('input', {bubbles: true})); }" % json.dumps(value))

    def status(self):
        node = self.find("status", seconds=1.0)
        return self.on(node, "function() { return this.textContent || this.getAttribute('aria-label'); }")

    def status_becomes(self, text):
        return self.wait(lambda: self.status() == text)

    def focused_name(self):
        return self.b.js("document.activeElement && (document.activeElement.getAttribute('aria-label') || document.activeElement.id)")

    def leaks(self, secret):
        markup = self.b.js("document.documentElement.outerHTML + [...document.querySelectorAll('input,textarea')].map(e => e.value).join('|')")
        ax = json.dumps(self.b.call("Accessibility.getFullAXTree"))
        return secret in markup or secret in ax


def check_opt_in(p):
    verdict(p.find("button", ENABLE) is not None, "the page offers screen reader support as a hidden first button")
    verdict(p.b.js("!document.getElementById('firn-a11y')"), "nothing is mirrored before the reader asks")
    p.b.quiet()
    before = p.b.shot(600, 760)
    p.click(p.find("button", ENABLE, seconds=1.0))
    verdict(p.find("button", "Save") is not None, "after the request the program's tree is in the page")
    verdict(p.find("button", ENABLE, seconds=0.1) is None, "the request button is gone")
    p.b.quiet()
    changed = int((p.b.shot(600, 760) != before).any(axis=2).sum())
    verdict(changed == 0, "the mirror is invisible (%d pixels differ)" % changed)


def check_roles(p):
    heading = p.find("heading", "Settings")
    verdict(heading is not None and heading.props.get("level") == 1, "heading with its level")
    box = p.find("checkbox", "Send reports")
    verdict(box is not None and box.props.get("checked") == "false", "check box, not checked")
    switch = p.find("switch", "Dark mode")
    verdict(switch is not None and switch.props.get("checked") == "true", "switch, on")
    slider = p.find("slider", "Volume")
    verdict(slider is not None and float(slider.value) == 30 and slider.props.get("valuemax") == 100, "slider with value and range")
    verdict(p.find("textbox", "Your name") is not None, "text field with its name")
    verdict(p.find("tab", "General") is not None and p.find("tab", "Network") is not None, "tabs")
    verdict(p.find("table", "Sizes") is not None and p.find("columnheader", "Name") is not None
            and p.find("cell") is not None, "table with column headers and cells")


def check_list(p):
    first = p.find("listitem", "Item 000001")
    verdict(first is not None, "virtual list row by name")
    pos = p.on(first, "function() { return [this.getAttribute('aria-posinset'), this.getAttribute('aria-setsize')]; }")
    verdict(pos == ["1", "1000"], "list position 1 of 1000 (got %s)" % pos)
    shown = [n for n in p.tree() if n.role == "listitem" and n.name.startswith("Item ")]
    verdict(0 < len(shown) < 60, "only the rows that show are mirrored (%d)" % len(shown))
    last = shown[-1].name if shown else ""
    p.focus(shown[-1] if shown else None)
    after = "Item %06d" % (int(last.split()[-1]) + 1) if last else ""
    verdict(p.find("listitem", after) is not None, "standing on the last row brings the next one in")


def check_actions(p):
    p.click(p.find("button", "Save"))
    verdict(p.status_becomes("Saved once"), "a button is activated from the tree")
    p.click(p.find("checkbox", "Send reports"))
    verdict(p.wait(lambda: p.find("checkbox", "Send reports").props.get("checked") == "true"), "a check box is checked from the tree")
    p.enter_value(p.find("slider", "Volume"), "73")
    verdict(p.wait(lambda: float(p.find("slider", "Volume").value) == 73), "a slider takes a value from the tree")
    p.enter_value(p.find("textbox", "Your name"), "Ada <b>&")
    verdict(p.wait(lambda: p.find("textbox", "Your name").value == "Ada <b>&"), "a text field takes a value, as text")
    verdict(p.b.js("!document.querySelector('#firn-a11y b')"), "application text never becomes markup")


def check_focus(p):
    p.focus(p.find("button", "Options"))
    verdict(p.wait(lambda: p.find("button", "Options").props.get("focused") is True), "DOM focus moves the program's focus")
    p.b.key("Tab", "Tab", 9)
    verdict(p.wait(lambda: p.focused_name() == "Export"), "Tab goes on and DOM focus follows (%s)" % p.focused_name())
    p.b.key("Enter", "Enter", 13, "\r")
    verdict(p.b.wait_until(lambda: p.b.js("[...document.querySelectorAll('[aria-live=assertive]')].some(e => e.textContent.startsWith('Export finished'))"), 8),
            "an announcement reaches the assertive live region")
    p.focus(p.find("textbox", "Your name"))
    verdict(p.wait(lambda: p.b.js("document.activeElement.dataset.edits") == "1"), "a focused text field is typed into where the reader reads it")
    named = lambda: [n for n in p.tree() if n.role == "textbox" and n.name == "Your name"]
    verdict(p.wait(lambda: len(named()) == 1), "that field is in the tree exactly once (%d)" % len(named()))
    unnamed = [n for n in p.tree() if n.role == "textbox" and not n.name]
    verdict(not unnamed, "no unnamed text field is left in the tree")
    p.b.type_text("!")
    verdict(p.wait(lambda: p.find("textbox", "Your name").value == "Ada <b>&!"), "typed text shows in the tree (%s)" % p.find("textbox", "Your name").value)
    verdict(p.wait(lambda: any(n.name == "Ada <b>&!" for n in p.tree() if n.role == "StaticText")), "the program hears the typing (on_edit)")


def check_password(p):
    verdict(not p.leaks(CANARY), "the password set by the program is nowhere in the page")
    field = p.find("textbox", "Password")
    verdict(field is not None and p.on(field, "function() { return this.type + ':' + this.value.length; }") == "password:0",
            "the password field is an empty password input")
    p.focus(field)
    verdict(p.wait(lambda: p.b.js("document.activeElement.localName") == "textarea"), "a password is typed through the keyboard's hidden field")
    named = lambda: [n for n in p.tree() if n.role == "textbox" and n.name == "Password"]
    verdict(p.wait(lambda: len(named()) == 1), "the password field is in the tree exactly once (%d)" % len(named()))
    p.b.type_text(TYPED_SECRET)
    p.b.quiet()
    verdict(not p.leaks(TYPED_SECRET), "typed password characters are nowhere in the page")
    p.enter_value(p.find("textbox", "Password"), TYPED_SECRET)
    p.b.quiet()
    verdict(not p.leaks(TYPED_SECRET), "a password entered by the reader does not stay in the page")


def check_dialog(p):
    p.click(p.find("button", "Options"))
    dialog = p.find("dialog", "Options dialog")
    verdict(dialog is not None and dialog.props.get("modal") is True, "a modal dialog")
    p.click(p.find("button", "Apply", seconds=2.0))
    verdict(p.status_becomes("Dialog closed"), "the dialog is answered from the tree")
    verdict(p.wait(lambda: p.find("dialog", seconds=0.1) is None), "the closed dialog leaves the tree")


def check_screen_app(p, url):
    verdict(p.b.open(url), "a screen app loads with the remembered choice")
    verdict(p.wait(lambda: len([n for n in p.tree() if n.role in ("switch", "menuitem", "combobox")]) > 3),
            "its controls are mirrored at once")
    switch = p.find("switch")
    if switch is None:
        verdict(False, "screen app: a switch in the tree")
        return
    before = switch.props.get("checked")
    p.click(switch)
    verdict(p.wait(lambda: p.find("switch", switch.name).props.get("checked") != before), "screen app: a switch is toggled from the tree")


def main():
    server = StaticServer(sys.argv[1])
    browser = Browser(window=(700, 860))
    try:
        p = Page(browser)
        # a headless window has no focus of its own, and then no focus events are dispatched
        browser.call("Emulation.setFocusEmulationEnabled", enabled=True)
        if not browser.open(server.url("aria_app.html?w=600&h=760")):
            verdict(False, "aria_app loads")
        else:
            browser.call("Accessibility.enable")
            for step in (check_opt_in, check_roles, check_list, check_actions, check_focus, check_password, check_dialog):
                step(p)
                if FAILED and step is check_opt_in:
                    break
            if len(sys.argv) > 2:
                os.makedirs(sys.argv[2], exist_ok=True)
                browser.shot(600, 760, save=os.path.join(sys.argv[2], "aria_app.png"))
            check_screen_app(p, server.url("settings.html?w=600&h=760"))
        for error in browser.errors:
            verdict(False, "page error: %s" % error)
    finally:
        browser.close()
        server.close()
    return 1 if FAILED else 0


if __name__ == "__main__":
    sys.exit(main())
