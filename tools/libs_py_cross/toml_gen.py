#!/usr/bin/env python3
"""Writes tests/7221_std_toml.fi: std.toml against CPython `tomllib`."""
import datetime as dt
import math
import random
import struct
import tomllib

SEED = 20261223

FIXED = [
    'title = "TOML"\n\n[owner]\nname = "Tom"\ndob = 1979-05-27T07:32:00-08:00\n',
    "a.b.c = 1\na.b.d = 2\n[a.e]\nf = 3\n",
    '[[fruit]]\nname = "apple"\n[fruit.physical]\ncolor = "red"\n[[fruit.variety]]\nname = "red"\n'
    '[[fruit]]\nname = "banana"\n[[fruit.variety]]\nname = "plantain"\n',
    'pt = { x = 1, y = { z = "a" }, w.q = 2 }\narr = [\n  1, # one\n  2,\n]\nnest = [[1, 2], ["a"], [{a=1}]]\n',
    's = """\nRoses \\\n    are red\n"""\nl = \'\'\'\nraw \\n "" text\'\'\'\nq = """a ""quoted"" b"""\n',
    '"quoted key" = 1\n\'a.b\' = 2\n[x."y.z"]\nk = "\\u00e9\\U0001F600\\t"\n',
    "i = +99\nj = -0\nk = 1_000_000\nh = 0xDEAD_beef\no = 0o755\nb = 0b1101\nmin = -9223372036854775808\n",
    "f = 3.1415\ng = -2E-2\nh = 5e+22\ni = 224_617.445_991\nj = -inf\nk = nan\nz = 1.0\n",
    "d = 1979-05-27\nt = 07:32:00\nldt = 1979-05-27 07:32:00.999999\n",
    "[a.b.c]\nx = 1\n[a]\ny = 2\n",
    "# only a comment\r\n\r\nkey = \"v\"\r\n",
]

INVALID = [
    "a = 1\na = 2", "[t]\n[t]", "a = 01", "a = 1__0", "a = _1", "a = .5", "a = 5.", "a = \"x",
    "a = 'x\ny'", "[t", "a 1", "a = 1 b = 2", "a = [1 2]", "a = {x=1,}", "a = {x=1}\n[a.y]",
    "a = [1]\n[[a]]", "a.b = 1\na.b.c = 2", "a = \"\\q\"", "a = tru", "= 1",
    "a = \"\\uD800\"", "[[t]]\n[t]", "a = +0x1", "t = {a = 1, a = 2}", "a = 1\n[a]", "a = \"\x01\"",
]


def lit(text):
    out = []
    for ch in text:
        if ch in '\\"':
            out.append("\\" + ch)
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\r":
            out.append("\\r")
        else:
            out.append(ch)
    return '"' + "".join(out) + '"'


def join(prefix, name):
    part = '"%s"' % name if ("." in name or '"' in name or name == "") else name
    return prefix + "." + part if prefix else part


def flatten(value, path, raw_dates, out):
    if isinstance(value, dict):
        out.append(("table", path, None))
        for k, v in value.items():
            flatten(v, join(path, k), raw_dates, out)
    elif isinstance(value, list):
        out.append(("arr", path, len(value)))
        for i, v in enumerate(value):
            flatten(v, join(path, str(i)), raw_dates, out)
    elif isinstance(value, bool):
        out.append(("bool", path, value))
    elif isinstance(value, int):
        out.append(("int", path, value))
    elif isinstance(value, float):
        out.append(("float", path, value))
    elif isinstance(value, str):
        out.append(("str", path, value))
    else:
        out.append(("date", path, None))


def check_line(entry):
    kind, path, value = entry
    p = lit(path)
    if kind == "table":
        return f"    is_kind(&d, {p}, toml.TABLE)"
    if kind == "date":
        return f"    is_kind(&d, {p}, toml.DATETIME)"
    if kind == "arr":
        return f"    is_array(&d, {p}, {value})"
    if kind == "bool":
        return f"    is_bool(&d, {p}, {str(value).lower()})"
    if kind == "int":
        text = f"0 - 9223372036854775807 - 1" if value == -(2**63) else str(value)
        return f"    is_int(&d, {p}, {text})"
    if kind == "float":
        if math.isnan(value):
            return f"    is_nan(&d, {p})"
        bits = struct.unpack("<Q", struct.pack("<d", value))[0]
        return f"    is_float(&d, {p}, {bits})"
    return f"    is_str(&d, {p}, {lit(value)})"


def random_scalar(rng):
    kind = rng.randrange(5)
    if kind == 0:
        n = rng.randrange(-10**15, 10**15)
        return rng.choice([str(n), f"{n:_}", hex(abs(n)), oct(abs(n)), bin(abs(n) % 4096)])
    if kind == 1:
        x = rng.uniform(-1e6, 1e6) * 10 ** rng.randrange(-20, 20)
        return repr(x)
    if kind == 2:
        return rng.choice(["true", "false"])
    alphabet = "ab cd\"\\\n\tü€ #=[]{},.'"
    text = "".join(rng.choice(alphabet) for _ in range(rng.randrange(0, 14)))
    if kind == 3 and "'" not in text and "\n" not in text and "\t" not in text:
        return "'" + text + "'"
    escaped = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t")
    return '"' + escaped + '"'


