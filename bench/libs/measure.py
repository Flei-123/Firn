"""Runs one side of a case: best CPU time, and instructions per operation under callgrind."""
import os
import re
import resource
import subprocess

TIMED_REPS = 7


def harness_cmd(binary, case, inputs, reps, dump):
    cmd = [binary, case.op, os.path.join(inputs, case.file), str(reps)] + list(case.extra)
    return cmd + ([dump] if dump else [])


def rg_cmd(rg, case, inputs):
    # rg -c counts lines; --count-matches counts occurrences, as the Firn harness does.
    return [rg, "--no-config", "-j1", "-a", "-F", "--count-matches", "--include-zero",
            "--", case.extra[0], os.path.join(inputs, case.file)]


def instructions(cmd, out_file):
    run = subprocess.run(["valgrind", "--tool=callgrind", "--callgrind-out-file=" + out_file] + cmd,
                         capture_output=True, text=True)
    if run.returncode not in (0, 1):
        raise RuntimeError("callgrind failed: %s\n%s" % (" ".join(cmd), run.stderr[-2000:]))
    return int(re.search(r"Collected : (\d+)", run.stderr).group(1))


def harness_run(binary, case, inputs, dump):
    out = subprocess.run(harness_cmd(binary, case, inputs, TIMED_REPS, dump),
                         capture_output=True, text=True, check=True).stdout.split()
    return int(out[0]), int(out[1]) / 1e6


def harness_instructions(binary, case, inputs, work):
    """Two runs that differ by one repetition cancel start-up, loading and the check."""
    counts = [instructions(harness_cmd(binary, case, inputs, reps, None), os.path.join(work, "cg.out"))
              for reps in (1, 2)]
    return counts[1] - counts[0]


def child_cpu():
    used = resource.getrusage(resource.RUSAGE_CHILDREN)
    return used.ru_utime + used.ru_stime


def rg_run(rg, case, inputs, work):
    """rg is a program, not a library: subtract its cost on an empty file."""
    best, check = None, 0
    for _ in range(TIMED_REPS):
        before = child_cpu()
        out = subprocess.run(rg_cmd(rg, case, inputs), capture_output=True, text=True).stdout
        spent = (child_cpu() - before) * 1e3
        best = spent if best is None else min(best, spent)
        check = int(out.strip() or 0)
    empty = os.path.join(work, "empty")
    open(empty, "w").close()
    start = instructions(rg_cmd(rg, case, inputs)[:-1] + [empty], os.path.join(work, "cg.out"))
    full = instructions(rg_cmd(rg, case, inputs), os.path.join(work, "cg.out"))
    return check, best, full - start
