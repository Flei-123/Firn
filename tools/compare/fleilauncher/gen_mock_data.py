#!/usr/bin/env python3
import datetime as dt
import json
import sys

PROFILE_SPEC = [
    ("Survival Pro", "1.21.4", "fabric", "0.16.9", 142, 6144, 75 * 3600 + 20 * 60, 0),
    ("Vanilla Classic", "1.20.6", "vanilla", "", 0, 2048, 12 * 3600 + 5 * 60, 1),
    ("Tech Pack", "1.20.1", "forge", "47.3.0", 187, 8192, 48 * 3600 + 40 * 60, 3),
    ("Speedrun", "1.16.1", "vanilla", "", 0, 2048, 6 * 3600 + 15 * 60, 26),
    ("Cozy Farm", "1.21.1", "quilt", "0.29.1", 64, 4096, 22 * 3600 + 30 * 60, 5),
    ("Shader Test", "1.21.4", "fabric", "0.16.9", 38, 6144, 9 * 3600 + 10 * 60, 2),
    ("Skyblock", "1.19.4", "forge", "45.2.0", 96, 4096, 24 * 3600, 48),
    ("Creative Build", "1.21.1", "fabric", "0.16.9", 55, 4096, 10 * 3600, 120),
]
MOD_BASE = ["Sodium", "Lithium", "Iris", "Fabric API", "Mod Menu", "Cloth Config", "Xaero Minimap", "Jade",
            "AppleSkin", "Ferrite Core", "Indium", "EMI", "Waystones", "Farmer Delight", "Create", "Botania"]
MOD_SUFFIX = ["", " Extras", " Compat", " Lib", " Plus", " Tweaks", " Utils", " Fixes", " Add-ons", " Core"]
AUTHORS = ["jellysquid3", "CaffeineMC", "coderbot", "Fuzs", "TeamAurora", "shedaniel", "comp500", "Snownee"]
DESCRIPTIONS = ["Improves rendering performance.", "Optimizes game logic and ticking.", "Adds new blocks and items.",
                "Quality of life improvements.", "Library required by other mods.", "Adds a minimap to the HUD."]
FRIENDS = [("Anna Berger", True), ("Max Huber", True), ("Lena Gruber", False), ("Tom Fischer", False), ("Sophie Wagner", True)]
LOADERS_FOR_SEARCH = ["fabric", "forge", "quilt"]
NOW = dt.datetime(2026, 12, 3, 12, 0, 0)
TS_FORMAT = "%Y-%m-%dT%H:%M:%SZ"


def uuid_of(n):
    return "00000000-0000-3000-8000-%012d" % n


def build_profiles():
    out = []
    for i, (name, mc, loader, lv, mods, ram, played, hours_ago) in enumerate(PROFILE_SPEC):
        out.append({
            "id": "p%d" % (i + 1), "name": name, "minecraft_version": mc, "loader": loader, "loader_version": lv,
            "ram_mb": ram, "sync_url": "", "last_pack_version": "", "server_address": "", "auto_sync": False,
            "auto_join": False, "icon": "", "created_at": (NOW - dt.timedelta(days=90 - 9 * i)).strftime(TS_FORMAT),
            "last_played": (NOW - dt.timedelta(hours=hours_ago)).strftime(TS_FORMAT),
            "play_seconds": played,
        })
    return out


