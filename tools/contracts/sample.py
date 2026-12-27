#!/usr/bin/env python3
"""The experiment behind "where does the proof run": 30 index conditions in the
shapes of the loops and guards in lib/, proven by the contract prover
(`#[no_panic]`) and by the optimizer's range analysis (release-safe assembly).

Usage: sample.py <firnc> <workdir>
"""
import re
import subprocess
import sys

A = "a: &[u32; 64]"
V = "v: &Vec[u32]"
SAMPLES = [
    (f"{A}", "var s: u32 = 0\n for i in 0..64 { s = s +% a[i] }\n return s"),
    (f"{V}", "var s: u32 = 0\n for i in 0..v.len() { s = s +% v[i] }\n return s"),
    (f"{V}", "var s: u32 = 0\n var i: usize = 0\n while i < v.len() { s = s +% v[i]\n i += 1 }\n return s"),
    (f"{A}, i: usize", "if i < 64 { return a[i] }\n return 0"),
    (f"{A}, i: usize", "if i >= 64 { return 0 }\n return a[i]"),
    (f"{V}, i: usize", "if i < v.len() { return v[i] }\n return 0"),
    (f"{V}, i: usize", "if i >= v.len() { return 0 }\n return v[i]"),
    (f"{A}, i: usize", "return a[i & 63]"),
    (f"{A}, i: usize", "return a[i % 64]"),
    (f"{A}, h: u8", "return a[(h >> 2) as usize]"),
    (f"{A}, h: u8", "return a[(h & 15) as usize]"),
    (f"{V}", "if v.len() > 0 { return v[0] }\n return 0"),
    (f"{V}", "if v.len() > 0 { return v[v.len() - 1] }\n return 0"),
    (f"{V}", "if v.len() >= 4 { return v[0] +% v[1] +% v[2] +% v[3] }\n return 0"),
    (f"{V}, i: usize", "if i + 1 < v.len() { return v[i] +% v[i + 1] }\n return 0"),
    (f"{V}", "var s: u32 = 0\n var i: usize = 0\n while i + 4 <= v.len() { s = s +% v[i] +% v[i + 3]\n i += 4 }\n return s"),
    (f"{V}", "var s: u32 = 0\n for i in 1..v.len() { s = s +% v[i] +% v[i - 1] }\n return s"),
    (f"{V}, n: usize", "var s: u32 = 0\n if n <= v.len() { for i in 0..n { s = s +% v[i] } }\n return s"),
    (f"{V}, i: usize, n: usize", "if i < n && n <= v.len() { return v[i] }\n return 0"),
    (f"{V}, i: usize", "if i < v.len() && v[i] > 0 { return 1 }\n return 0"),
    (f"{V}, i: usize", "if i >= v.len() || v[i] == 0 { return 0 }\n return v[i]"),
    (f"{A}, n: usize", "var s: u32 = 0\n var k: usize = n\n if k > 64 { k = 64 }\n for i in 0..k { s = s +% a[i] }\n return s"),
    (f"{A}", "var s: u32 = 0\n for y in 0..8 { for x in 0..8 { s = s +% a[y * 8 + x] } }\n return s"),
    (f"{V}", "var i: usize = v.len()\n var s: u32 = 0\n while i > 0 { i -= 1\n s = s +% v[i] }\n return s"),
    (f"{V}", "var i: usize = 0\n while i < v.len() && v[i] == 32 { i += 1 }\n if i < v.len() { return v[i] }\n return 0"),
    (f"{V}", "let mid = v.len() / 2\n if mid < v.len() { return v[mid] }\n return 0"),
    (f"{V}", "var lo: usize = 0\n var hi: usize = v.len()\n while lo < hi { let m = lo + (hi - lo) / 2\n if v[m] < 5 { lo = m + 1 } else { hi = m } }\n return lo as u32"),
    (f"{V}, i: usize", "if v.len() < 8 || i > v.len() - 8 { return 0 }\n return v[i + 7]"),
    (f"{A}, i: usize, k: usize", "if i < 32 && k < 32 { return a[i + k] }\n return 0"),
    (f"{V}, w: &Vec[u32]", "var s: u32 = 0\n if v.len() == w.len() { for i in 0..v.len() { s = s +% v[i] +% w[i] } }\n return s"),
]


def build(path, attr):
    text = ["import std.vec", ""]
    for n, (params, body) in enumerate(SAMPLES):
        text.append(f"{attr}fn s{n}({params}) -> u32 {{\n {body}\n}}\n")
    calls = []
    for n, (params, _) in enumerate(SAMPLES):
        names = [p.split(":")[0].strip() for p in params.split(",")]
        args = ", ".join({"a": "&a", "v": "&v", "w": "&v", "h": "1"}.get(x, "1") for x in names)
        calls.append(f" r = r +% s{n}({args})")
    text.append("fn main() -> i32 {\n var v = Vec[u32].new()\n v.push(1)\n let a: [u32; 64] = [0; 64]\n var r: u32 = 0\n"
                + "\n".join(calls) + "\n return (r & 0) as i32\n}\n")
    open(path, "w").write("\n".join(text))


def main():
    firnc, work = sys.argv[1], sys.argv[2]
    build(f"{work}/proof.fi", "#[no_panic]\n")
    out = subprocess.run([firnc, f"{work}/proof.fi", "-o", f"{work}/proof"], capture_output=True, text=True).stderr
    open_by_prover = {int(n) for n in re.findall(r"#\[no_panic\] on 's(\d+)': cannot prove that '.*' is in bounds", out)}
    build(f"{work}/opt.fi", "#[no_inline]\n")
    subprocess.run([firnc, "--emit=asm", "--opt-level=release-safe", f"{work}/opt.fi", "-o", f"{work}/opt.s"], check=True)
    open_by_opt, current = set(), None
    for line in open(f"{work}/opt.s"):
        label = re.match(r"(?:_F0\.)?(\w+):", line)
        if label:
            current = label.group(1)
        if ".Lpanic_index" in line and current and re.fullmatch(r"s\d+", current):
            open_by_opt.add(int(current[1:]))
    total = len(SAMPLES)
    print(f"prover: {total - len(open_by_prover)}/{total} index-safe, open {sorted(open_by_prover)}")
    print(f"range analysis: {total - len(open_by_opt)}/{total} index-safe, open {sorted(open_by_opt)}")


if __name__ == "__main__":
    main()
