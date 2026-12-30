# SPDX-License-Identifier: MPL-2.0
# tools/xserver.py -- the one way a check starts its own X server.
#
# WHY -displayfd: the server picks a free number itself and writes it only once it accepts
# clients. Guessed numbers collide between parallel runs, and fixed pauses are too short
# on a loaded machine.
import os, select, subprocess, time

START_TIMEOUT = 120.0


def start(width=800, height=600, options=(), prefix=(), **popen_args):
    """Start Xvfb; returns (process, display number) once it is ready."""
    read_end, write_end = os.pipe()
    command = [*prefix, "Xvfb", "-displayfd", str(write_end), "-screen", "0",
               "%dx%dx24" % (width, height), "-nolisten", "tcp", *options]
    popen_args.setdefault("stdout", subprocess.DEVNULL)
    popen_args.setdefault("stderr", subprocess.DEVNULL)
    process = subprocess.Popen(command, pass_fds=(write_end,), **popen_args)
    os.close(write_end)
    try:
        return process, _read_number(read_end)
    except BaseException:
        process.kill()
        process.wait()
        raise
    finally:
        os.close(read_end)


def _read_number(fd):
    text = b""
    end = time.monotonic() + START_TIMEOUT
    while not text.endswith(b"\n"):
        ready = select.select([fd], [], [], max(0.0, end - time.monotonic()))[0]
        chunk = os.read(fd, 16) if ready else b""
        if not chunk:
            raise SystemExit("Xvfb did not start")
        text += chunk
    return int(text)