def build_mods(count):
    out = []
    for i in range(count):
        base = MOD_BASE[i % len(MOD_BASE)]
        suffix = MOD_SUFFIX[(i // len(MOD_BASE)) % len(MOD_SUFFIX)]
        name = base + suffix
        slug = name.lower().replace(" ", "-")
        version = "%d.%d.%d" % (1 + i % 3, i % 12, i % 5)
        out.append({
            "filename": "%s-%s.jar" % (slug, version), "name": name, "version": version,
            "authors": AUTHORS[i % len(AUTHORS)], "description": DESCRIPTIONS[i % len(DESCRIPTIONS)],
            "enabled": i % 9 != 8, "size": 120000 + (i * 7919) % 2400000, "source": "modrinth" if i % 4 else "manual",
            "mod_id": slug,
        })
    return out


def build_hits(count):
    out = []
    for i in range(count):
        name = MOD_BASE[i % len(MOD_BASE)] + MOD_SUFFIX[(i // len(MOD_BASE)) % len(MOD_SUFFIX)]
        slug = name.lower().replace(" ", "-")
        out.append({
            "project_id": "mr%05d" % i, "slug": slug, "title": name, "description": DESCRIPTIONS[i % len(DESCRIPTIONS)],
            "author": AUTHORS[i % len(AUTHORS)], "downloads": 9000000 - i * 173000, "follows": 40000 - i * 700,
            "categories": [LOADERS_FOR_SEARCH[i % 3], "optimization" if i % 2 else "utility"],
            "versions": ["1.21.4", "1.21.1", "1.20.6"], "project_type": "mod",
        })
    return out


def build_social():
    users = [{"uuid": uuid_of(100 + i), "name": n, "avatar": "", "kind": "online", "online": o} for i, (n, o) in enumerate(FRIENDS)]
    incoming = [{"uuid": uuid_of(200), "name": "Felix Mayer", "avatar": "", "kind": "online", "online": False}]
    outgoing = [{"uuid": uuid_of(201), "name": "Clara Stein", "avatar": "", "kind": "online", "online": False}]
    convs, messages = [], []
    texts = ["Up for Minecraft tonight?", "Always, 8 pm?", "I'll bring the server up", "Nice :D", "Did you get the file?",
             "Yes, everything arrived", "Great, let's continue", "See you later"]
    for c in range(3):
        mid = 0
        for j, text in enumerate(texts):
            mid = c * 100 + j + 1
            messages.append({"id": mid, "conv_id": c + 1, "sender_uuid": users[c]["uuid"] if j % 2 == 0 else uuid_of(1),
                             "sender_name": users[c]["name"] if j % 2 == 0 else "Justin", "body": text,
                             "created_at": "2026-12-03T1%d:%02d:00Z" % (j // 6, 10 * (j % 6)), "mine": j % 2 == 1})
        convs.append({"id": c + 1, "type": "dm", "title": users[c]["name"], "last_id": mid, "last_read_id": mid if c else mid - 2,
                      "other": users[c]})
    return {"friends": users, "incoming": incoming, "outgoing": outgoing, "blocked": [], "conversations": convs, "messages": messages}


def build_data():
    profiles = build_profiles()
    return {
        "config": {"ram_mb": 4096, "java_path": "", "jvm_args": "-XX:+UseG1GC", "accent": "#1bd96a",
                   "close_on_launch": False, "curseforge_api_key": "", "locale": "en", "bg_theme": "website",
                   "discord_rpc": False, "discord_app_id": "", "discord_show_ip": False, "engine_path": "",
                   "engine_width": 1280, "engine_height": 720, "engine_fullscreen": False, "engine_view": 8,
                   "engine_sounds": "", "singleplayer_eula_accepted": True},
        "accounts": [{"uuid": uuid_of(1), "name": "Justin", "xuid": "2535400000000001", "kind": "online"}],
        "profiles": profiles,
        "mods": {p["id"]: build_mods(spec[4]) for p, spec in zip(profiles, PROFILE_SPEC)},
        "search_hits": build_hits(40),
        "mc_versions": [{"id": v, "type": "release"} for v in
                        ["1.21.4", "1.21.3", "1.21.1", "1.21", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.18.2", "1.16.5", "1.16.1", "1.12.2", "1.8.9"]],
        "fabric_loaders": ["0.16.9", "0.16.8", "0.16.5", "0.15.11"],
        "social": build_social(),
    }


if __name__ == "__main__":
    with open(sys.argv[1], "w", encoding="utf-8") as f:
        json.dump(build_data(), f, indent=1, ensure_ascii=False)
        f.write("\n")
