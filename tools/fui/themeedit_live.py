#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""The theme editor on a real X server, next to a second fUi program.

Usage: themeedit_live.py <editor binary> <form binary> <themeeditwhere binary> [<folder for screenshots>]
(examples/fui_apps/theme_editor, examples/fui_apps/form and tools/fui/themeeditwhere_main.fi; needs Xvfb, xwd, xdotool,
Pillow). The controls are found by their names, never by fixed click positions.

Selecting a theme previews it in the editor only, Apply changes the other program,
Revert restores it, and a damaged or unreadable file is refused.
"""
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import x11drv  # noqa: E402

EDITOR_SIZE = (1180, 760)
FORM_AT = (1200, 0)
SOLARIZED_BASE = (0xEE, 0xE8, 0xD5)
FLUENT_DARK_BASE = (0x1F, 0x1F, 0x1F)
# The names a screen reader hears (language en); themeeditwhere turns them into click positions.
CONTROLS = ("Solarized Light", "Apply", "Revert", "Import", "Export", "Rounded corners")
# A spot of the editor that shows the page colour (between the columns).
PAGE_SPOT = (262, 700)

DAMAGED = "format = 1\nname = Broken\nbase = #12\n"
FAINT = "format = 1\nname = Faint\nmode = light\ntext = #EEEEEE\n"
GOOD = "format = 1\nname = Shared\nmode = light\naccent = #6A2C91\n"

failures = []


def check(name, ok):
    print("  %-58s %s" % (name, "OK" if ok else "FAIL"))
    if not ok:
        failures.append(name)


def locate(where, folder):
    """The centre of every control of CONTROLS in the editor as it opens at EDITOR_SIZE with no theme of the user's."""
    env = dict(os.environ, FUI_THEME_DIR=folder)
    size = [str(n) for n in EDITOR_SIZE]
    out = subprocess.run([where, *size, *CONTROLS], env=env, capture_output=True, text=True, check=True).stdout
    centres = [tuple(int(n) for n in line.split()) for line in out.splitlines()]
    return dict(zip(CONTROLS, centres, strict=True))


