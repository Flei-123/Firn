#!/usr/bin/env python3
"""Calls the bridge through libatspi, the library Orca is built on: a reply with the wrong D-Bus
signature fails here although a hand-written D-Bus client accepts it.
usage: libatspi_probe.py <out-dir>"""
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402

bad = 0


def check(what, call, want=lambda v: True):
    global bad
    try:
        value = call()
        ok = want(value)
    except Exception as failure:
        value, ok = failure, False
    bad += not ok
    print(("  ok    " if ok else "  WRONG ") + what + ("" if ok else ": %r" % (value,)), flush=True)


def find(obj, name):
    if obj.get_name() == name and obj.get_role() != Atspi.Role.APPLICATION:
        return obj
    for i in range(obj.get_child_count()):
        hit = find(obj.get_child_at_index(i), name)
        if hit:
            return hit
    return None


def application():
    for _ in range(600):
        desk = Atspi.get_desktop(0)
        for i in range(desk.get_child_count()):
            app = desk.get_child_at_index(i)
            if app and app.get_name() == "Settings":
                return app
        time.sleep(0.1)
    raise SystemExit("the application is not on the accessibility bus")


def main():
    app = application()
    field = find(app, "Search")
    Atspi.EditableText.set_text_contents(field, "two words")
    time.sleep(0.5)
    text, xy = Atspi.Text, Atspi.CoordType.WINDOW
    for unit in ("CHAR", "WORD", "LINE"):
        check("string at offset, " + unit, lambda u=unit: text.get_string_at_offset(field, 5, getattr(Atspi.TextGranularity, u)),
              lambda r: r.content and r.end_offset > r.start_offset)
    check("selection set", lambda: text.set_selection(field, 0, 0, 3) or text.add_selection(field, 0, 3))
    time.sleep(0.5)
    check("selection read", lambda: text.get_selection(field, 0), lambda r: (r.start_offset, r.end_offset) == (0, 3))
    check("character extents", lambda: text.get_character_extents(field, 0, xy), lambda r: r.width > 0 and r.height > 0)
    check("range extents", lambda: text.get_range_extents(field, 0, 3, xy), lambda r: r.width > 0)
    check("offset at point", lambda: text.get_offset_at_point(
        field, text.get_character_extents(field, 1, xy).x + 1, text.get_character_extents(field, 1, xy).y + 2, xy), lambda r: r == 1)
    check("attribute run", lambda: text.get_attribute_run(field, 0, True), lambda r: r[2] > r[1])
    check("component extents", lambda: Atspi.Component.get_extents(field, xy), lambda r: r.width > 0)
    check("component position", lambda: Atspi.Component.get_position(field, xy), lambda r: r.x > 0)
    check("component size", lambda: Atspi.Component.get_size(field), lambda r: r.x > 0)
    table = find(app, "People")
    check("table caption", lambda: Atspi.Table.get_caption(table).get_name(), lambda r: r == "Team")
    check("table row header", lambda: Atspi.Table.get_row_header(table, 1).get_name(), lambda r: r == "Bruno")
    check("table column header", lambda: Atspi.Table.get_column_header(table, 0).get_name(), lambda r: r == "Name")
    check("row and column of a cell index", lambda: Atspi.Table.get_row_column_extents_at_index(table, 4),
          lambda r: (r.row, r.col) == (1, 1))
    cell = Atspi.Table.get_accessible_at(table, 1, 1)
    check("cell span", lambda: Atspi.TableCell.get_row_column_span(cell), lambda r: list(r)[-4:] == [1, 1, 1, 1])
    check("cell row header", lambda: Atspi.TableCell.get_row_header_cells(cell)[0].get_name(), lambda r: r == "Bruno")
    big = find(app, "Big list")
    check("list reports its whole size", lambda: big.get_attributes().get("setsize"), lambda r: r == "50")
    row = big.get_child_at_index(1)
    check("list row position", lambda: (row.get_attributes().get("posinset"), row.get_attributes().get("setsize")),
          lambda r: r == ("2", "50"))
    check("list row description", lambda: row.get_description(), lambda r: r == "ready to send")
    quit_button = find(app, "Quit")
    Atspi.Action.do_action(quit_button, 0)
    print("LIBATSPI PROBE " + ("PASSED" if bad == 0 else "FAILED (%d)" % bad))
    return 0 if bad == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
