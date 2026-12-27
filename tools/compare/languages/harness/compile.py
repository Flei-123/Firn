"""Compiler time and memory on the generated project: cold, and after one changed line."""
import os
import statistics
import tempfile

import project
from proc import measure

REPEATS = 3


def _summary(runs):
    return {
        "wall": statistics.median(r["wall"] for r in runs),
        "cpu": statistics.median(r["cpu"] for r in runs),
        "rss_kb": max(r["rss_kb"] for r in runs),
    }


def _checked(run, command):
    if run["code"] != 0:
        raise RuntimeError(f"{command} failed: {(run['stderr'] or run['stdout'])[:800]}")
    return run


def _mode(language, mode):
    cold, warm, unchanged = [], [], []
    for repeat in range(REPEATS):
        # A fresh directory and HOME per repeat: that is what makes the first build cold.
        with tempfile.TemporaryDirectory() as home:
            root = os.path.join(home, "gen")
            project.generate(language.name, root)
            env = language.environment(home)
            command = language.project_command(mode)
            cold.append(_checked(measure(command, root, env, sample_memory=True), command))
            unchanged.append(_checked(measure(command, root, env, sample_memory=True), command))
            project.edit_one_line(language.name, root, repeat + 1)
            warm.append(_checked(measure(command, root, env, sample_memory=True), command))
    return {"cold": _summary(cold), "warm": _summary(warm), "unchanged": _summary(unchanged)}


def run(language, suite):
    with tempfile.TemporaryDirectory() as root:
        project.generate(language.name, root)
        results = {"lines": project.line_count(root)}
    for mode in language.compile_modes:
        try:
            results[mode] = _mode(language, mode)
        except RuntimeError as failure:
            results[mode] = {"error": str(failure)}
    return results
