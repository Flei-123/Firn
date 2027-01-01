#!/usr/bin/env bash
# tools/mc/play/sound_assets.sh DEST EVENT... -- the vanilla sound files of some events, for gates that play long sounds.
# Fetched from Mojang like the launcher does, kept in DEST outside the repository and only when missing.
# DEST becomes an asset root (indexes/ + objects/) for MC_VANILLA_ASSETS.
set -euo pipefail
dest=$1; shift
source_root=${MC_SOUND_INDEX_SOURCE:-/root/.w5/menu-assets}
index=${MC_VANILLA_INDEX:-5}
mkdir -p "$dest/indexes" "$dest/objects"
[ -f "$dest/indexes/$index.json" ] || cp "$source_root/indexes/$index.json" "$dest/indexes/"
python3 -I - "$dest" "$index" "$@" <<'PY'
import hashlib, json, os, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor

dest, index, events = sys.argv[1], sys.argv[2], sys.argv[3:]
objects = json.load(open(os.path.join(dest, "indexes", index + ".json")))["objects"]


def fetch(key):
    digest = objects[key]["hash"]
    path = os.path.join(dest, "objects", digest[:2], digest)
    if not os.path.exists(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with urllib.request.urlopen(f"https://resources.download.minecraft.net/{digest[:2]}/{digest}", timeout=60) as answer:
            body = answer.read()
        if hashlib.sha1(body).hexdigest() != digest:
            raise SystemExit(f"bad download of {key}")
        with open(path + ".part", "wb") as out:
            out.write(body)
        os.replace(path + ".part", path)
    return path


catalog = json.load(open(fetch("minecraft/sounds.json")))


def files(event):
    found = set()
    for entry in catalog[event]["sounds"]:
        name = entry if isinstance(entry, str) else entry["name"]
        name = name.removeprefix("minecraft:")
        if isinstance(entry, dict) and entry.get("type") == "event":
            found |= files(name)
        else:
            found.add(name)
    return found


wanted = sorted(set().union(*(files(event) for event in events)))
with ThreadPoolExecutor(8) as pool:
    list(pool.map(fetch, (f"minecraft/sounds/{name}.ogg" for name in wanted)))
print(f"sound assets: {len(wanted)} files")
PY
