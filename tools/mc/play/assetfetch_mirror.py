"""Builds a miniature Mojang mirror in argv[1], served at argv[2]: one fake client jar, a server jar (argv[3], else fake),
two kept sounds, the two font files, one music track."""
import hashlib
import json
import pathlib
import sys

out = pathlib.Path(sys.argv[1])
base = sys.argv[2]


def put(rel, data):
    path = out / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return hashlib.sha1(data).hexdigest()


def entry(rel, data):
    return {"url": f"{base}/{rel}", "sha1": put(rel, data), "size": len(data)}


objects = {}
for name in ["minecraft/sounds.json", "minecraft/sounds/dig/stone1.ogg", "minecraft/font/include/unifont.json", "minecraft/font/unifont.zip", "minecraft/sounds/music/menu1.ogg"]:
    data = ("content of " + name).encode()
    digest = hashlib.sha1(data).hexdigest()
    put(f"objects/{digest[:2]}/{digest}", data)
    objects[name] = {"hash": digest, "size": len(data)}

index = entry("5.json", json.dumps({"objects": objects}).encode())
index["id"] = "5"
server = pathlib.Path(sys.argv[3]).read_bytes() if len(sys.argv) > 3 else b"not a real server" * 5000
version = {"assetIndex": index, "downloads": {"client": entry("client.jar", b"not a real jar" * 5000),
                                             "server": entry("server.jar", server)}}
info = entry("1.20.1.json", json.dumps(version).encode())
info["id"] = "1.20.1"
put("manifest.json", json.dumps({"versions": [info]}).encode())
