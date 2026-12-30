"""Small edits of Firn source text, as a person or a tool makes them.

Every function takes the lines of a file and a `random.Random` and returns the
new lines. An edit that finds nothing to change returns them as they are.
"""

import re

FUNCTION = re.compile(r"^fn (\w+)\(")
BODY_WORD = r"\b[a-z_]{4,}\b"


def edit_match(lines, rng, pattern, replace, only_bodies=False):
    """Changes the first hit of `pattern` in one random line."""
    hits = [i for i, line in enumerate(lines)
            if re.search(pattern, line) and (line.startswith("    ") or not only_bodies)]
    if hits:
        i = rng.choice(hits)
        lines[i] = re.sub(pattern, replace, lines[i], count=1)
    return lines


def edit_body(lines, rng, pattern, replace):
    return edit_match(lines, rng, pattern, replace, only_bodies=True)


def body_lines(lines):
    return [i for i, line in enumerate(lines) if line.startswith("    ")]


def functions(lines):
    """(first line, line behind the last, name) of the functions at the left edge."""
    found = []
    for start, line in enumerate(lines):
        head = FUNCTION.match(line)
        if not head:
            continue
        end = next((i for i in range(start, len(lines)) if lines[i].startswith("}")), None)
        if end is None and line.rstrip().endswith("}"):
            end = start
        if end is not None:
            found.append((start, end + 1, head.group(1)))
    return found


# ----------------------------------------------------------- inside of a body

def change_number(lines, rng):
    return edit_body(lines, rng, r"\b\d+\b", lambda m: str(int(m.group()) + 1))


def change_type(lines, rng):
    return edit_body(lines, rng, r"\b(u64|i64|usize|i32)\b", lambda m: "u32")


def rename_use(lines, rng):
    return edit_body(lines, rng, BODY_WORD, lambda m: m.group() + "_x")


def change_operator(lines, rng):
    other = {"+": "-", "-": "+", "*": "+", "<": "<=", ">": "==", "==": "<"}
    return edit_body(lines, rng, r"(?<= )(\+|-|\*|<|>|==)(?= )", lambda m: other[m.group()])


def change_text(lines, rng):
    return edit_body(lines, rng, r'"[^"]*"', lambda m: rng.choice(['"other"', "7", 'f"{1 + 1}"']))


def drop_line(lines, rng):
    body = body_lines(lines)
    if body:
        del lines[rng.choice(body)]
    return lines


def repeat_line(lines, rng):
    body = body_lines(lines)
    if body:
        i = rng.choice(body)
        lines.insert(i, lines[i])
    return lines


def swap_lines(lines, rng):
    pairs = [i for i in body_lines(lines) if i + 1 < len(lines) and lines[i + 1].startswith("    ")]
    if pairs:
        i = rng.choice(pairs)
        lines[i], lines[i + 1] = lines[i + 1], lines[i]
    return lines


def use_other_function(lines, rng):
    """Makes one function depend on another one of the file, or on itself."""
    known = functions(lines)
    inside = [i for start, end, _ in known for i in range(start + 1, end - 1)]
    if inside:
        i = rng.choice(inside)
        lines.insert(i, f"    let used_{i} = {rng.choice(known)[2]}")
    return lines


def drop_brace(lines, rng):
    return edit_match(lines, rng, r"[{}]", lambda m: "")


def stray_character(lines, rng):
    return edit_body(lines, rng, r"$", lambda m: rng.choice([" $", ' "', " )"]))


def add_comment(lines, rng):
    lines.insert(rng.randrange(len(lines) + 1), "// edited")
    return lines


# ------------------------------------------------------- whole declarations

def rename_declaration(lines, rng):
    return edit_match(lines, rng, r"^(\s*fn \w+)", lambda m: m.group() + "_y")


def rename_everywhere(lines, rng):
    known = [f for f in functions(lines) if f[2] != "main"]
    if known:
        name = rng.choice(known)[2]
        lines = [re.sub(rf"\b{name}\b", name + "_z", line) for line in lines]
    return lines


def drop_function(lines, rng):
    known = functions(lines)
    if known:
        start, end, _ = rng.choice(known)
        del lines[start:end]
    return lines


def repeat_function(lines, rng):
    known = functions(lines)
    if known:
        start, end, _ = rng.choice(known)
        lines += lines[start:end]
    return lines


def move_function(lines, rng):
    known = functions(lines)
    if known:
        start, end, _ = rng.choice(known)
        lines = lines[:start] + lines[end:] + lines[start:end]
    return lines


def add_function(lines, rng):
    """A new function, called from an old one."""
    known = functions(lines)
    if known:
        start = rng.choice(known)[0]
        lines.insert(start + 1, "    let added = added_helper(3)")
        lines += ["fn added_helper(x: i64) -> i64 {", "    return x + 1", "}"]
    return lines


def change_signature(lines, rng):
    return edit_match(lines, rng, r"^(\s*fn \w+(?:\[[^\]]*\])?\()", lambda m: m.group() + "extra: u64, ")


def change_return_type(lines, rng):
    return edit_match(lines, rng, r"^\s*fn .*-> (?:u64|i64|i32|usize|bool)\b",
                      lambda m: m.group().rsplit(" ", 1)[0] + " u8")


def change_generics(lines, rng):
    return edit_match(lines, rng, r"\[(?:u8|u32|u64|i32|T)\]",
                      lambda m: rng.choice(["[i64]", "[bool]", "[u16]"]))


def change_constant(lines, rng):
    return edit_match(lines, rng, r"^((?:const|static) .*?)\b\d+\b", lambda m: m.group(1) + "9")


def change_effects(lines, rng):
    """Adds, swaps or drops an effect clause: callers must be judged again."""
    clause = rng.choice([" needs nothing", " needs fs, net", " assumes clock", ""])
    return edit_match(lines, rng, r"^(fn .*?)(?: (?:needs|assumes) [a-z, ]+)? \{$",
                      lambda m: m.group(1) + clause + " {")


def drop_import(lines, rng):
    hits = [i for i, line in enumerate(lines) if line.startswith("import ")]
    if hits:
        del lines[rng.choice(hits)]
    return lines


def add_import(lines, rng):
    lines.insert(0, rng.choice(["import std.text", "import std.vec", "import std.no_such"]))
    return lines


IN_BODIES = [change_number, change_type, rename_use, change_operator, change_text, drop_line, repeat_line,
             swap_lines, use_other_function, drop_brace, stray_character, add_comment]
DECLARATIONS = [rename_declaration, rename_everywhere, drop_function, repeat_function, move_function,
                add_function, change_signature, change_return_type, change_generics, change_constant,
                change_effects,
                drop_import, add_import]
# Most edits happen inside of a function.
ALL = IN_BODIES * 2 + DECLARATIONS
