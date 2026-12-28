#!/usr/bin/env python3
"""Every field of a struct a node is painted from must reach the paint key (lib/fui/scene).

scene_hash.fi hashes byte spans between two fields, so that padding stays out. A field declared behind the last field of a
span is silently left out: the node looks unchanged and its old picture stays on the window. This gate compares the spans
with the struct declarations; `--selftest` proves that it notices such a field.

    python3 -I tools/fui/check_paint_hash.py [--selftest]
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
HASH = "lib/fui/scene/scene_hash.fi"
KEYS = "lib/fui/scene/scene_paintkey.fi"
DECLARED_IN = {
    "Style": "lib/fui/style.fi", "Override": "lib/fui/style.fi", "StyleSet": "lib/fui/style.fi",
    "Decl": "lib/fui/sheet.fi", "Layout": "lib/fui/boxlayout.fi", "Widget": "lib/fui/widget.fi",
    "Theme": "lib/fui/theme.fi", "Colors": "lib/fui/theme.fi", "Shape": "lib/fui/theme.fi",
    "Node": "lib/fui/scene/scene_model.fi",
}
# function -> the structs its spans run over
SPANS = {
    (HASH, "mix_style"): ["Style"],
    (HASH, "mix_decl"): ["Decl", "Layout"],
    (HASH, "mix_widget"): ["Widget", "Override"],
    (KEYS, "look_key"): ["Colors", "Shape"],
    (KEYS, "radii_key"): ["Shape"],
}
# Fields that reach the key another way, each with the text that proves it.
ELSEWHERE = {
    "Style": {"radius": (KEYS, "render.radius_of(")},
    "Widget": {"styleset": (HASH, "mix_style(v, widget.w_style(e))"), "t_p": (HASH, "(*e).t_p as u64 + (*e).t_n")},
    "Decl": {"s": (HASH, "mix_style(h, sheet.decl_style(d))"), "l": (HASH, "(&(*d).l) as u64")},
}
# Node fields that only steer layout or bookkeeping: their effect arrives in the box, style or widget that is hashed.
NODE_NOT_PAINTED = {
    "id", "ident", "cls", "ncls", "last", "nkids", "fb", "grid", "cell", "grow", "shrink", "basis", "min_main", "max_main",
    "align_self", "fix_w", "fix_h", "pw", "ph", "mw", "mh", "scroll_fit", "wrap", "avail", "avail_for", "lines", "res_p",
    "res_n", "bxf", "strict", "fill", "mg_l", "mg_t", "mg_r", "mg_b", "mn_w", "mx_w", "mx_wp", "mn_h", "mx_h", "asp_w",
    "asp_h", "nat_w", "nat_h", "minc", "sheet_l", "code_l",
    # a custom painter and its data: a node with one (has_dr) is painted again every time
    "dr", "du",
}
# Widget fields that are never drawn: `id` only routes events, and a rebuilt page numbers its nodes afresh
WIDGET_NOT_PAINTED = {"id"}
SIZES = {"bool": 1, "u8": 1, "i8": 1, "u16": 2, "i16": 2, "u32": 4, "i32": 4, "u64": 8, "i64": 8, "usize": 8, "f64": 8}


def strip_comments(text):
    return re.sub(r"//[^\n]*", "", text)


def block(text, header):
    """The braces that follow the first match of `header`."""
    match = re.search(header, text)
    if not match:
        raise SystemExit(f"check_paint_hash: {header!r} not found")
    start = text.index("{", match.end() - 1)
    depth = 0
    for at in range(start, len(text)):
        depth += {"{": 1, "}": -1}.get(text[at], 0)
        if depth == 0:
            return text[start + 1:at]
    raise SystemExit(f"check_paint_hash: {header!r} is not closed")


def fields(sources, struct):
    body = block(sources[DECLARED_IN[struct]], rf"\bstruct {struct}\b\s*\{{")
    return re.findall(r"(\w+)\s*:\s*(\[[^\]]*\]|[\w.*()]+)", body)


def size_of(kind):
    array = re.fullmatch(r"\[(\w+);\s*(\d+)\]", kind)
    if array:
        return SIZES[array.group(1)] * int(array.group(2))
    return SIZES.get(kind)


def call_args(text, name):
    """The argument lists of every call of `name` in `text`."""
    for match in re.finditer(rf"\b{name}\(", text):
        depth, args, last = 1, [], match.end()
        for at in range(match.end(), len(text)):
            depth += {"(": 1, ")": -1}.get(text[at], 0)
            if depth == 0 or (depth == 1 and text[at] == ","):
                args.append(text[last:at].strip())
                last = at + 1
            if depth == 0:
                yield args
                break


def bound(arg):
    """(field or None, bytes added). None = an end that is not the address of a field."""
    added = re.search(r"as u64\s*\+\s*(\d+)$", arg)
    field = re.search(r"\.(\w+)(?:\[0\])?\)\s*as u64", arg) if "&" in arg else None
    return (field.group(1) if field else None), int(added.group(1)) if added else 0


def covered_by(args, structs, declared, problems):
    """The (struct, field) pairs one mix_span call hashes."""
    (first, _), (last, added) = bound(args[1]), bound(args[2])
    if last is None and args[2] == "set as u64":
        last = "styleset"  # `set` is the address of the widget's style set
    if first is None and "&" in args[1] or last is None:
        return []  # a span over data (text bytes, pixels), not over fields
    owners = [s for s in structs if last in dict(declared[s])]
    if not owners:
        return []  # ends behind a struct that is not tracked (Theme.scale closes the Shape span)
    struct = owners[0]
    names = [name for name, _ in declared[struct]]
    low = names.index(first) if first in names else 0
    high = names.index(last)
    if added:
        if added != size_of(declared[struct][high][1]):
            problems.append(f"{struct}.{last}: the span adds {added} bytes, the field is {declared[struct][high][1]}")
        high += 1
    return [(struct, name) for name in names[low:high]]


def find_problems(sources):
    problems = []
    declared = {struct: fields(sources, struct) for struct in DECLARED_IN}
    covered = set()
    for (path, function), structs in SPANS.items():
        body = block(sources[path], rf"\bfn {function}\b[^{{]*\{{")
        for args in call_args(body, "mix_span"):
            covered.update(covered_by(args, structs, declared, problems))
    # the Shape span of look_key ends at the Theme field behind the shape: everything from border_w on
    look = block(sources[KEYS], r"\bfn look_key\b[^{]*\{")
    if re.search(r"\(&\(\*m\)\.fo\.border_w\) as u64, \(&\(\*m\)\.scale\) as u64", look):
        names = [name for name, _ in declared["Shape"]]
        covered.update(("Shape", name) for name in names[names.index("border_w"):])
    for struct in ("Style", "Override", "Decl", "Layout", "Widget", "Colors", "Shape"):
        for name, _ in declared[struct]:
            if struct == "Widget" and name in WIDGET_NOT_PAINTED:
                continue
            other = ELSEWHERE.get(struct, {}).get(name)
            if other and other[1] in sources[other[0]]:
                continue
            if (struct, name) not in covered:
                problems.append(f"{struct}.{name} is not part of the paint key ({HASH})")
    problems += unread(sources, declared, "Theme", r"\(\*m\)\.", set())
    problems += unread(sources, declared, "Node", r"\(\*nd\)\.", NODE_NOT_PAINTED)
    states = re.search(r"const STYLE_STATES: u32 = (\d+)", sources[HASH])
    if dict(declared["StyleSet"]) != {"s": "Style", "u": f"[Override; {states.group(1)}]"}:
        problems.append("StyleSet changed: mix_widget hashes its base style and STYLE_STATES overrides only")
    return problems


def unread(sources, declared, struct, prefix, skipped):
    return [f"{struct}.{name} is never read by {KEYS}" for name, _ in declared[struct]
            if name not in skipped and not re.search(prefix + name + r"\b", sources[KEYS])]


def load():
    paths = {HASH, KEYS, *DECLARED_IN.values()}
    return {path: strip_comments((ROOT / path).read_text()) for path in paths}


def selftest(sources):
    """A field added at the end of each struct has to be reported."""
    missed = []
    for struct, path in DECLARED_IN.items():
        # Shape is hashed from its first field to the Theme field behind it, a new field cannot fall out
        if struct in ("StyleSet", "Shape"):
            continue
        changed = dict(sources)
        body = block(sources[path], rf"\bstruct {struct}\b\s*\{{")
        changed[path] = sources[path].replace(body, body.rstrip().rstrip(",") + ",\n    probe_field: u32,\n", 1)
        if not any(f"{struct}.probe_field" in line for line in find_problems(changed)):
            missed.append(struct)
    return missed


def main():
    sources = load()
    problems = find_problems(sources)
    if "--selftest" in sys.argv[1:]:
        problems += [f"self test: a new field of {struct} goes unnoticed" for struct in selftest(sources)]
    for line in problems:
        print(f"  {line}")
    print("paint key gate: " + ("FAILED" if problems else "PASS"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