class Run:
    def __init__(self, editor, form, where, shots):
        self.work = tempfile.mkdtemp()
        self.themes = os.path.join(self.work, "config")
        self.shots = shots or self.work
        self.server = x11drv.Server(1600, 900)
        self.env = dict(self.server.env, FUI_THEME_DIR=self.themes, HOME=self.work)
        self.programs = []
        self.at = locate(where, os.path.join(self.work, "locate"))
        self.form = self.start([form], "Form")
        self.server.xdo("windowmove", str(self.form), str(FORM_AT[0]), str(FORM_AT[1]))
        self.editor = self.start([editor, "--lang", "en"], "Theme editor")
        self.server.resize(self.editor, *EDITOR_SIZE)
        self.server.xdo("windowmove", str(self.editor), "0", "0")
        x11drv.settle(1.0)

    def start(self, command, title):
        program = subprocess.Popen(command, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        x11drv.watch(program)
        self.programs.append(program)
        return self.server.find_window(title)

    def picture(self, window, name):
        return self.server.shot(window, os.path.join(self.shots, name + ".png"))

    def color(self, window, spot, want, name):
        take = lambda: self.picture(window, name)
        image = x11drv.picture_when(take, lambda im: im.getpixel(spot)[:3] == want, seconds=6.0)
        return image.getpixel(spot)[:3]

    def click(self, spot, window=None):
        self.server.focus(window or self.editor)
        self.server.click(*spot)
        x11drv.settle(0.6)

    def read(self, name):
        try:
            with open(os.path.join(self.themes, name)) as f:
                return f.read()
        except FileNotFoundError:
            return ""

    def stored(self):
        folder = os.path.join(self.themes, "themes")
        return sorted(os.listdir(folder)) if os.path.isdir(folder) else []

    def close(self):
        for program in self.programs:
            program.terminate()
            program.wait()
        self.server.close()
        shutil.rmtree(self.work, ignore_errors=True)


def starts_from_look(run):
    seen = run.color(run.editor, PAGE_SPOT, FLUENT_DARK_BASE, "editor-start")
    check("without an active theme it starts from the look in use", seen == FLUENT_DARK_BASE)


def preview_apply_revert(run):
    form_spot = (5, 5)
    first = run.color(run.form, form_spot, None, "form-before")
    run.click(run.at["Solarized Light"])
    seen = run.color(run.editor, PAGE_SPOT, SOLARIZED_BASE, "editor-preview")
    check("selecting a theme previews it in the editor", seen == SOLARIZED_BASE)
    check("a preview leaves the other program alone", run.color(run.form, form_spot, first, "form-preview") == first)
    check("a preview stores nothing", run.read("active") == "")
    run.click(run.at["Apply"])
    seen = run.color(run.form, form_spot, SOLARIZED_BASE, "form-applied")
    check("apply changes the running program", seen == SOLARIZED_BASE)
    check("apply stores the id", run.read("active") == "solarized-light")
    run.click(run.at["Revert"])
    check("revert restores the running program", run.color(run.form, form_spot, first, "form-reverted") == first)
    check("revert clears the active theme", run.read("active") == "")


def import_file(run, text, name):
    # apart from HOME, where the export dialog writes
    os.makedirs(os.path.join(run.work, "in"), exist_ok=True)
    path = os.path.join(run.work, "in", name)
    with open(path, "w") as f:
        f.write(text)
    run.click(run.at["Import"])
    dialog = run.server.find_window("Import")
    run.server.focus(dialog)
    run.server.key("ctrl+l")
    x11drv.settle(0.3)
    run.server.key("ctrl+a")
    run.server.type_text(path)
    # the first Return selects the typed file, the second accepts it
    run.server.key("Return")
    x11drv.settle(0.5)
    run.server.key("Return")
    x11drv.settle(1.2)
    check("the import dialog closes (%s)" % name, not run.server.xdo("search", "--name", "^Import$"))
    run.picture(run.editor, "editor-" + name.split(".")[0])


def refused_and_accepted(run):
    before = run.stored()
    import_file(run, DAMAGED, "broken.theme")
    check("a damaged file is not stored", run.stored() == before)
    import_file(run, FAINT, "faint.theme")
    check("unreadable colours are not stored", run.stored() == before)
    import_file(run, GOOD, "shared.theme")
    check("a good shared file is stored", "shared.theme" in run.stored())


def edit_save_export(run):
    run.click(run.at["Rounded corners"])
    for _ in range(3):
        run.server.key("Right")
    x11drv.settle(0.6)
    check("an edit is not stored by itself", "r_button" not in run.read("themes/shared.theme"))
    run.click(run.at["Apply"])
    run.picture(run.editor, "editor-save-dialog")
    run.server.key("Return")
    x11drv.settle(1.2)
    check("apply saves the edit under the offered name", "r_button" in run.read("themes/shared.theme"))
    check("and makes it the active theme", run.read("active") == "shared")
    run.click(run.at["Export"])
    dialog = run.server.find_window("Export")
    run.server.focus(dialog)
    run.server.key("Return")
    x11drv.settle(1.2)
    exported = os.path.join(run.work, "shared.theme")
    check("export writes the stored text", os.path.exists(exported)
          and open(exported).read() == run.read("themes/shared.theme"))
    run.click(run.at["Revert"])
    check("revert undoes that apply", run.read("active") == "")


def main():
    missing = x11drv.missing_tools()
    if missing:
        print("  SKIP: missing", " ".join(missing))
        return 0
    run = Run(sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4] if len(sys.argv) > 4 else "")
    try:
        check("both windows open", bool(run.editor) and bool(run.form))
        starts_from_look(run)
        preview_apply_revert(run)
        refused_and_accepted(run)
        edit_save_export(run)
    finally:
        run.close()
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
