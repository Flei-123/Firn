"""Wraps one single-line statement in `unsafe { }` without moving any other line."""
import re

# A longer run of marked statements reads worse than one block around the body.
MAX_NARROW_LINES = 3

# Declarations must stay visible after the line, so they cannot enter a block.
NOT_WRAPPABLE = re.compile(r"(let|var|const|static|defer|unsafe|else|match|case|fn|export)\b|[})\]]")
ENDS_OPEN = ("+", "-", "*", "/", "%", "&", "|", "^", "=", "<", ">", ",", "(", "[", "{", ".")
# Operators that make a line continue the previous one (SPEC: newline rules).
STARTS_CONTINUATION = re.compile(r"([+\-/%&|^.]|==|!=|<|>|as\b|else\b|catch\b|\?\?)")
QUOTED = re.compile(r"\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'")


def blank_literals(line):
    """Same length, but no literal can be mistaken for code."""
    return QUOTED.sub(lambda m: "_" * len(m.group(0)), line)


def split_comment(line):
    """Returns (code, comment) with string and char literals left in the code."""
    blank = blank_literals(line)
    cut = blank.find("//")
    if cut < 0:
        return line, ""
    return line[:cut], line[cut:]


def skeleton(line):
    return QUOTED.sub("_", split_comment(line)[0]).strip()


def is_balanced(code):
    depth = 0
    for ch in code:
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
            if depth < 0:
                return False
    return depth == 0


def neighbour(lines, idx, step):
    i = idx + step
    while 0 <= i < len(lines):
        code = skeleton(lines[i])
        if code:
            return code
        i += step
    return ""


def is_simple_statement(lines, idx):
    code = skeleton(lines[idx])
    if not code or NOT_WRAPPABLE.match(code) or "=>" in code:
        return False
    if not is_balanced(code) or code.endswith(ENDS_OPEN):
        return False
    before = neighbour(lines, idx, -1)
    if before.endswith(ENDS_OPEN) and not before.endswith("{"):
        return False
    return STARTS_CONTINUATION.match(neighbour(lines, idx, 1)) is None


def can_narrow(lines, site_lines):
    return len(site_lines) <= MAX_NARROW_LINES and all(is_simple_statement(lines, n - 1) for n in site_lines)


def wrap_statement(lines, idx):
    code, comment = split_comment(lines[idx])
    indent = code[: len(code) - len(code.lstrip())]
    wrapped = "%sunsafe { %s }" % (indent, code.strip())
    lines[idx] = wrapped + (" " + comment if comment else "")
    return True
