#!/usr/bin/env python3
"""Measures the private memory of the example apps and fails above the limits (called by ram_gate.sh).

Judged is `Anonymous` of smaps_rollup, not PSS: it does not move with what else runs on the server, and file
pages (program, shared libraries, mapped fonts) are not in it. usage: ram_gate.py <binary dir> <data dir>
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))  # tools/, also under -I
import xserver  # noqa: E402

# MB; about 2 MB above what was measured on 2026-12-31 (dash 11.7, form 13.0, files 15.8, settings 10.5).
LIMITS = {"dash": 13.5, "form": 15.0, "files": 18.0, "settings": 12.5}
SAMPLE_S = 0.5
STABLE_SAMPLES = 6
TIMEOUT_S = 90
STABLE_KB = 64
# Below this the app has not painted yet: two window-sized buffers alone are larger.
PAINTED_KB = 6 * 1024


def rollup(pid):
    with open("/proc/%d/smaps_rollup" % pid) as f:
        rows = (line.split() for line in f)
        return {r[0][:-1]: int(r[1]) for r in rows if r[0].endswith(":")}


def settled_memory(proc):
    """smaps_rollup once the private memory has stopped moving."""
    seen = []
    end = time.monotonic() + TIMEOUT_S
    while time.monotonic() < end:
        time.sleep(SAMPLE_S)
        if proc.poll() is not None:
            raise RuntimeError("the app ended with %d" % proc.returncode)
        now = rollup(proc.pid)
        seen = (seen + [now["Anonymous"]])[-STABLE_SAMPLES:]
        if len(seen) == STABLE_SAMPLES and max(seen) - min(seen) <= STABLE_KB and seen[-1] > PAINTED_KB:
            return now
    raise RuntimeError("memory did not settle within %d s" % TIMEOUT_S)


def measure(binary, env):
    proc = subprocess.Popen([binary, "--theme", "dark"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        return settled_memory(proc)
    finally:
        proc.kill()
        proc.wait()


def main(binaries, data):
    server, number = xserver.start(1100, 700, options=("-ac",))
    env = dict(os.environ, DISPLAY=":%d" % number, FUI_DATA_DIR=data)
    env.pop("FIRNLIB", None)  # apps then use the system fonts, as installed programs do
    red = []
    try:
        for app, limit in LIMITS.items():
            memory = measure(os.path.join(binaries, app), env)
            private = memory["Anonymous"] / 1024
            ok = private <= limit
            print("  %-9s private %5.1f MB (limit %4.1f)  PSS %5.1f MB  %s"
                  % (app, private, limit, memory["Pss"] / 1024, "OK" if ok else "TOO MUCH"))
            if not ok:
                red.append(app)
    finally:
        server.kill()
        server.wait()
    print("RAM GATE FAILED: " + ", ".join(red) if red else "RAM GATE PASSED")
    return 1 if red else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
