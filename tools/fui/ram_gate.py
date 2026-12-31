#!/usr/bin/env python3
"""Measures the private memory of the example apps and fails above the limits (called by ram_gate.sh).

Judged is `Anonymous` of smaps_rollup, not PSS: it does not move with what else runs on the server, and file
pages (program, shared libraries, mapped fonts) are not in it. usage: ram_gate.py <native|windows> <binary dir> <data dir>
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))  # tools/, also under -I
import xserver  # noqa: E402

SAMPLE_S = 0.5
STABLE_KB = 64
WINE = "/usr/lib/wine/wine64"


class Target:
    """One way of running an app. Limits are MB, about 2 MB above what was measured on 2026-12-31."""

    def __init__(self, limits, painted_mb, stable_samples, timeout_s):
        self.limits = limits
        self.painted_kb = painted_mb * 1024  # below this the app has not painted yet
        self.stable_samples = stable_samples
        self.timeout_s = timeout_s


TARGETS = {
    # measured: dash 11.7, form 13.0, files 15.8, settings 10.5; two window buffers alone exceed 6 MB
    "native": Target({"dash": 13.5, "form": 15.0, "files": 18.0, "settings": 12.5}, 6, 6, 90),
    # measured under Wine 8: dash 42.7, form 41.7, files 45.4, settings 44.3 (Wine itself is most of it)
    "windows": Target({"dash": 45.0, "form": 44.0, "files": 48.0, "settings": 47.0}, 36, 8, 180),
}


def rollup(pid):
    with open("/proc/%d/smaps_rollup" % pid) as f:
        rows = (line.split() for line in f)
        return {r[0][:-1]: int(r[1]) for r in rows if r[0].endswith(":")}


def settled_memory(proc, target):
    """smaps_rollup once the private memory has stopped moving."""
    seen = []
    end = time.monotonic() + target.timeout_s
    while time.monotonic() < end:
        time.sleep(SAMPLE_S)
        if proc.poll() is not None:
            raise RuntimeError("the app ended with %d" % proc.returncode)
        now = rollup(proc.pid)
        seen = (seen + [now["Anonymous"]])[-target.stable_samples:]
        if len(seen) == target.stable_samples and max(seen) - min(seen) <= STABLE_KB and seen[-1] > target.painted_kb:
            return now
    raise RuntimeError("memory did not settle within %d s" % target.timeout_s)


def measure(command, env, cwd, target):
    proc = subprocess.Popen(command + ["--theme", "dark"], env=env, cwd=cwd,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        return settled_memory(proc, target)
    finally:
        proc.kill()
        proc.wait()


def launch(kind, binaries, app):
    """The command line of one app. Wine loads the program in the process started here."""
    if kind == "windows":
        return [WINE, os.path.join(binaries, app + ".exe")]
    return [os.path.join(binaries, app)]


def main(kind, binaries, data):
    target = TARGETS[kind]
    server, number = xserver.start(1100, 700, options=("-ac",))
    if kind == "windows":
        data = "Z:" + data
    env = dict(os.environ, DISPLAY=":%d" % number, FUI_DATA_DIR=data)
    env.pop("FIRNLIB", None)  # apps then use the system fonts, as installed programs do
    red = []
    try:
        for app, limit in target.limits.items():
            # the working directory picks the drive that /usr/share/fonts is looked up on under Wine
            memory = measure(launch(kind, binaries, app), env, binaries, target)
            private = memory["Anonymous"] / 1024
            ok = private <= limit
            print("  %-9s private %5.1f MB (limit %4.1f)  PSS %5.1f MB  %s"
                  % (app, private, limit, memory["Pss"] / 1024, "OK" if ok else "TOO MUCH"))
            if not ok:
                red.append(app)
    finally:
        server.kill()
        server.wait()
    print("RAM GATE (%s) " % kind + ("FAILED: " + ", ".join(red) if red else "PASSED"))
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2], sys.argv[3]))
