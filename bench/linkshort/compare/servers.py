# SPDX-License-Identifier: MPL-2.0
"""How each server is started on one and on four cores, and what can be read
about its processes."""
import os
import subprocess
import time
import urllib.request

CORE_COUNTS = (1, 4)


def _single(binary, *extra):
    return lambda port, db: [[binary, str(port), db, *extra]]


def _processes(binary, count):
    return lambda port, db: [[binary, str(port), db, "shared"]] * count


# name -> {cores: commands}. A missing entry means: not measured there.
SERVERS = {
    # api.fi is single threaded; on four cores it runs once per core (`shared`).
    "firn": {1: _single("/bin-under-test/api-firn"), 4: _processes("/bin-under-test/api-firn", 4)},
    "firn-before": {1: _single("/bin-under-test/api-firn-before"), 4: _processes("/bin-under-test/api-firn-before", 4)},
    # one process with four threads; only has /health
    "firn-threads": {4: _single("/bin-under-test/health-threads", "4")},
    "blood": {1: _single("/out/api-blood"), 4: _single("/out/api-blood")},
    "blood4": {4: _single("/out/api-blood4", "4")},
    "rattle": {1: _single("/out/api-rattle"), 4: _single("/out/api-rattle")},
    "rust": {1: _single("/out/api-rust"), 4: _single("/out/api-rust")},
}
HEALTH_ONLY = {"firn-threads"}


def available(name):
    probe = next(iter(SERVERS[name].values()))(0, "")[0][0]
    return os.path.exists(probe)


class Running:
    def __init__(self, name, cores, port, db, pin):
        commands = SERVERS[name][cores](port, db)
        self.processes = [subprocess.Popen(["taskset", "-c", pin, *c], stdout=subprocess.DEVNULL,
                                           stderr=subprocess.DEVNULL) for c in commands]
        self._wait(name, port)

    def _wait(self, name, port):
        for _ in range(1500):
            if any(p.poll() is not None for p in self.processes):
                break
            try:
                urllib.request.urlopen("http://127.0.0.1:%d/health" % port, timeout=1).read()
                time.sleep(0.2)
                return
            except OSError:
                time.sleep(0.01)
        self.stop()
        raise RuntimeError("%s did not start" % name)

    def cpu_seconds(self):
        ticks = 0
        for p in self.processes:
            with open("/proc/%d/stat" % p.pid) as f:
                fields = f.read().rsplit(") ", 1)[1].split(" ")
            ticks += int(fields[11]) + int(fields[12])
        return ticks / os.sysconf("SC_CLK_TCK")

    def memory_mb(self, key):
        total = 0
        for p in self.processes:
            with open("/proc/%d/status" % p.pid) as f:
                for line in f:
                    if line.startswith(key + ":"):
                        total += int(line.split()[1])
        return total / 1024

    def backend(self):
        """Which waiting mechanism the first process holds open."""
        kinds = set()
        folder = "/proc/%d/fd" % self.processes[0].pid
        for fd in os.listdir(folder):
            try:
                target = os.readlink(os.path.join(folder, fd))
            except OSError:
                continue
            if "io_uring" in target:
                kinds.add("io_uring")
            elif "eventpoll" in target:
                kinds.add("epoll")
        return "+".join(sorted(kinds)) or "neither"

    def stop(self):
        for p in self.processes:
            p.kill()
        for p in self.processes:
            p.wait()
