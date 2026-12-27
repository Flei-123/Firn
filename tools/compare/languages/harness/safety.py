"""Classifies what each language does with a small faulty program."""
import os
import tempfile

from proc import measure

RUN_TIMEOUT = 20


def _first_diagnostic(text):
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    marks = ("error[", "rejected", "panicked", "panic:", "trap:", "refused:")
    errors = [line for line in lines if any(mark in line.lower() for mark in marks)] or \
        [line for line in lines if "error" in line.lower()]
    return (errors or lines or [""])[0][:200]


def _classify(run):
    if run["code"] is None:
        return "hang", ""
    if run["code"] == 0:
        return "silent", run["stdout"].strip()[:80]
    message = _first_diagnostic(run["stderr"] or run["stdout"])
    # A signal without any message is a crash, not a controlled stop.
    if run["code"] < 0 and not message:
        return "crash", f"signal {-run['code']}"
    return "runtime", message


def _one(language, variant, directory, env):
    binary = os.path.join(directory, f"out-{variant}")
    build = measure(language.build_command(variant, binary), directory, env)
    if build["code"] != 0:
        return {"verdict": "build", "detail": _first_diagnostic(build["stderr"] + build["stdout"])}
    verdict, detail = _classify(measure([binary], directory, env, timeout=RUN_TIMEOUT))
    result = {"verdict": verdict, "detail": detail}
    warnings = [line for line in build["stderr"].splitlines() if "warning[" in line or line.startswith("warning:")]
    if warnings:
        result["warning"] = warnings[0][:200]
    return result


def run(language, suite):
    results = {}
    cases = os.path.join(suite, "safety")
    for case in sorted(os.listdir(cases)):
        source = os.path.join(cases, case)
        if not os.path.exists(os.path.join(source, f"main.{language.extension}")):
            continue
        with tempfile.TemporaryDirectory() as root:
            directory = os.path.join(root, case)
            language.prepare(source, directory)
            env = language.environment(root)
            results[case] = {v: _one(language, v, directory, env) for v in language.variants}
    return results
