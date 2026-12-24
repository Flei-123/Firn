"""Score the language probes: which decided features work, in which compiler? See README.md."""
import argparse
import concurrent.futures
import dataclasses
import os
import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
GREEN = HERE / "green.txt"
SECTION = re.compile(r"^--- (out|err|exit|reject|flags|file)\b ?(.*)$")


@dataclasses.dataclass
class Probe:
    area: str
    name: str
    source: str = ""
    files: dict = dataclasses.field(default_factory=dict)
    flags: list = dataclasses.field(default_factory=list)
    out: str | None = None
    err: list = dataclasses.field(default_factory=list)
    exit: int = 0
    reject: str | None = None


def parse_probe(area, name, body):
    probe = Probe(area, name)
    kind, arg, chunks = "source", "", {}
    for line in body:
        head = SECTION.match(line)
        if head:
            kind, arg = head.groups()
            chunks[(kind, arg)] = []
        else:
            chunks.setdefault((kind, arg), []).append(line)
    for (kind, arg), lines in chunks.items():
        text = "\n".join(lines).strip("\n")
        if kind == "source":
            probe.source = text + "\n"
        elif kind == "file":
            probe.files[arg] = text + "\n"
        elif kind == "flags":
            probe.flags = arg.split()
        elif kind == "exit":
            probe.exit = int(arg)
        elif kind == "reject":
            probe.reject = arg
        elif kind == "err":
            probe.err = text.split("\n")
        else:
            probe.out = text
    return probe


def load(paths):
    probes = []
    for path in paths:
        name, body = None, []
        for line in [*path.read_text().split("\n"), "=== "]:
            if line.startswith("=== "):
                if name:
                    probes.append(parse_probe(path.stem, name, body))
                name, body = line[4:].strip(), []
            else:
                body.append(line)
    return probes


def compile_command(compiler, level, probe, source, exe):
    return [compiler, f"--opt-level={level}", *probe.flags, "-o", exe, source]


def check_rejected(probe, build):
    text = build.stderr + build.stdout
    if build.returncode == 0:
        return "accepted, must be an error"
    if "panicked at" in text or build.returncode < 0:
        return "compiler crashed"
    return "" if probe.reject in text else f"other message: {first_error(text)}"


def first_error(text):
    lines = [line for line in text.splitlines() if "error" in line.lower()]
    return (lines or text.splitlines() or ["no message"])[0][:140]


def run_probe(compiler, level, probe):
    """Return an empty string when the probe behaves as decided, else what went wrong."""
    with tempfile.TemporaryDirectory(prefix="langprobe-") as tmp:
        work = pathlib.Path(tmp)
        for name, text in {"main.fi": probe.source, **probe.files}.items():
            (work / name).write_text(text)
        env = dict(os.environ, FIRNLIB=os.environ.get("FIRNLIB", str(ROOT / "lib")))
        try:
            build = subprocess.run(compile_command(compiler, level, probe, work / "main.fi", work / "a.out"),
                                   env=env, capture_output=True, text=True, errors="replace", timeout=180)
            if probe.reject is not None:
                return check_rejected(probe, build)
            if build.returncode != 0:
                return first_error(build.stderr + build.stdout)
            run = subprocess.run([work / "a.out"], capture_output=True, text=True, errors="replace", timeout=30)
        except subprocess.TimeoutExpired as late:
            return f"timeout after {late.timeout:.0f} s"
    if run.returncode != probe.exit:
        return f"exit {run.returncode}, expected {probe.exit}: {run.stderr.strip()[:100]}"
    if probe.out is not None and run.stdout.rstrip("\n") != probe.out:
        return f"printed {run.stdout.strip()[:100]!r}"
    missing = [line for line in probe.err if line not in run.stderr]
    return f"stderr lacks {missing[0]!r}" if missing else ""


def print_scores(probes, notes, quiet):
    for area in dict.fromkeys(p.area for p in probes):
        rows = [p for p in probes if p.area == area]
        print(f"{area:20} {sum(not notes[p.name] for p in rows):3} of {len(rows)}")
        for p in rows if not quiet else []:
            print(f"  {'ok  ' if not notes[p.name] else 'MISS'} {p.name:32} {notes[p.name]}")
    print(f"total {sum(not n for n in notes.values())} of {len(probes)}")


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("compiler", help="path of firnc0 or firnc1")
    ap.add_argument("areas", nargs="*", help="areas (file names without .probe) or probe names")
    ap.add_argument("--level", default="dev-fast")
    ap.add_argument("--gate", action="store_true", help="fail when a probe listed in green.txt is red")
    ap.add_argument("--update", action="store_true", help="add newly green probes to green.txt")
    ap.add_argument("--quiet", action="store_true", help="one line per area")
    args = ap.parse_args()

    probes = load(sorted(HERE.glob("*.probe")))
    if args.areas:
        probes = [p for p in probes if p.area in args.areas or p.name in args.areas]
    compiler = str(pathlib.Path(args.compiler).resolve())
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        results = pool.map(lambda p: run_probe(compiler, args.level, p), probes)
        notes = {p.name: note for p, note in zip(probes, results)}
    print_scores(probes, notes, args.quiet)

    green = set(GREEN.read_text().split()) if GREEN.exists() else set()
    if args.update:
        GREEN.write_text("\n".join(sorted(green | {n for n, note in notes.items() if not note})) + "\n")
    lost = sorted(n for n in green if notes.get(n))
    if args.gate and lost:
        print("lost probes: " + ", ".join(lost))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