def random_value(rng, depth):
    roll = rng.randrange(8)
    if depth < 2 and roll == 0:
        return "[" + ", ".join(random_value(rng, depth + 1) for _ in range(rng.randrange(4))) + "]"
    if depth < 2 and roll == 1:
        return "{" + ", ".join(f"k{i} = {random_value(rng, depth + 1)}" for i in range(rng.randrange(4))) + "}"
    return random_scalar(rng)


def random_doc(rng):
    lines = []
    for i in range(rng.randrange(1, 5)):
        lines.append(f"top{i} = {random_value(rng, 0)}")
    for t in range(rng.randrange(0, 4)):
        lines.append(rng.choice([f"[t{t}]", f"[ t{t} . sub ]", f"[[list]]"]) + rng.choice(["", "  # c"]))
        for i in range(rng.randrange(0, 4)):
            key = rng.choice([f"k{i}", f"'k {i}'", f"d{i}.e", f'"q{i}"'])
            lines.append(f"  {key}={random_value(rng, 0)}")
    return "\n".join(lines) + "\n"


def main():
    rng = random.Random(SEED)
    cases = []
    for text in FIXED + [random_doc(rng) for _ in range(40)]:
        entries = []
        for key, value in tomllib.loads(text).items():
            flatten(value, join("", key), None, entries)
        cases.append((text, entries))
    body = []
    for i, (text, entries) in enumerate(cases):
        body.append(f"fn case_{i}() {{\n    var d: toml.Toml = toml.new()\n    load(&d, {lit(text)}, {i}, {len(entries)})")
        body.extend(check_line(e) for e in entries)
        body.append("    toml.free(&d)\n}\n")
    for text in INVALID:
        try:
            tomllib.loads(text)
            raise SystemExit(f"tomllib accepts {text!r}")
        except tomllib.TOMLDecodeError:
            pass
    body.append("fn invalid_cases() {")
    # Python has big integers, `std.toml` stops at i64
    body.extend(f"    rejects({lit(t)})" for t in ["a = 9223372036854775808", "a = -9223372036854775809"])
    body.extend(f"    rejects({lit(t)})" for t in INVALID)
    body.append("}\n")
    body.append("fn main() -> i32 {")
    body.extend(f"    case_{i}()" for i in range(len(cases)))
    body.append("    invalid_cases()\n    unsafe { return fails }\n}")
    print(HEADER + "\n".join(body))


HEADER = """// expect_exit: 0
// tests/7221_std_toml.fi -- std.toml against CPython `tomllib`.
// GENERATED by tools/libs_py_cross/toml_gen.py -- do not edit by hand.
import std.toml

static mut fails: i32 = 0

fn check(ok: bool, what: str) {
    if ok { return }
    println(what)
    unsafe { fails += 1 }
}

fn load(d: *mut toml.Toml, text: str, id: i32, count: usize) {
    let ok: bool = toml.parse(d, text)
    var line: usize = 0
    var message: str = ""
    unsafe {
        line = (*d).line
        message = (*d).message
    }
    check(ok, f"case {id}: line {line}: {message}")
    let got: usize = toml.size(d)
    check(got == count, f"case {id}: {got} entries, expected {count}")
}

fn is_kind(d: *mut toml.Toml, p: str, k: u32) { check(toml.kind(d, p) == k, f"kind of {p}") }
fn is_array(d: *mut toml.Toml, p: str, n: i64) { check(toml.kind(d, p) == toml.ARRAY && toml.len(d, p) == n, f"array {p}") }
fn is_bool(d: *mut toml.Toml, p: str, v: bool) { check(toml.kind(d, p) == toml.BOOL && toml.get_bool(d, p, !v) == v, f"bool {p}") }
fn is_int(d: *mut toml.Toml, p: str, v: i64) { check(toml.kind(d, p) == toml.INT && toml.get_int(d, p, v +% 1) == v, f"int {p}") }
fn is_str(d: *mut toml.Toml, p: str, v: str) { check(toml.kind(d, p) == toml.STRING && toml.get_str(d, p, "?") == v, f"str {p}") }

fn is_float(d: *mut toml.Toml, p: str, bits: u64) {
    let x: f64 = toml.get_float(d, p, 0.0)
    check(toml.kind(d, p) == toml.FLOAT && __bits(x) == bits, f"float {p}")
}

fn is_nan(d: *mut toml.Toml, p: str) {
    let x: f64 = toml.get_float(d, p, 0.0)
    check(x != x, f"nan {p}")
}

fn rejects(text: str) {
    var d: toml.Toml = toml.new()
    check(!toml.parse(&d, text), f"accepted: {text}")
    toml.free(&d)
}

"""

main()
