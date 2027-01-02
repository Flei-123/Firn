# SPDX-License-Identifier: MPL-2.0
# Usage: window_check.py TOOLS-DIR PROGRAM TITLE -- succeeds once PROGRAM shows a window with TITLE.
import os, subprocess, sys, time

sys.path.insert(0, sys.argv[1])
import xserver

WINDOW_TIMEOUT = 60.0


def shows_window(app, display, title):
    end = time.monotonic() + WINDOW_TIMEOUT
    while time.monotonic() < end and app.poll() is None:
        tree = subprocess.run(["xwininfo", "-display", display, "-root", "-tree"],
                              capture_output=True, text=True).stdout
        if '"%s"' % title in tree:
            return True
        time.sleep(0.1)
    return False


def main():
    program, title = sys.argv[2], sys.argv[3]
    server, number = xserver.start()
    display = ":%d" % number
    app = subprocess.Popen([program], env={"DISPLAY": display, "HOME": os.path.dirname(program)})
    try:
        return 0 if shows_window(app, display, title) else 1
    finally:
        app.kill()
        app.wait()
        server.kill()
        server.wait()


if __name__ == "__main__":
    sys.exit(main())
