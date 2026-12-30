#!/usr/bin/env python3
"""
Deterministic 3-scale cross-language compile benchmark generator (compile-scale).

Generates matched linear-chain multi-package workspaces for Blood, Rust (Cargo),
and Go at three scales:
  - small:  3 chained pkgs, 1 file/pkg, 21 fns, ~190-210 LOC, 51 LCG unit tests
  - medium: 10 chained pkgs, 10 files/pkg (100 files), 30 fns/file (3,046 fns), ~35.6k LOC, 100 unit tests
  - large:  50 chained pkgs, 90 files/pkg (4,500 files), 21 fns/file (94,706 fns), ~1.05M LOC, 200 unit tests

Dependency graph is strictly linear:
    pkg_00 -> pkg_01 -> ... -> pkg_{P-1} -> app

Every generated project prints an identical deterministic u64 checksum when run,
with zero unsafe code, zero external dependencies, and zero compiler/lint warnings.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
from pathlib import Path

MASK64 = (1 << 64) - 1
MASK30 = (1 << 30) - 1
INIT_SEED = 0x123456789ABCDEF0
BASE_BODY_SALT = 100001  # odd 6-digit constant
BASE_SIG_SALT = 100007   # 6-digit constant

SCALES = {
    "small": {
        "packages": 3,
        "files_per_pkg": 1,
        "fns_per_file": 5,
        "tests_per_pkg": 17,  # 3 * 17 = 51
        "small_mode": True,
        "target_loc_note": "~150-300 LOC, ~20 fns, 51 unit tests",
    },
    "medium": {
        "packages": 10,
        "files_per_pkg": 10,
        "fns_per_file": 30,
        "tests_per_pkg": 10,  # 10 * 10 = 100
        "small_mode": False,
        "base_body_lines": 8,
        "extra_mod": 1,       # all 29 helpers get 9 body lines (11 lines/fn) -> ~35.6k LOC
        "target_loc_note": "100 files, 3,000 fns, ~35,000 LOC, 100 unit tests",
    },
    "large": {
        "packages": 50,
        "files_per_pkg": 90,
        "fns_per_file": 21,
        "tests_per_pkg": 4,   # 50 * 4 = 200
        "small_mode": False,
        "base_body_lines": 8,
        "extra_mod": 3,       # ~1/3 of 20 helpers get 9 body lines -> ~1.049M LOC
        "target_loc_note": "4,500 files, 94,500 fns, ~1,048,000 LOC, 200 unit tests",
    },
}


def lcg_expected(seed: int) -> int:
    v = seed % 65536
    for _ in range(64):
        v = (v * 1664525 + 1013904223) % 65536
    tri = ((seed + 10) * (seed + 11)) // 2
    return (v * 31 + tri * 17) % 65536


def pkg_name(i: int) -> str:
    return f"pkg_{i:02d}"


def test_name(i: int, m: int, P: int, lang: str) -> str:
    mid = P // 2
    leaf = P - 1
    if m == 0 and i == 0:
        return "TestRoot0" if lang == "go" else "root_t0"
    if m == 0 and i == mid:
        return "TestMid0" if lang == "go" else "mid_t0"
    if m == 0 and i == leaf:
        return "TestLeaf0" if lang == "go" else "leaf_t0"
    if lang == "go":
        return f"TestP{i:02d}T{m:02d}"
    return f"p{i:02d}_t{m:02d}"


def fn_body_steps(i: int, j: int, k: int, n_lines: int, lang: str) -> list[str]:
    """Emit n_lines (8 or 9) of identical SplitMix64-style u64 mixing."""
    c1 = (0x9E3779B97F4A7C15 + i * 1000003 + j * 1009 + k * 37) & MASK64
    c2 = (0xBF58476D1CE4E5B9 + i * 919 + j * 53 + k * 13) & MASK64
    c3 = (0x94D049BB133111EB + i * 313 + j * 17 + k * 7) & MASK64
    c4 = (10001 + i * 97 + j * 31 + k) & MASK64
    sh1 = 17 + (k % 15)
    sh2 = 13 + ((j + k) % 19)
    sh3 = 5 + ((i + k) % 11)
    if lang == "blood":
        lines = [
            f"    let a: u64 = x.wrapping_add({c1}u64)",
            f"    let b: u64 = a ^ (a >> {sh1}u64)",
            f"    let c: u64 = b.wrapping_mul({c2}u64)",
            f"    let d: u64 = c ^ (c >> {sh2}u64)",
            f"    let e: u64 = d.wrapping_mul({c3}u64)",
            f"    let f: u64 = e ^ (e >> 31u64)",
            f"    let g: u64 = f.wrapping_add({c4}u64)",
        ]
        if n_lines >= 9:
            lines.append(f"    let h: u64 = g ^ (g << {sh3}u64)")
            lines.append("    h.wrapping_add(x >> 3u64)")
        else:
            lines.append("    g.wrapping_add(x >> 3u64)")
        return lines
    elif lang == "rust":
        lines = [
            f"    let a: u64 = x.wrapping_add({c1}u64);",
            f"    let b: u64 = a ^ (a >> {sh1}u64);",
            f"    let c: u64 = b.wrapping_mul({c2}u64);",
            f"    let d: u64 = c ^ (c >> {sh2}u64);",
            f"    let e: u64 = d.wrapping_mul({c3}u64);",
            f"    let f: u64 = e ^ (e >> 31u64);",
            f"    let g: u64 = f.wrapping_add({c4}u64);",
        ]
        if n_lines >= 9:
            lines.append(f"    let h: u64 = g ^ (g << {sh3}u64);")
            lines.append("    h.wrapping_add(x >> 3u64)")
        else:
            lines.append("    g.wrapping_add(x >> 3u64)")
        return lines
    else:  # go
        lines = [
            f"\ta := x + {c1}",
            f"\tb := a ^ (a >> {sh1})",
            f"\tc := b * {c2}",
            f"\td := c ^ (c >> {sh2})",
            f"\te := d * {c3}",
            f"\tf := e ^ (e >> 31)",
            f"\tg := f + {c4}",
        ]
        if n_lines >= 9:
            lines.append(f"\th := g ^ (g << {sh3})")
            lines.append("\treturn h + (x >> 3)")
        else:
            lines.append("\treturn g + (x >> 3)")
        return lines


def n_body_lines(k: int, cfg: dict) -> int:
    base = cfg["base_body_lines"]
    mod = cfg["extra_mod"]
    return base + (1 if (mod > 0 and (k % mod == 0)) else 0)


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def gen_blood(root: Path, cfg: dict) -> dict:
    P = cfg["packages"]
    F = cfg["files_per_pkg"]
    K = cfg["fns_per_file"]
    T = cfg["tests_per_pkg"]
    mid = P // 2
    leaf = P - 1
    small = cfg["small_mode"]

    names = [pkg_name(i) for i in range(P)] + ["app"]
    write_text(root / "workspace.blood", "Workspace { members: " + json.dumps(names) + " }\n")

    pkg_files = 0
    fn_count = 0
    test_count = 0

    for i in range(P):
        pn = pkg_name(i)
        prev = pkg_name(i - 1) if i > 0 else None
        deps = f', deps: [Dep {{ name: "{prev}" }}]' if prev else ""
        write_text(root / pn / "package.blood", f'Package {{ name: "{pn}", src: "src"{deps} }}\n')

        if small:
            lines = [f"namespace {pn}"]
            if i == 0:
                lines += [
                    "priv fn lcg_step(x: u64) -> u64 {",
                    "    (x.wrapping_mul(1664525u64).wrapping_add(1013904223u64)) % 65536u64",
                    "}",
                    "priv fn lcg_n(seed: u64, n: u64) -> u64 {",
                    "    let v: u64 = seed % 65536u64",
                    "    let idx: u64 = 0u64",
                    "    while idx < n {",
                    "        v = lcg_step(v)",
                    "        idx = idx + 1u64",
                    "    }",
                    "    v",
                    "}",
                    "priv fn tri(n: u64) -> u64 {",
                    "    (n.wrapping_mul(n + 1u64)) / 2u64",
                    "}",
                    "priv fn mix2(a: u64, b: u64) -> u64 {",
                    "    (a.wrapping_mul(31u64).wrapping_add(b.wrapping_mul(17u64))) % 65536u64",
                    "}",
                    "pub fn fold_sum(seed: u64) -> u64 {",
                    "    mix2(lcg_n(seed, 64u64), tri(seed + 10u64))",
                    "}",
                ]
                fn_count += 5
            else:
                lines += [
                    "pub fn fold_sum(seed: u64) -> u64 {",
                    f"    {prev}.fold_sum(seed)",
                    "}",
                ]
                fn_count += 1
            if i == mid:
                lines.append("// EDIT_COMMENT_MARKER")
            lines += [
                "priv fn edit_kernel(x: u64) -> u64 {",
                f"    let salt: u64 = {BASE_BODY_SALT}u64 // EDIT_BODY_MARKER",
                "    x.wrapping_mul(6364136223846793005u64).wrapping_add(salt)",
                "}",
                "priv fn w_00_01(x: u64) -> u64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 1, 9, "blood"))
            lines += [
                "}",
                "priv fn w_00_02(x: u64) -> u64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 2, 9, "blood"))
            lines += ["}"]
            fn_count += 3
            if i == mid:
                lines += [
                    "// SIG_DEF_BEGIN",
                    "pub fn sig_probe(x: u64) -> u64 {",
                    f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT}u64)",
                    "}",
                    "// SIG_DEF_END",
                ]
            else:
                lines += [
                    "pub fn sig_probe(x: u64) -> u64 {",
                    f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT + i}u64)",
                    "}",
                ]
            fn_count += 1
            lines.append("pub fn entry(x: u64) -> u64 {")
            if prev:
                lines.append(f"    let acc: u64 = {prev}.entry(x)")
                if i == mid + 1:
                    lines += [
                        "    // SIG_CALL_BEGIN",
                        f"    let sp: u64 = {prev}.sig_probe(acc)",
                        "    // SIG_CALL_END",
                    ]
                else:
                    lines.append(f"    let sp: u64 = {prev}.sig_probe(acc)")
                lines.append("    let mixed: u64 = w_00_02(w_00_01(acc ^ sp).wrapping_add(edit_kernel(acc)))")
            else:
                lines.append("    let mixed: u64 = w_00_02(w_00_01(x).wrapping_add(edit_kernel(x)))")
            lines.append("    mixed ^ fold_sum((x & 255u64) + 1u64)")
            lines.append("}")
            fn_count += 1
            for m in range(T):
                seed = i * T + m + 1
                exp = lcg_expected(seed)
                tn = test_name(i, m, P, "blood")
                if m == 0:
                    lines.append(f'test "{tn}" {{ assert fold_sum({seed}u64) == {exp}u64 && (edit_kernel(0u64) & 1u64) == 1u64 }}')
                else:
                    lines.append(f'test "{tn}" {{ assert fold_sum({seed}u64) == {exp}u64 }}')
                test_count += 1
            write_text(root / pn / "src" / "f00.blood", "\n".join(lines) + "\n")
            pkg_files += 1
            continue

        # Medium / Large
        for j in range(F):
            lines = [f"namespace {pn}"]
            if j == 0 and i == mid:
                lines.append("// EDIT_COMMENT_MARKER")
            if j == 0:
                if i == 0:
                    lines += [
                        "priv fn lcg_step(x: u64) -> u64 { (x.wrapping_mul(1664525u64).wrapping_add(1013904223u64)) % 65536u64 }",
                        "priv fn lcg_n(seed: u64, n: u64) -> u64 {",
                        "    let v: u64 = seed % 65536u64",
                        "    let idx: u64 = 0u64",
                        "    while idx < n { v = lcg_step(v); idx = idx + 1u64 }",
                        "    v",
                        "}",
                        "priv fn tri(n: u64) -> u64 { (n.wrapping_mul(n + 1u64)) / 2u64 }",
                        "priv fn mix2(a: u64, b: u64) -> u64 { (a.wrapping_mul(31u64).wrapping_add(b.wrapping_mul(17u64))) % 65536u64 }",
                        "pub fn fold_sum(seed: u64) -> u64 { mix2(lcg_n(seed, 64u64), tri(seed + 10u64)) }",
                    ]
                    fn_count += 5
                else:
                    lines.append(f"pub fn fold_sum(seed: u64) -> u64 {{ {prev}.fold_sum(seed) }}")
                    fn_count += 1
                lines += [
                    "priv fn edit_kernel(x: u64) -> u64 {",
                    f"    let salt: u64 = {BASE_BODY_SALT}u64 // EDIT_BODY_MARKER",
                    "    x.wrapping_mul(6364136223846793005u64).wrapping_add(salt)",
                    "}",
                ]
                fn_count += 1
                if i == mid:
                    lines += [
                        "// SIG_DEF_BEGIN",
                        "pub fn sig_probe(x: u64) -> u64 {",
                        f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT}u64)",
                        "}",
                        "// SIG_DEF_END",
                    ]
                else:
                    lines.append(f"pub fn sig_probe(x: u64) -> u64 {{ (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT + i}u64) }}")
                fn_count += 1

            for k in range(1, K):
                lines.append(f"priv fn w_{j:02d}_{k:02d}(x: u64) -> u64 {{")
                lines.extend(fn_body_steps(i, j, k, n_body_lines(k, cfg), "blood"))
                lines.append("}")
                fn_count += 1

            vis = "priv " if j == 0 else ""
            lines.append(f"{vis}fn f_{j:02d}_eval(x: u64) -> u64 {{")
            lines.append("    let acc: u64 = x")
            if j == 0:
                lines.append("    acc = acc ^ edit_kernel(x)")
            for k in range(1, K):
                lines.append(f"    acc = acc ^ w_{j:02d}_{k:02d}(acc.wrapping_add({k}u64))")
            lines.append("    acc")
            lines.append("}")
            fn_count += 1

            if j == 0:
                lines.append("pub fn entry(x: u64) -> u64 {")
                if prev:
                    lines.append(f"    let acc: u64 = {prev}.entry(x)")
                    if i == mid + 1:
                        lines += [
                            "    // SIG_CALL_BEGIN",
                            f"    let sp: u64 = {prev}.sig_probe(acc)",
                            "    // SIG_CALL_END",
                        ]
                    else:
                        lines.append(f"    let sp: u64 = {prev}.sig_probe(acc)")
                    lines.append("    acc = acc ^ sp")
                else:
                    lines.append("    let acc: u64 = x")
                for fj in range(F):
                    lines.append(f"    acc = acc ^ f_{fj:02d}_eval(acc)")
                lines.append("    acc")
                lines.append("}")
                fn_count += 1

                for m in range(T):
                    seed = i * T + m + 1
                    exp = lcg_expected(seed)
                    tn = test_name(i, m, P, "blood")
                    if m == 0:
                        lines.append(f'test "{tn}" {{ assert fold_sum({seed}u64) == {exp}u64 && (edit_kernel(0u64) & 1u64) == 1u64 }}')
                    else:
                        lines.append(f'test "{tn}" {{ assert fold_sum({seed}u64) == {exp}u64 }}')
                    test_count += 1

            write_text(root / pn / "src" / f"f{j:02d}.blood", "\n".join(lines) + "\n")
            pkg_files += 1

    last = pkg_name(leaf)
    write_text(root / "app" / "package.blood", f'Package {{ name: "app", src: "src", deps: [Dep {{ name: "{last}" }}], entry: "app.main" }}\n')
    app_src = "\n".join([
        "namespace app",
        "priv fn run() needs { std.sys.Stdio } fails { std.sys.IoError } {",
        f"    let a: u64 = {last}.entry({INIT_SEED}u64)",
        f"    let b: u64 = {last}.sig_probe(a)",
        "    let v: u64 = a ^ b",
        '    std.sys.Stdio.write_out("$v\\n")?',
        "}",
        "pub fn main() -> u8 {",
        "    provide { std.sys.SystemStdio } {",
        "        try {",
        "            run()?",
        "            0u8",
        "        } catch {",
        "            std.sys.IoError { .. } => 1u8",
        "        }",
        "    }",
        "}",
    ]) + "\n"
    write_text(root / "app" / "src" / "main.blood", app_src)
    fn_count += 2
    return count_stats(root, ".blood", pkg_files, fn_count, test_count, P, F, K)


def gen_rust(root: Path, cfg: dict) -> dict:
    P = cfg["packages"]
    F = cfg["files_per_pkg"]
    K = cfg["fns_per_file"]
    T = cfg["tests_per_pkg"]
    mid = P // 2
    leaf = P - 1
    small = cfg["small_mode"]

    names = [pkg_name(i) for i in range(P)] + ["app"]
    write_text(root / "Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = " + json.dumps(names) + "\n")

    pkg_files = 0
    fn_count = 0
    test_count = 0

    for i in range(P):
        pn = pkg_name(i)
        prev = pkg_name(i - 1) if i > 0 else None
        toml = f'[package]\nname = "{pn}"\nversion = "0.1.0"\nedition = "2024"\n'
        if prev:
            toml += f'\n[dependencies]\n{prev} = {{ path = "../{prev}" }}\n'
        write_text(root / pn / "Cargo.toml", toml)

        if small:
            lines = []
            if i == 0:
                lines += [
                    "fn lcg_step(x: u64) -> u64 {",
                    "    (x.wrapping_mul(1664525u64).wrapping_add(1013904223u64)) % 65536u64",
                    "}",
                    "fn lcg_n(seed: u64, n: u64) -> u64 {",
                    "    let mut v: u64 = seed % 65536u64;",
                    "    let mut idx: u64 = 0u64;",
                    "    while idx < n {",
                    "        v = lcg_step(v);",
                    "        idx += 1u64;",
                    "    }",
                    "    v",
                    "}",
                    "fn tri(n: u64) -> u64 {",
                    "    (n.wrapping_mul(n + 1u64)) / 2u64",
                    "}",
                    "fn mix2(a: u64, b: u64) -> u64 {",
                    "    (a.wrapping_mul(31u64).wrapping_add(b.wrapping_mul(17u64))) % 65536u64",
                    "}",
                    "pub fn fold_sum(seed: u64) -> u64 {",
                    "    mix2(lcg_n(seed, 64u64), tri(seed + 10u64))",
                    "}",
                ]
                fn_count += 5
            else:
                lines += [
                    "pub fn fold_sum(seed: u64) -> u64 {",
                    f"    {prev}::fold_sum(seed)",
                    "}",
                ]
                fn_count += 1
            if i == mid:
                lines.append("// EDIT_COMMENT_MARKER")
            lines += [
                "fn edit_kernel(x: u64) -> u64 {",
                f"    let salt: u64 = {BASE_BODY_SALT}u64; // EDIT_BODY_MARKER",
                "    x.wrapping_mul(6364136223846793005u64).wrapping_add(salt)",
                "}",
                "fn w_00_01(x: u64) -> u64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 1, 9, "rust"))
            lines += [
                "}",
                "fn w_00_02(x: u64) -> u64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 2, 9, "rust"))
            lines += ["}"]
            fn_count += 3
            if i == mid:
                lines += [
                    "// SIG_DEF_BEGIN",
                    "pub fn sig_probe(x: u64) -> u64 {",
                    f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT}u64)",
                    "}",
                    "// SIG_DEF_END",
                ]
            else:
                lines += [
                    "pub fn sig_probe(x: u64) -> u64 {",
                    f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT + i}u64)",
                    "}",
                ]
            fn_count += 1
            lines.append("pub fn entry(x: u64) -> u64 {")
            if prev:
                lines.append(f"    let acc: u64 = {prev}::entry(x);")
                if i == mid + 1:
                    lines += [
                        "    // SIG_CALL_BEGIN",
                        f"    let sp: u64 = {prev}::sig_probe(acc);",
                        "    // SIG_CALL_END",
                    ]
                else:
                    lines.append(f"    let sp: u64 = {prev}::sig_probe(acc);")
                lines.append("    let mixed: u64 = w_00_02(w_00_01(acc ^ sp).wrapping_add(edit_kernel(acc)));")
            else:
                lines.append("    let mixed: u64 = w_00_02(w_00_01(x).wrapping_add(edit_kernel(x)));")
            lines.append("    mixed ^ fold_sum((x & 255u64) + 1u64)")
            lines.append("}")
            fn_count += 1
            for m in range(T):
                seed = i * T + m + 1
                exp = lcg_expected(seed)
                tn = test_name(i, m, P, "rust")
                if m == 0:
                    lines.append(f"#[test] fn {tn}() {{ assert!(fold_sum({seed}u64) == {exp}u64 && (edit_kernel(0u64) & 1u64) == 1u64); }}")
                else:
                    lines.append(f"#[test] fn {tn}() {{ assert_eq!(fold_sum({seed}u64), {exp}u64); }}")
                test_count += 1
            write_text(root / pn / "src" / "lib.rs", "\n".join(lines) + "\n")
            pkg_files += 1
            continue

        # Medium / Large: j=0 is lib.rs, j=1..F-1 are f01.rs..
        for j in range(F):
            lines = []
            if j == 0:
                if i == mid:
                    lines.append("// EDIT_COMMENT_MARKER")
                for fj in range(1, F):
                    lines.append(f"mod f{fj:02d};")
                if i == 0:
                    lines += [
                        "fn lcg_step(x: u64) -> u64 { (x.wrapping_mul(1664525u64).wrapping_add(1013904223u64)) % 65536u64 }",
                        "fn lcg_n(seed: u64, n: u64) -> u64 {",
                        "    let mut v: u64 = seed % 65536u64;",
                        "    let mut idx: u64 = 0u64;",
                        "    while idx < n { v = lcg_step(v); idx += 1u64; }",
                        "    v",
                        "}",
                        "fn tri(n: u64) -> u64 { (n.wrapping_mul(n + 1u64)) / 2u64 }",
                        "fn mix2(a: u64, b: u64) -> u64 { (a.wrapping_mul(31u64).wrapping_add(b.wrapping_mul(17u64))) % 65536u64 }",
                        "pub fn fold_sum(seed: u64) -> u64 { mix2(lcg_n(seed, 64u64), tri(seed + 10u64)) }",
                    ]
                    fn_count += 5
                else:
                    lines.append(f"pub fn fold_sum(seed: u64) -> u64 {{ {prev}::fold_sum(seed) }}")
                    fn_count += 1
                lines += [
                    "fn edit_kernel(x: u64) -> u64 {",
                    f"    let salt: u64 = {BASE_BODY_SALT}u64; // EDIT_BODY_MARKER",
                    "    x.wrapping_mul(6364136223846793005u64).wrapping_add(salt)",
                    "}",
                ]
                fn_count += 1
                if i == mid:
                    lines += [
                        "// SIG_DEF_BEGIN",
                        "pub fn sig_probe(x: u64) -> u64 {",
                        f"    (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT}u64)",
                        "}",
                        "// SIG_DEF_END",
                    ]
                else:
                    lines.append(f"pub fn sig_probe(x: u64) -> u64 {{ (x & {MASK30}u64).wrapping_add({BASE_SIG_SALT + i}u64) }}")
                fn_count += 1

            for k in range(1, K):
                lines.append(f"fn w_{j:02d}_{k:02d}(x: u64) -> u64 {{")
                lines.extend(fn_body_steps(i, j, k, n_body_lines(k, cfg), "rust"))
                lines.append("}")
                fn_count += 1

            vis = "" if j == 0 else "pub(crate) "
            lines.append(f"{vis}fn f_{j:02d}_eval(x: u64) -> u64 {{")
            lines.append("    let mut acc: u64 = x;")
            if j == 0:
                lines.append("    acc ^= edit_kernel(x);")
            for k in range(1, K):
                lines.append(f"    acc ^= w_{j:02d}_{k:02d}(acc.wrapping_add({k}u64));")
            lines.append("    acc")
            lines.append("}")
            fn_count += 1

            if j == 0:
                lines.append("pub fn entry(x: u64) -> u64 {")
                if prev:
                    lines.append(f"    let mut acc: u64 = {prev}::entry(x);")
                    if i == mid + 1:
                        lines += [
                            "    // SIG_CALL_BEGIN",
                            f"    let sp: u64 = {prev}::sig_probe(acc);",
                            "    // SIG_CALL_END",
                        ]
                    else:
                        lines.append(f"    let sp: u64 = {prev}::sig_probe(acc);")
                    lines.append("    acc ^= sp;")
                else:
                    lines.append("    let mut acc: u64 = x;")
                lines.append("    acc ^= f_00_eval(acc);")
                for fj in range(1, F):
                    lines.append(f"    acc ^= f{fj:02d}::f_{fj:02d}_eval(acc);")
                lines.append("    acc")
                lines.append("}")
                fn_count += 1

                for m in range(T):
                    seed = i * T + m + 1
                    exp = lcg_expected(seed)
                    tn = test_name(i, m, P, "rust")
                    if m == 0:
                        lines.append(f"#[test] fn {tn}() {{ assert!(fold_sum({seed}u64) == {exp}u64 && (edit_kernel(0u64) & 1u64) == 1u64); }}")
                    else:
                        lines.append(f"#[test] fn {tn}() {{ assert_eq!(fold_sum({seed}u64), {exp}u64); }}")
                    test_count += 1
                write_text(root / pn / "src" / "lib.rs", "\n".join(lines) + "\n")
            else:
                write_text(root / pn / "src" / f"f{j:02d}.rs", "\n".join(lines) + "\n")
            pkg_files += 1

    last = pkg_name(leaf)
    write_text(
        root / "app" / "Cargo.toml",
        f'[package]\nname = "app"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n{last} = {{ path = "../{last}" }}\n',
    )
    app_src = "\n".join([
        "fn run() {",
        f"    let a: u64 = {last}::entry({INIT_SEED}u64);",
        f"    let b: u64 = {last}::sig_probe(a);",
        "    let v: u64 = a ^ b;",
        '    println!("{v}");',
        "}",
        "fn main() {",
        "    run();",
        "}",
    ]) + "\n"
    write_text(root / "app" / "src" / "main.rs", app_src)
    fn_count += 2
    return count_stats(root, ".rs", pkg_files, fn_count, test_count, P, F, K)


def gen_go(root: Path, cfg: dict) -> dict:
    P = cfg["packages"]
    F = cfg["files_per_pkg"]
    K = cfg["fns_per_file"]
    T = cfg["tests_per_pkg"]
    mid = P // 2
    leaf = P - 1
    small = cfg["small_mode"]
    mod = "example.com/compile-scale"

    write_text(root / "go.mod", f"module {mod}\n\ngo 1.24\n")

    pkg_files = 0
    fn_count = 0
    test_count = 0

    for i in range(P):
        pn = pkg_name(i)
        prev = pkg_name(i - 1) if i > 0 else None

        if small:
            lines = [f"package {pn}"]
            if prev:
                lines.append(f'import "{mod}/{prev}"')
            if i == 0:
                lines += [
                    "func lcgStep(x uint64) uint64 {",
                    "\treturn (x*1664525 + 1013904223) % 65536",
                    "}",
                    "func lcgN(seed, n uint64) uint64 {",
                    "\tv := seed % 65536",
                    "\tfor idx := uint64(0); idx < n; idx++ {",
                    "\t\tv = lcgStep(v)",
                    "\t}",
                    "\treturn v",
                    "}",
                    "func tri(n uint64) uint64 {",
                    "\treturn (n * (n + 1)) / 2",
                    "}",
                    "func mix2(a, b uint64) uint64 {",
                    "\treturn (a*31 + b*17) % 65536",
                    "}",
                    "func FoldSum(seed uint64) uint64 {",
                    "\treturn mix2(lcgN(seed, 64), tri(seed+10))",
                    "}",
                ]
                fn_count += 5
            else:
                lines += [
                    "func FoldSum(seed uint64) uint64 {",
                    f"\treturn {prev}.FoldSum(seed)",
                    "}",
                ]
                fn_count += 1
            if i == mid:
                lines.append("// EDIT_COMMENT_MARKER")
            lines += [
                "func editKernel(x uint64) uint64 {",
                f"\tsalt := uint64({BASE_BODY_SALT}) // EDIT_BODY_MARKER",
                "\treturn x*6364136223846793005 + salt",
                "}",
                "func w_00_01(x uint64) uint64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 1, 9, "go"))
            lines += [
                "}",
                "func w_00_02(x uint64) uint64 {",
            ]
            lines.extend(fn_body_steps(i, 0, 2, 9, "go"))
            lines += ["}"]
            fn_count += 3
            if i == mid:
                lines += [
                    "// SIG_DEF_BEGIN",
                    "func SigProbe(x uint64) uint64 {",
                    f"\treturn (x & {MASK30}) + {BASE_SIG_SALT}",
                    "}",
                    "// SIG_DEF_END",
                ]
            else:
                lines += [
                    "func SigProbe(x uint64) uint64 {",
                    f"\treturn (x & {MASK30}) + {BASE_SIG_SALT + i}",
                    "}",
                ]
            fn_count += 1
            lines.append("func Entry(x uint64) uint64 {")
            if prev:
                lines.append(f"\tacc := {prev}.Entry(x)")
                if i == mid + 1:
                    lines += [
                        "\t// SIG_CALL_BEGIN",
                        f"\tvar sp uint64 = {prev}.SigProbe(acc)",
                        "\t// SIG_CALL_END",
                    ]
                else:
                    lines.append(f"\tsp := {prev}.SigProbe(acc)")
                lines.append("\tmixed := w_00_02(w_00_01(acc^sp) + editKernel(acc))")
            else:
                lines.append("\tmixed := w_00_02(w_00_01(x) + editKernel(x))")
            lines.append("\treturn mixed ^ FoldSum((x&255)+1)")
            lines.append("}")
            fn_count += 1
            write_text(root / pn / "f00.go", "\n".join(lines) + "\n")
            pkg_files += 1
        else:
            for j in range(F):
                lines = [f"package {pn}"]
                if j == 0 and prev:
                    lines.append(f'import "{mod}/{prev}"')
                if j == 0 and i == mid:
                    lines.append("// EDIT_COMMENT_MARKER")
                if j == 0:
                    if i == 0:
                        lines += [
                            "func lcgStep(x uint64) uint64 { return (x*1664525 + 1013904223) % 65536 }",
                            "func lcgN(seed, n uint64) uint64 {",
                            "\tv := seed % 65536",
                            "\tfor idx := uint64(0); idx < n; idx++ { v = lcgStep(v) }",
                            "\treturn v",
                            "}",
                            "func tri(n uint64) uint64 { return (n * (n + 1)) / 2 }",
                            "func mix2(a, b uint64) uint64 { return (a*31 + b*17) % 65536 }",
                            "func FoldSum(seed uint64) uint64 { return mix2(lcgN(seed, 64), tri(seed+10)) }",
                        ]
                        fn_count += 5
                    else:
                        lines.append(f"func FoldSum(seed uint64) uint64 {{ return {prev}.FoldSum(seed) }}")
                        fn_count += 1
                    lines += [
                        "func editKernel(x uint64) uint64 {",
                        f"\tsalt := uint64({BASE_BODY_SALT}) // EDIT_BODY_MARKER",
                        "\treturn x*6364136223846793005 + salt",
                        "}",
                    ]
                    fn_count += 1
                    if i == mid:
                        lines += [
                            "// SIG_DEF_BEGIN",
                            "func SigProbe(x uint64) uint64 {",
                            f"\treturn (x & {MASK30}) + {BASE_SIG_SALT}",
                            "}",
                            "// SIG_DEF_END",
                        ]
                    else:
                        lines.append(f"func SigProbe(x uint64) uint64 {{ return (x & {MASK30}) + {BASE_SIG_SALT + i} }}")
                    fn_count += 1

                for k in range(1, K):
                    lines.append(f"func w_{j:02d}_{k:02d}(x uint64) uint64 {{")
                    lines.extend(fn_body_steps(i, j, k, n_body_lines(k, cfg), "go"))
                    lines.append("}")
                    fn_count += 1

                lines.append(f"func f_{j:02d}_eval(x uint64) uint64 {{")
                lines.append("\tacc := x")
                if j == 0:
                    lines.append("\tacc ^= editKernel(x)")
                for k in range(1, K):
                    lines.append(f"\tacc ^= w_{j:02d}_{k:02d}(acc + {k})")
                lines.append("\treturn acc")
                lines.append("}")
                fn_count += 1

                if j == 0:
                    lines.append("func Entry(x uint64) uint64 {")
                    if prev:
                        lines.append(f"\tacc := {prev}.Entry(x)")
                        if i == mid + 1:
                            lines += [
                                "\t// SIG_CALL_BEGIN",
                                f"\tvar sp uint64 = {prev}.SigProbe(acc)",
                                "\t// SIG_CALL_END",
                            ]
                        else:
                            lines.append(f"\tsp := {prev}.SigProbe(acc)")
                        lines.append("\tacc ^= sp")
                    else:
                        lines.append("\tacc := x")
                    for fj in range(F):
                        lines.append(f"\tacc ^= f_{fj:02d}_eval(acc)")
                    lines.append("\treturn acc")
                    lines.append("}")
                    fn_count += 1

                write_text(root / pn / f"f{j:02d}.go", "\n".join(lines) + "\n")
                pkg_files += 1

        tlines = [f"package {pn}", 'import "testing"']
        for m in range(T):
            seed = i * T + m + 1
            exp = lcg_expected(seed)
            tn = test_name(i, m, P, "go")
            if m == 0:
                tlines.append(f'func {tn}(t *testing.T) {{ if FoldSum({seed}) != {exp} || (editKernel(0)&1) != 1 {{ t.Fatal("bad") }} }}')
            else:
                tlines.append(f'func {tn}(t *testing.T) {{ if FoldSum({seed}) != {exp} {{ t.Fatal("bad") }} }}')
            test_count += 1
        write_text(root / pn / "f00_test.go", "\n".join(tlines) + "\n")

    last = pkg_name(leaf)
    app_src = "\n".join([
        "package main",
        f'import ("fmt"; "{mod}/{last}")',
        "func run() {",
        f"\ta := {last}.Entry({INIT_SEED})",
        f"\tb := {last}.SigProbe(a)",
        "\tv := a ^ b",
        "\tfmt.Println(v)",
        "}",
        "func main() { run() }",
    ]) + "\n"
    write_text(root / "cmd" / "app" / "main.go", app_src)
    fn_count += 2
    return count_stats(root, ".go", pkg_files, fn_count, test_count, P, F, K)


def count_stats(root: Path, ext: str, pkg_files: int, fn_count: int, test_count: int, P: int, F: int, K: int) -> dict:
    total_files = 0
    total_lines = 0
    nonblank_lines = 0
    for cur, _dirs, files in os.walk(root):
        for fn in files:
            if not fn.endswith(ext):
                continue
            if ext == ".blood" and fn in ("package.blood", "workspace.blood"):
                continue
            total_files += 1
            with open(os.path.join(cur, fn), "r", encoding="utf-8") as fh:
                for ln in fh:
                    total_lines += 1
                    if ln.strip():
                        nonblank_lines += 1
    return {
        "packages": P,
        "pkg_files": pkg_files,
        "total_source_files": total_files,
        "files_per_pkg": F,
        "fns_per_file_target": K,
        "functions": fn_count,
        "unit_tests": test_count,
        "loc": nonblank_lines,
        "total_lines": total_lines,
        "mid_pkg": pkg_name(P // 2),
        "leaf_pkg": pkg_name(P - 1),
    }


def generate_scale(scale: str, out_dir: Path, langs: list[str]) -> dict:
    cfg = SCALES[scale]
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    stats = {}
    if "blood" in langs:
        stats["blood"] = gen_blood(out_dir / "blood", cfg)
    if "rust" in langs:
        stats["rust"] = gen_rust(out_dir / "rust", cfg)
    if "go" in langs:
        stats["go"] = gen_go(out_dir / "go", cfg)
    (out_dir / "manifest.json").write_text(json.dumps({"scale": scale, "stats": stats}, indent=2) + "\n")
    return stats


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--scale", choices=list(SCALES.keys()), required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--langs", default="blood,rust,go")
    args = ap.parse_args()
    langs = [x.strip() for x in args.langs.split(",") if x.strip()]
    stats = generate_scale(args.scale, args.out, langs)
    print(json.dumps({"scale": args.scale, "stats": stats}, indent=2))


if __name__ == "__main__":
    main()