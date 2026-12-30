#!/usr/bin/env python3
"""Translate the generated compile-scale Rust workspace to Firn: same functions, same module graph.

usage: rs2fi.py <rust workspace> <output directory>
"""
import re
import sys
from pathlib import Path

WRAPPING_OPERATORS = {"add": "+%", "mul": "*%"}
ENTRY_SEED = 1311768467463790320


def matching_bracket(text, start, step):
    """The partner of the bracket at `start`, searching in direction `step`."""
    opener = "(" if step > 0 else ")"
    depth, at = 0, start
    while True:
        if text[at] in "()":
            depth += 1 if text[at] == opener else -1
        if depth == 0:
            return at
        at += step


def rewrite_wrapping_calls(line):
    while call := re.search(r"\.wrapping_(add|mul)\(", line):
        end = matching_bracket(line, call.end() - 1, 1)
        if line[call.start() - 1] == ")":
            start = matching_bracket(line, call.start() - 1, -1)
        else:
            start = re.search(r"\w+$", line[:call.start()]).start()
        left, right = line[start:call.start()], line[call.end():end]
        line = f"{line[:start]}({left} {WRAPPING_OPERATORS[call[1]]} ({right})){line[end + 1:]}"
    return line


def qualify_paths(text, package):
    """`f01::name` and `pkg_00::name` become module members; also returns the imports."""
    imports = set()

    def qualify(path):
        module = f"{package}_{path[1]}" if path[1].startswith("f") else path[1]
        imports.add(module)
        return f"{module}.{path[2]}"

    return re.sub(r"\b(f\d+|pkg_\d+)::(\w+)", qualify, text), imports


def translate_line(line):
    """The Firn lines for one Rust line; one-line bodies are opened up."""
    line = re.sub(r"^pub(\(crate\))? ", "", line).replace("let mut ", "var ")
    line = rewrite_wrapping_calls(line)
    if body := re.match(r"(fn .*?\{) (.*) \}$", line):
        return [body[1], "    return " + body[2], "}"]
    if loop := re.match(r"(\s*while .*?\{) (.*) \}$", line):
        statements = [part.strip() for part in loop[2].split(";") if part.strip()]
        return [loop[1], *("        " + s for s in statements), "    }"]
    return [re.sub(r";(\s*//.*)?$", r"\1", line)]


def add_returns(body):
    """A trailing expression is Rust's return value; Firn wants the keyword."""
    for i in range(1, len(body)):
        if body[i] == "}" and not re.match(r"\s*(return|\}|let|var)", body[i - 1]):
            body[i - 1] = "    return " + body[i - 1].strip()


def translate_module(text, package):
    text, imports = qualify_paths(text, package)
    text = re.sub(r"(\d)u64\b", r"\1", text)
    exports, body = [], []
    for line in text.split("\n"):
        if line.startswith(("mod ", "#[")):
            continue
        if public := re.match(r"pub(?:\(crate\))? fn (\w+)", line):
            exports.append(public[1])
        body += translate_line(line)
    add_returns(body)
    head = ["profile app"] + [f"import {module}" for module in sorted(imports)]
    if exports:
        head.append("export { " + ", ".join(exports) + " }")
    return "\n".join(head + body) + "\n"


def main_module(last_package):
    return f"""profile app
import std.io
import {last_package}
fn main() -> i32 {{
    let a: u64 = {last_package}.entry({ENTRY_SEED})
    let v: u64 = a ^ {last_package}.sig_probe(a)
    io.print_line(f"{{v}}")
    return 0
}}
"""


def main():
    source, out = Path(sys.argv[1]), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    for file in source.glob("pkg_*/src/*.rs"):
        package = file.parts[-3]
        name = package if file.stem == "lib" else f"{package}_{file.stem}"
        (out / f"{name}.fi").write_text(translate_module(file.read_text(), package))
    last_package = sorted(source.glob("pkg_*"))[-1].name
    (out / "app.fi").write_text(main_module(last_package))


if __name__ == "__main__":
    main()
