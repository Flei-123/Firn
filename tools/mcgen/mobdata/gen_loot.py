#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""gen_loot.py -- entity loot tables of the server jar -> pool and drop records for gen_mobdata.py.

  P <flags> <chance> <chance_per_looting>      a pool; one of its drops is picked with that chance
  D <item> <min> <max> <more_per_looting> <cooked item or ->
"""
import json
import os

FLAG_PLAYER_KILL = 1
UNIT = 10000


def plain(name):
    return name.split(":", 1)[-1]


def pool_record(pool):
    flags, chance, per_looting = 0, 1.0, 0.0
    for cond in pool.get("conditions", []):
        kind = plain(cond["condition"])
        if kind == "killed_by_player":
            flags |= FLAG_PLAYER_KILL
        elif kind == "random_chance_with_looting":
            chance, per_looting = cond["chance"], cond["looting_multiplier"]
        else:
            # Conditions on the victim or killer (size, type) belong to the species.
            return None
    return "P %d %d %d" % (flags, round(chance * UNIT), round(per_looting * UNIT))


def bounds(value):
    if isinstance(value, dict):
        return round(value.get("min", 0)), round(value.get("max", 0))
    return round(value), round(value)


def drop_record(entry):
    if plain(entry["type"]) != "item":
        return None
    low, high, looting, cooked = 1, 1, 0, "-"
    for fn in entry.get("functions", []):
        kind = plain(fn["function"])
        if kind == "set_count":
            low, high = bounds(fn["count"])
        elif kind == "looting_enchant":
            looting = bounds(fn["count"])[1]
        elif kind == "furnace_smelt":
            cooked = "cooked"
    item = plain(entry["name"])
    if cooked != "-":
        cooked = SMELTED.get(item, "-")
    return "D %s %d %d %d %s" % (item, low, high, looting, cooked)


SMELTED = {"beef": "cooked_beef", "porkchop": "cooked_porkchop", "mutton": "cooked_mutton", "chicken": "cooked_chicken",
           "rabbit": "cooked_rabbit", "cod": "cooked_cod", "salmon": "cooked_salmon", "potato": "baked_potato"}


def loot_records(tables_dir, entity):
    path = os.path.join(tables_dir, entity + ".json")
    if not os.path.exists(path):
        return []
    out = []
    with open(path) as fh:
        table = json.load(fh)
    for pool in table.get("pools", []):
        head = pool_record(pool)
        drops = [d for d in (drop_record(e) for e in pool.get("entries", [])) if d]
        if head and drops:
            out.append(head)
            out.extend(drops)
    return out
