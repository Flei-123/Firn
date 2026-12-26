"""Finds the message literals firnc0 hands to its diagnostic emitters.

A heuristic over the Rust source: it sees literals, format! templates and
local variables bound to them.  Messages built elsewhere are covered by the
negative-test run of check.py.
"""
import pathlib
import re

EMITTERS = re.compile(
    r"\.(?:error|error_note|error_help|error_maybe_help|error_note_help|error_here|err|report)\s*\("
)
# Emitters that take no span: the message is the first argument.
MESSAGE_FIRST = {"error_here"}
STRING = re.compile(r'"((?:\\.|[^"\\])*)"', re.S)
PLACEHOLDER = re.compile(r"(?<!\{)\{[^{}]*\}(?!\})")


def strip_comments(src):
    """Blanks `//` comments but keeps string contents."""
    out, i, in_str = [], 0, False
    while i < len(src):
        c = src[i]
        if in_str:
            if c == "\\":
                out.append(src[i : i + 2])
                i += 2
                continue
            in_str = c != '"'
        elif c == '"' and src[i - 1 : i + 2] != "'\"'":
            in_str = True
        elif src.startswith("//", i):
            end = src.find("\n", i)
            i = len(src) if end < 0 else end
            continue
        out.append(c)
        i += 1
    return "".join(out)


def split_args(src, start):
    """Splits the call that opens at `start - 1` into its top-level arguments."""
    depth, args, last, i = 0, [], start, start
    while i < len(src):
        c = src[i]
        if c == '"':
            m = STRING.match(src, i)
            if m:
                i = m.end()
                continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                args.append(src[last:i])
                return args
            depth -= 1
        elif c == "," and depth == 0:
            args.append(src[last:i])
            last = i + 1
        i += 1
    return args


def unescape(literal):
    literal = re.sub(r"\\\n\s*", "", literal)
    return literal.replace('\\"', '"').replace("\\'", "'").replace("\\\\", "\\")


def pattern_of(literal):
    """A Rust format template as a registry pattern."""
    text = PLACEHOLDER.sub("{}", unescape(literal))
    text = text.replace("{{", "{").replace("}}", "}")
    return text.split("\\n")[0]


def binding_of(src, name, before):
    """The expression of the closest `let name = ..;` above `before`."""
    found = None
    for m in re.finditer(r"\blet\s+(?:mut\s+)?\(?\s*%s\b[^=;]*=" % re.escape(name), src[:before]):
        found = m
    if not found or before - found.start() > 4000:
        return ""
    end = split_statement(src, found.end())
    return src[found.end() : end]


def split_statement(src, i):
    depth = 0
    while i < len(src):
        m = STRING.match(src, i)
        if m:
            i = m.end()
            continue
        if src[i] in "([{":
            depth += 1
        elif src[i] in ")]}":
            depth -= 1
        elif src[i] == ";" and depth == 0:
            break
        i += 1
    return i


def is_message(text):
    words = text.replace("{}", " ").split()
    return len(words) >= 3


def literals_of(src, expr, at):
    found = [m.group(1) for m in STRING.finditer(expr)]
    if not found:
        name = expr.strip().lstrip("&").split(".")[0]
        if re.fullmatch(r"[a-z_][a-z0-9_]*", name):
            found = [m.group(1) for m in STRING.finditer(binding_of(src, name, at))]
    return found


def messages_of(path):
    src = strip_comments(path.read_text())
    src = src.split("#[cfg(test)]\nmod ")[0]
    for m in EMITTERS.finditer(src):
        name = m.group(0)[1:].rstrip("( \n")
        args = split_args(src, m.end())
        index = 0 if name in MESSAGE_FIRST else 1
        if len(args) <= index:
            continue
        for literal in literals_of(src, args[index], m.start()):
            text = pattern_of(literal)
            if is_message(text):
                line = src.count("\n", 0, m.start()) + 1
                yield text, "%s:%d" % (path, line)


def all_messages(root):
    for path in sorted(pathlib.Path(root, "compiler/src").rglob("*.rs")):
        yield from messages_of(path)
