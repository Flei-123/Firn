#!/usr/bin/env python3
import json
import os
import re
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "ui-compare"))
import loc

IMPORT = re.compile(r"^\s*import\s+([\w.@]+)", re.M)


def lines_of(paths):
    total = files = 0
    for path in paths:
        total += loc.count_file(path)
        files += 1
    return files, total


def walk(root, exts, skip=()):
    out = []
    for base, dirs, names in os.walk(root):
        dirs[:] = [d for d in dirs if d not in loc.SKIP_DIRS and d not in skip]
        out += [os.path.join(base, n) for n in names if os.path.splitext(n)[1] in exts]
    return out


def fui_closure(entry_dir, lib_dir):
    seen, todo = set(), []
    for path in walk(entry_dir, {".fi"}):
        todo.append(path)
    local = {os.path.splitext(os.path.basename(p))[0] for p in todo}
    while todo:
        text = open(todo.pop(), encoding="utf-8").read()
        for mod in IMPORT.findall(text):
            if mod in local:
                continue
            path = os.path.join(lib_dir, *mod.split(".")) + ".fi"
            if path not in seen and os.path.exists(path):
                seen.add(path)
                todo.append(path)
    return sorted(seen)


def main():
    firn, mock_root, orig_root, out = sys.argv[1:5]
    ext = {".svelte", ".ts", ".css", ".html"}
    orig = [p for p in walk(os.path.join(orig_root, "src"), ext)] + [os.path.join(orig_root, "index.html")]
    mock = walk(os.path.join(mock_root, "src", "mock"), ext) + [os.path.join(mock_root, "vite.config.ts")]
    rust = [os.path.join(mock_root, "src-tauri", "src", "main.rs"), os.path.join(mock_root, "src-tauri", "build.rs")]
    app = walk(os.path.join(firn, "examples", "fleilauncher_ui", "src"), {".fi"})
    libnew = [os.path.join(firn, "lib", "fui", "kitpill.fi")]
    closure = fui_closure(os.path.join(firn, "examples", "fleilauncher_ui", "src"), os.path.join(firn, "lib"))
    lock = json.load(open(os.path.join(mock_root, "package-lock.json")))
    result = {
        "tauri_original_ui": lines_of(orig),
        "tauri_mock_layer": lines_of(mock),
        "tauri_rust": lines_of(rust),
        "firn_app": lines_of(app),
        "firn_new_lib": lines_of(libnew),
        "firn_lib_closure": lines_of(closure),
        "npm_packages": len(lock["packages"]) - 1,
        "mock_data_bytes": os.path.getsize(os.path.join(mock_root, "src", "mock", "data", "launcher.json")),
    }
    json.dump(result, open(out, "w"), indent=1)
    print(json.dumps(result))


main()
