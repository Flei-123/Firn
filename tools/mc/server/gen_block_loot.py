#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Writes lib/mc/vNNN/mc_loot_vNNN.fi from the block loot tables in the data directory of a vanilla server jar.

Usage: gen_block_loot.py <extracted jar root> <version name> <protocol> <out.fi>
Handles the 1.20.1 layout (loot_tables, conditions, functions) and the 26.x one (loot_table, condition, modifier, predicate files).
The output is one line per pool (`P`) and per candidate item (`I`); lib/mc/server/loot/README.md lists the tokens.
"""
import json
import pathlib
import sys

IGNORED_FUNCTIONS = {"explosion_decay", "copy_name", "copy_nbt", "copy_components", "copy_state", "set_contents"}
# Conditions that always hold for a block a player or the world breaks (explosions are not modelled).
ALWAYS_TRUE = {"survives_explosion", "location_check"}


def short(name):
    return name.removeprefix("minecraft:")


def as_list(value):
    if value is None:
        return []
    return value if isinstance(value, list) else [value]


def number(value):
    return format(value, "g")


class Data:
    def __init__(self, root):
        self.root = pathlib.Path(root) / "data" / "minecraft"
        self.tables = self.first("loot_tables", "loot_table") / "blocks"
        self.tags = self.first("tags/items", "tags/item")

    def first(self, *names):
        return next(self.root / n for n in names if (self.root / n).is_dir())

    def resolve(self, condition):
        if isinstance(condition, str):
            return json.loads((self.root / "predicate" / (short(condition) + ".json")).read_text())
        return condition

    def items(self, ref):
        if not ref.startswith("#"):
            return [short(ref)]
        values = json.loads((self.tags / (short(ref[1:]) + ".json")).read_text())["values"]
        return [item for value in values for item in self.items(value)]


def kind_of(node):
    return short(node.get("type") or node.get("condition") or node.get("function"))


def conditions_of(data, node):
    found = as_list(node.get("conditions")) + as_list(node.get("condition") if not is_type_field(node) else None)
    flat = []
    for c in map(data.resolve, found):
        flat.extend(flatten_all_of(data, c))
    return flat


def is_type_field(node):
    """In 1.20.1 a condition names its own type in `condition`; in 26.x that key holds a nested condition."""
    value = node.get("condition")
    return "type" not in node and isinstance(value, str) and "/" not in value


def flatten_all_of(data, c):
    if kind_of(c) != "all_of":
        return [c]
    return [x for term in c["terms"] for x in flatten_all_of(data, data.resolve(term))]


def tool_atom(data, predicate):
    enchantments = predicate.get("enchantments") or predicate.get("predicates", {}).get("minecraft:enchantments")
    if enchantments:
        names = [short(e.get("enchantment") or e.get("enchantments")) for e in enchantments]
        assert names == ["silk_touch"], predicate
        return "silk"
    refs = as_list(predicate.get("items")) or ["#" + predicate["tag"]]
    return "tool=" + ",".join(item for ref in refs for item in data.items(ref))


def state_atoms(c):
    state = c.get("properties") or c.get("state") or {}
    assert all(isinstance(v, str) for v in state.values()), c
    return [f"{name}:{value}" for name, value in sorted(state.items())]


def atom(data, c):
    kind = kind_of(c)
    if kind == "match_tool":
        return tool_atom(data, c["predicate"])
    if kind in ("block_state_property", "match_block"):
        atoms = state_atoms(c)
        assert len(atoms) == 1, c
        return atoms[0]
    if kind == "random_chance":
        return "chance:" + number(c["chance"])
    if kind == "table_bonus":
        assert short(c["enchantment"]) == "fortune", c
        return "fortune:" + ",".join(map(number, c["chances"]))
    raise ValueError(f"unknown condition {c}")


def token(data, c):
    """One condition as `?[!]atom[|atom]`, None when it always holds."""
    kind = kind_of(c)
    if kind == "entity_properties":
        # "this" is whoever broke the block: there is none when the world breaks it.
        return "?entity" if c.get("entity") == "this" else None
    if kind in ALWAYS_TRUE:
        return None
    if kind == "inverted":
        return "?!" + token(data, data.resolve(c["term"]))[1:]
    if kind == "any_of":
        return "?" + "|".join(atom(data, data.resolve(term)) for term in c["terms"])
    return "?" + atom(data, c)


def tokens(data, node):
    return [t for t in (token(data, c) for c in conditions_of(data, node)) if t]


def count_text(count):
    if not isinstance(count, dict):
        return number(count)
    if kind_of(count) == "binomial":
        return f"b{number(count['n'])},{number(count['p'])}"
    assert kind_of(count) == "uniform", count
    return f"u{number(count['min'])},{number(count['max'])}"


def bonus_text(f):
    formula = short(f["formula"])
    assert short(f["enchantment"]) == "fortune", f
    if formula == "ore_drops":
        return "ore"
    if formula == "uniform_bonus_count":
        return f"uniform:{number(f['parameters']['bonusMultiplier'])}"
    assert formula == "binomial_with_bonus_count", f
    return f"binom:{number(f['parameters']['extra'])},{number(f['parameters']['probability'])}"


def function_token(data, f):
    kind = kind_of(f) if "function" not in f else short(f["function"])
    if kind in IGNORED_FUNCTIONS:
        return None
    if kind == "set_count":
        body = ("add:" if f.get("add") else "count:") + count_text(f["count"])
    elif kind == "apply_bonus":
        body = bonus_text(f)
    elif kind == "limit_count":
        body = f"limit:{number(f['limit'].get('min', -1))},{number(f['limit'].get('max', -1))}"
    else:
        raise ValueError(f"unknown function {f}")
    guards = [t[1:] for t in tokens(data, f)]
    return "=" + body + ("@" + "&".join(guards) if guards else "")


def functions_of(data, node):
    found = as_list(node.get("functions")) + as_list(node.get("modifier"))
    return [t for t in (function_token(data, f) for f in found) if t]


def candidates(data, entry, inherited, pool_functions):
    """One line per item of nested `alternatives`, in the order vanilla tries them; `pool_functions` run after the entry's own."""
    guards = inherited + tokens(data, entry)
    kind = short(entry["type"])
    if kind == "alternatives":
        return [c for child in entry["children"] for c in candidates(data, child, guards, pool_functions)]
    if kind == "dynamic":
        return []
    assert kind == "item", entry
    return [" ".join(["I", short(entry["name"])] + guards + functions_of(data, entry) + pool_functions)]


