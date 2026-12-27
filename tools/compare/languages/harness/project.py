"""Generates the same multi-module project in every language, with a matching line count."""
import os

MODULES = 40
FUNCTIONS = 50
EDIT_TOKEN = "EDITABLE"

FIRN_FUNCTION = """fn f{j}(x: u64) -> u64 {{
    var a: u64 = x +% {j}
    var i: u64 = 0
    while i < 4 {{
        if a % 2 == 0 {{
            a = a / 2
        }} else {{
            a = a *% 3 +% 1
        }}
        i += 1
    }}
    return a
}}
"""
RUST_FUNCTION = """fn f{j}(x: u64) -> u64 {{
    let mut a: u64 = x.wrapping_add({j});
    let mut i: u64 = 0;
    while i < 4 {{
        if a % 2 == 0 {{
            a = a / 2;
        }} else {{
            a = a.wrapping_mul(3).wrapping_add(1);
        }}
        i += 1;
    }}
    a
}}
"""
BLOOD_FUNCTION = """priv fn f{j}(x: u64) -> u64 {{
    let a: u64 = x.wrapping_add({j})
    let i: u64 = 0
    while i < 4 {{
        if a % 2 == 0 {{
            a = a / 2
        }} else {{
            a = a.wrapping_mul(3).wrapping_add(1)
        }}
        i += 1
    }}
    a
}}
"""


def _write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as handle:
        handle.write(text)


def _calls(template):
    return "".join(template.format(j=j) for j in range(FUNCTIONS))


def _firn(root):
    imports = "".join(f"import m{i:02}\n" for i in range(MODULES))
    body = "".join(f"    s = s +% m{i:02}.run{i:02}({i})\n" for i in range(MODULES))
    _write(f"{root}/main.fi", f"import std.io\n{imports}\nfn main() -> i32 {{\n    var s: u64 = 0 // {EDIT_TOKEN}\n{body}    io.print_line(f\"{{s}}\")\n    return 0\n}}\n")
    for i in range(MODULES):
        run = "".join(f"    s = s +% f{j}(x)\n" for j in range(FUNCTIONS))
        _write(f"{root}/m{i:02}.fi", f"export {{ run{i:02} }}\n\n{_calls(FIRN_FUNCTION)}\nfn run{i:02}(x: u64) -> u64 {{\n    var s: u64 = 0 // {EDIT_TOKEN}\n{run}    return s\n}}\n")


def _rust(root):
    mods = "".join(f"mod m{i:02};\n" for i in range(MODULES))
    body = "".join(f"    s = s.wrapping_add(m{i:02}::run({i}));\n" for i in range(MODULES))
    _write(f"{root}/Cargo.toml", '[package]\nname = "gen"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\n')
    _write(f"{root}/src/main.rs", f"{mods}\nfn main() {{\n    let mut s: u64 = 0; // {EDIT_TOKEN}\n{body}    println!(\"{{s}}\");\n}}\n")
    for i in range(MODULES):
        run = "".join(f"    s = s.wrapping_add(f{j}(x));\n" for j in range(FUNCTIONS))
        _write(f"{root}/src/m{i:02}.rs", f"{_calls(RUST_FUNCTION)}\npub fn run(x: u64) -> u64 {{\n    let mut s: u64 = 0; // {EDIT_TOKEN}\n{run}    s\n}}\n")


def _blood(root):
    body = "".join(f"    s = s.wrapping_add(gen.m{i:02}.run({i}))\n" for i in range(MODULES))
    _write(f"{root}/package.blood", 'Package {\n    name: "gen"\n    version: "0.1.0"\n    entry: "gen.main"\n}\n')
    _write(f"{root}/main.blood", f"namespace gen\n\npub fn main() needs {{ std.sys.Stdio }} fails {{ std.sys.IoError }} {{\n    let s: u64 = 0 // {EDIT_TOKEN}\n{body}    std.sys.Stdio.write_out(\"$s\\n\")?\n}}\n")
    for i in range(MODULES):
        run = "".join(f"    s = s.wrapping_add(f{j}(x))\n" for j in range(FUNCTIONS))
        _write(f"{root}/m{i:02}.blood", f"namespace gen.m{i:02}\n\n{_calls(BLOOD_FUNCTION)}\npub fn run(x: u64) -> u64 {{\n    let s: u64 = 0 // {EDIT_TOKEN}\n{run}    s\n}}\n")


GENERATORS = {"firn": _firn, "rust": _rust, "blood": _blood}
# The one-line edit: a function body in one module changes its start value.
EDIT_FILES = {"firn": "m07.fi", "rust": "src/m07.rs", "blood": "m07.blood"}


def generate(language, root):
    GENERATORS[language](root)


def line_count(root):
    total = 0
    for directory, _, files in os.walk(root):
        for name in files:
            if name.endswith((".fi", ".rs", ".blood")) and name != "package.blood":
                with open(os.path.join(directory, name)) as handle:
                    total += sum(1 for _ in handle)
    return total


def edit_one_line(language, root, value):
    path = os.path.join(root, EDIT_FILES[language])
    with open(path) as handle:
        lines = handle.readlines()
    index = next(n for n, line in enumerate(lines) if EDIT_TOKEN in line)
    head = lines[index].split("=")[0]
    end = ";" if language == "rust" else ""
    lines[index] = f"{head}= {value}{end} // {EDIT_TOKEN}\n"
    with open(path, "w") as handle:
        handle.writelines(lines)
