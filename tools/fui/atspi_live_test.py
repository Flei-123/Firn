#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Third phase of tools/fui/atspi.sh: what only a real window can answer (character boxes, clipboard,
password fields, table selection and headers, events of list rows, window activation).
usage: atspi_live_test.py <bus-address>; the app is atspilive_main.fi with FUI_ATSPI_EXTRA=1."""
import subprocess
import sys
import time

import dbus
import dbus.bus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

sys.path.insert(0, __file__.rsplit("/", 1)[0])  # -I leaves the script folder off the path
from atspi_test import ACC, ACT, COMP, Client  # noqa: E402

TXT = "org.a11y.atspi.Text"
ETX = "org.a11y.atspi.EditableText"
TBL = "org.a11y.atspi.Table"
CELL = "org.a11y.atspi.TableCell"
ACTIVE, FOCUSED = 1, 12
ROOT = "/org/a11y/atspi/accessible/root"
bad = 0


def check(ok, what):
    global bad
    bad += not ok
    print(("  ok    " if ok else "  WRONG ") + what)


class Events:
    def __init__(self, addr):
        self.got = []
        self.bus = dbus.bus.BusConnection(addr, mainloop=DBusGMainLoop(set_as_default=False))
        for kind in ("Object", "Window"):
            self.bus.add_signal_receiver(self.on_signal, dbus_interface="org.a11y.atspi.Event." + kind,
                                         path_keyword="path", member_keyword="member")

    def on_signal(self, *args, **kw):
        self.got.append((str(kw["path"]), str(kw["member"]), args))

    def pump(self, want=None, sec=8.0):
        """Runs the loop until want(events) holds (or for sec seconds without a predicate)."""
        end = time.time() + sec
        ctx = GLib.MainContext.default()
        while time.time() < end:
            while ctx.iteration(False):
                pass
            if want and want(self.got):
                return True
            time.sleep(0.02)
        return False

    def seen(self, member, typ=None, d1=None, path=None):
        return lambda got: any(m == member and (typ is None or str(a[0]) == typ) and (d1 is None or int(a[1]) == d1)
                               and (path is None or p == path) for p, m, a in got)


def walk(c, path=ROOT):
    yield path
    for kid in c.call(path, ACC, "GetChildren"):
        yield from walk(c, str(kid[1]))


def find(c, name, iface=None):
    for p in walk(c):
        if str(c.prop(p, ACC, "Name")) == name and (iface is None or iface in c.call(p, ACC, "GetInterfaces")):
            return p
    raise SystemExit("no object named %r" % name)


def xdotool(*args):
    return subprocess.run(["xdotool", *args], capture_output=True, text=True, timeout=20).stdout.split()


def box(c, path, *args):
    member = "GetCharacterExtents" if len(args) == 1 else "GetRangeExtents"
    return [int(v) for v in c.call(path, TXT, member, *args, dbus.UInt32(1))]


def test_window(c, ev):
    frame = str(c.call(ROOT, ACC, "GetChildren")[0][1])
    win = xdotool("search", "--sync", "--name", "Settings")[0]
    xdotool("windowfocus", "--sync", win)
    check(ev.pump(ev.seen("Activate", path=frame)), "window:activate from the frame when it takes the focus")
    check(c.call(frame, ACC, "GetState")[0] & (1 << ACTIVE), "the focused frame is ACTIVE")


def test_extents(c):
    tb = find(c, "Search", TXT)
    text = "h\u00e9llo w\u00f6rld"
    c.call(tb, ETX, "SetTextContents", text)
    field = [int(v) for v in c.call(tb, COMP, "GetExtents", dbus.UInt32(1))]
    a, b, run = box(c, tb, 0), box(c, tb, 1), box(c, tb, 0, 5)
    check(0 < a[2] < field[2] and a[3] > 0 and b[0] > a[0], "character boxes advance inside the field")
    check(field[0] <= a[0] and a[1] >= field[1] and a[1] + a[3] <= field[1] + field[3], "a character box lies in its field")
    check(run[0] == a[0] and run[2] > 3 * a[2] and run[2] < field[2], "a range box covers its characters")
    hits = []
    for k in (0, 1, 2, 7, 10):
        q = box(c, tb, k)
        hits.append(int(c.call(tb, TXT, "GetOffsetAtPoint", q[0] + q[2] // 2, q[1] + q[3] // 2, dbus.UInt32(1))))
    check(hits == [0, 1, 2, 7, 10], "GetOffsetAtPoint finds the character under a point (%s)" % hits)
    check(int(c.call(tb, TXT, "GetOffsetAtPoint", -5, -5, dbus.UInt32(1))) == -1, "GetOffsetAtPoint outside = -1")
    return tb, text


def test_clipboard(c, tb, text):
    read = lambda: str(c.call(tb, TXT, "GetText", 0, -1))
    c.call(tb, TXT, "SetCaretOffset", 3)
    c.call(tb, ETX, "CopyText", 0, 5)
    check(int(c.call(tb, TXT, "GetCaretOffset")) == 3, "CopyText leaves the caret")
    check(bool(c.call(tb, ETX, "PasteText", len(text))) and read() == text + text[:5], "PasteText inserts the copy")
    check(bool(c.call(tb, ETX, "CutText", 0, 6)) and read() == text[6:] + text[:5], "CutText removes")
    check(bool(c.call(tb, ETX, "PasteText", 0)) and read() == text + text[:5], "PasteText puts the cut back")


def test_password(c, ev):
    pw = find(c, "Password", TXT)
    check(str(c.call(pw, TXT, "GetText", 0, -1)) == "\u2022" * 7, "a password field reads as bullets")
    ev.got.clear()
    c.call(pw, ETX, "InsertText", 7, "x", -1)
    ev.pump(ev.seen("TextChanged", path=pw), 3)
    said = "".join(str(a[3]) for p, m, a in ev.got if p == pw and m == "TextChanged")
    check(said and set(said) == {"\u2022"}, "its change events carry bullets only")
    check(int(c.prop(pw, TXT, "CharacterCount")) == 8, "editing a password field keeps the real text")


def test_table(c):
    t = find(c, "People", TBL)
    cap = c.prop(t, TBL, "Caption")
    check(str(c.prop(str(cap[1]), ACC, "Name")) == "Team", "table caption is the label 'Team'")
    head = c.call(t, TBL, "GetRowHeader", 1)
    check(str(c.prop(str(head[1]), ACC, "Name")) == "Bruno", "row 1 has the row header 'Bruno'")
    cell = str(c.call(t, TBL, "GetAccessibleAt", 1, 1)[1])
    heads = c.call(cell, CELL, "GetRowHeaderCells")
    check(len(heads) == 1 and str(heads[0][1]) == str(head[1]), "a cell names its row header")
    check(bool(c.call(t, TBL, "AddRowSelection", 1)), "AddRowSelection(1)")
    check(bool(c.call(t, TBL, "IsRowSelected", 1)) and list(c.call(t, TBL, "GetSelectedRows")) == [1],
          "row 1 is selected")
    check(int(c.prop(t, TBL, "NSelectedRows")) == 1, "NSelectedRows 1")
    check(bool(c.call(t, TBL, "AddRowSelection", 0)) and list(c.call(t, TBL, "GetSelectedRows")) == [0],
          "a single-select table moves its selection")
    check(not c.call(t, TBL, "RemoveRowSelection", 0), "a single-select table keeps one row selected")
    check(not c.call(t, TBL, "AddRowSelection", 9), "AddRowSelection out of range = false")


def row_named(c, lst, name):
    for kid in c.call(lst, ACC, "GetChildren"):
        if str(c.prop(str(kid[1]), ACC, "Name")) == name:
            return str(kid[1])
    return None


def test_rows(c, ev):
    lst = find(c, "Big list")
    c.call(lst, COMP, "GrabFocus")
    xdotool("key", "Home")
    ev.pump(None, 1.0)
    ev.got.clear()
    xdotool("key", "Down")
    ev.pump(ev.seen("ActiveDescendantChanged", path=lst))
    row = row_named(c, lst, "Row 01")
    attrs = c.call(row, ACC, "GetAttributes")
    check((str(attrs.get("posinset")), str(attrs.get("setsize"))) == ("2", "50"), "a row knows its place: 2 of 50")
    check(ev.seen("StateChanged", "focused", 1, row)(ev.got), "arrow key: the new row reports 'focused'")
    check(ev.seen("ActiveDescendantChanged", path=lst)(ev.got), "arrow key: the list reports its active descendant")
    check(ev.seen("StateChanged", "selected", 1, row)(ev.got), "arrow key: the new row reports 'selected'")
    check(ev.seen("SelectionChanged", path=lst)(ev.got), "arrow key: the list reports SelectionChanged")
    ev.got.clear()
    xdotool("key", "End")
    ev.pump(ev.seen("ActiveDescendantChanged", path=lst))
    check(ev.seen("ChildrenChanged", "add", path=lst)(ev.got) and ev.seen("ChildrenChanged", "remove", path=lst)(ev.got),
          "scrolling: rows are added and removed")


def main():
    addr = sys.argv[1]
    c, ev = Client(addr, 30), Events(addr)
    test_window(c, ev)
    tb, text = test_extents(c)
    test_clipboard(c, tb, text)
    test_password(c, ev)
    test_table(c)
    test_rows(c, ev)
    c.call(find(c, "Quit"), ACT, "DoAction", 0)
    print("ATSPI LIVE TEST " + ("PASSED" if bad == 0 else "FAILED"))
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
