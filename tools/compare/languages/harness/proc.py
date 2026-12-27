"""Run one command and record wall time, CPU time and peak memory of its process tree."""
import os
import subprocess
import tempfile
import threading
import time

SAMPLE_SECONDS = 0.005
PAGE_KB = os.sysconf("SC_PAGE_SIZE") // 1024


def _session_rss_kb(session_id):
    total = 0
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        try:
            with open(f"/proc/{entry}/stat") as handle:
                fields = handle.read().rsplit(")", 1)[1].split()
            if int(fields[3]) == session_id:
                total += int(fields[21]) * PAGE_KB
        except (OSError, IndexError, ValueError):
            continue
    return total


def measure(cmd, cwd, env, timeout=600, sample_memory=False):
    """Returns a dict; `code` is negative for a signal and None for a timeout."""
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.perf_counter()
        child = subprocess.Popen(cmd, cwd=cwd, env=env, stdout=out, stderr=err, start_new_session=True)
        peak = [0]
        done = threading.Event()

        def sample():
            while not done.is_set():
                peak[0] = max(peak[0], _session_rss_kb(child.pid))
                done.wait(SAMPLE_SECONDS)

        sampler = threading.Thread(target=sample) if sample_memory else None
        if sampler:
            sampler.start()
        timed_out = threading.Event()

        def kill():
            timed_out.set()
            os.killpg(child.pid, 9)

        timer = threading.Timer(timeout, kill)
        timer.start()
        _, status, usage = os.wait4(child.pid, 0)
        wall = time.perf_counter() - start
        timer.cancel()
        done.set()
        if sampler:
            sampler.join()
        child.returncode = os.waitstatus_to_exitcode(status)
        out.seek(0)
        err.seek(0)
        return {
            "code": None if timed_out.is_set() else child.returncode,
            "wall": wall,
            "cpu": usage.ru_utime + usage.ru_stime,
            # The sampler sees the sum of parallel processes, wait4 catches short peaks of one process.
            "rss_kb": max(peak[0], usage.ru_maxrss),
            "stdout": out.read().decode(errors="replace"),
            "stderr": err.read().decode(errors="replace"),
        }