def table_lines(data, name, table):
    assert not functions_of(data, table), name
    lines = [f"B {name}"]
    for pool in table.get("pools", []):
        assert pool["rolls"] == 1 and len(pool["entries"]) == 1, name
        lines.append(" ".join(["P"] + tokens(data, pool)))
        lines.extend(candidates(data, pool["entries"][0], [], functions_of(data, pool)))
    return lines


def render(version, protocol, count, text):
    escaped = text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")
    path = f"lib/mc/v{protocol}/mc_loot_v{protocol}.fi"
    return f"""// SPDX-License-Identifier: MPL-2.0
// GENERATED by tools/mc/server/gen_block_loot.py - do not edit
//
// {path} -- block loot tables of Minecraft Java {version} (protocol {protocol}): {count} blocks.
// The reader is lib/mc/server/loot/.

export {{ loot_text }}

const LOOT_TEXT: str = "{escaped}"

fn loot_text() -> str {{ return LOOT_TEXT }}
"""


def main():
    root, version, protocol, out = sys.argv[1:]
    data = Data(root)
    lines = []
    files = sorted(data.tables.glob("*.json"))
    for path in files:
        lines.extend(table_lines(data, path.stem, json.loads(path.read_text())))
    pathlib.Path(out).write_text(render(version, protocol, len(files), "\n".join(lines) + "\n"))
    print(f"{out}: {len(files)} tables, {len(lines)} lines")


if __name__ == "__main__":
    main()
