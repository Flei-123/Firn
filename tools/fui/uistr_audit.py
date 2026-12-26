#!/usr/bin/env python3
"""Gate of the toolkit's text catalogue (lib/fui/uistr.fi): exit 1 on any finding.

  1. every table line is "key = value", no key twice; German and Arabic hold the same keys;
  2. every `uistr.t("key", ...)` in lib/fui has all three languages (English is the literal of the
     call, or lib/fui/locale/ui.en.opmsg) and one English text per key;
  3. no table key is dead;
  4. no text that a user may see or hear is written past the catalogue: every literal in lib/fui that
     looks like text, or is handed straight to a call that shows or speaks it, must go through
     uistr.t or stand in tools/fui/uistr_allow.txt (protocols, file formats, developer messages).
     A literal made only of class names of a stylesheet (*.fss) in the same folder is not text.
     The allow list is exact: a new literal fails, and so does an entry that no longer matches.

Run from the repo root: python3 tools/fui/uistr_audit.py [--selftest]
"""
import collections
import functools
import glob
import os
import re
import sys

ALLOW = "tools/fui/uistr_allow.txt"
LANGS = ("en", "de", "ar")
# generated or pure input-method data, no sentences of the toolkit
DATA_FILES = ("lib/fui/lucide.fi", "lib/fui/pinyin.fi", "lib/fui/pywords.fi", "lib/fui/ime.fi")

LITERAL = re.compile(r'"((?:[^"\\\n]|\\.)*)"')
CALL = re.compile(r'uistr\.t\("([^"]+)",\s*(?:key|"((?:[^"\\\n]|\\.)*)")\)')
# calls whose text argument reaches the screen or the screen reader
SINK = re.compile(r'\b(arena_add|w8_str|w12_put|desc_str|tdesc_str|draw_label|label_in|kax_button|'
                  r'sheet_item|a11y_set_name|a11y_set_description|kitapp\.text|app\.label|app\.button|'
                  r'app\.set_text|screenax\.note\w*)\(')
CLASS_SELECTOR = re.compile(r'\.([a-z][a-z0-9_-]*)')
ENTRY = re.compile(r'^([a-z0-9_.]+) = (.+)$')


def code_of(line):
    """The line without its // comment (a // inside a string stays)."""
    quoted = False
    i = 0
    while i < len(line):
        if quoted and line[i] == "\\":
            i += 2
            continue
        if line[i] == '"':
            quoted = not quoted
        elif not quoted and line.startswith("//", i):
            return line[:i]
        i += 1
    return line


def is_text(s):
    """Does a literal read like something said to a person?"""
    if not re.search(r"[^\W\d_]{2}", s):
        return False
    if any(c.isalpha() and ord(c) > 127 for c in s):
        return True
    return bool(re.search(r"(^|[^A-Za-z0-9_])[A-Z][a-z]", s)
                or re.search(r"[A-Za-z]{2}[.,:]? [A-Za-z]|[A-Za-z] [A-Za-z]{2}|^[,.:;]? [a-z]{2}|[a-z]{2} $", s)
                or s in ("OK", "AM", "PM"))


def stylesheet_classes(sheet):
    """The class names the selectors of a stylesheet define."""
    rules = re.sub(r"/\*.*?\*/", "", sheet, flags=re.S)
    selectors = re.findall(r"([^{}]+)\{", rules)
    return frozenset(name for s in selectors for name in CLASS_SELECTOR.findall(s))


@functools.lru_cache(maxsize=None)
def folder_classes(folder):
    names = frozenset()
    for path in glob.glob(os.path.join(folder, "*.fss")):
        with open(path, encoding="utf-8") as f:
            names |= stylesheet_classes(f.read())
    return names


def is_class_list(s, classes):
    words = s.split()
    return bool(words) and classes.issuperset(words)


def stray_literals(line, classes=frozenset()):
    """The literals of one source line that must be on the allow list."""
    code = code_of(line)
    if code.lstrip().startswith(("import ", "export ")) or "__include_str" in code:
        return []
    rest = CALL.sub("uistr.t()", code)
    spoken = SINK.search(rest)
    out = []
    for m in LITERAL.finditer(rest):
        s = m.group(1)
        if is_class_list(s, classes):
            continue
        if is_text(s) or (spoken and re.search(r"[^\W\d_]{2}", s)):
            out.append(s)
    return out


def read_table(path, findings):
    table = {}
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            m = ENTRY.match(line)
            if not m:
                findings.append("BAD LINE %s:%d %s" % (path, n, line[:60]))
            elif m.group(1) in table:
                findings.append("DOUBLE KEY %s:%d %s" % (path, n, m.group(1)))
            else:
                table[m.group(1)] = m.group(2)
    return table


def check_keys(tables, calls):
    """calls: (key, english or "", "file:line")."""
    findings = []
    english = {}
    for key, en, at in calls:
        for lang in ("de", "ar"):
            if key not in tables[lang]:
                findings.append("NO %s TEXT %s (%s)" % (lang.upper(), key, at))
        if not en and key not in tables["en"]:
            findings.append("NO EN TEXT %s (%s)" % (key, at))
        if en and english.setdefault(key, en) != en:
            findings.append("TWO ENGLISH TEXTS %s (%s): %r / %r" % (key, at, english[key], en))
    for key in sorted(set(tables["de"]) ^ set(tables["ar"])):
        findings.append("ONLY ONE OF DE/AR %s" % key)
    for key in sorted(set(tables["en"]) - set(tables["de"])):
        findings.append("NO DE TEXT %s (ui.en.opmsg)" % key)
    return findings


def scan(paths):
    calls, literals, stray = [], set(), collections.Counter()
    for path in paths:
        with open(path, encoding="utf-8") as f:
            for n, line in enumerate(f, 1):
                code = code_of(line)
                for m in CALL.finditer(code):
                    calls.append((m.group(1), m.group(2) or "", "%s:%d" % (path, n)))
                literals.update(m.group(1) for m in LITERAL.finditer(code))
                if path not in DATA_FILES:
                    classes = folder_classes(os.path.dirname(path))
                    stray.update((path, s) for s in stray_literals(line, classes))
    return calls, literals, stray


def read_allowed():
    allowed = collections.Counter()
    with open(ALLOW, encoding="utf-8") as f:
        for line in f:
            line = line.rstrip("\n")
            if line and not line.startswith("#"):
                count, path, literal = line.split("\t", 2)
                allowed[(path, literal)] = int(count)
    return allowed


def audit():
    findings = []
    tables = {code: read_table("lib/fui/locale/ui.%s.opmsg" % code, findings) for code in LANGS}
    paths = sorted(p for p in glob.glob("lib/fui/**/*.fi", recursive=True) if p != "lib/fui/uistr.fi")
    calls, literals, stray = scan(paths)
    findings += check_keys(tables, calls)
    used = {key for key, _, _ in calls} | literals
    # ctx.* is also offered to programs: they name these keys for their own entries
    findings += ["DEAD KEY %s" % key for key in sorted(set(tables["de"]) - used) if not key.startswith("ctx.")]
    allowed = read_allowed()
    for (path, s), n in sorted((stray - allowed).items()):
        findings.append("TEXT PAST THE CATALOGUE %s: \"%s\" (%dx)" % (path, s[:60], n))
    for (path, s), n in sorted((allowed - stray).items()):
        findings.append("STALE ALLOW ENTRY %s: \"%s\" (%dx)" % (path, s[:60], n))
    for line in findings:
        print(line)
    print("uistr audit: %d calls, %d keys, %d findings" % (len(calls), len(tables["de"]), len(findings)))
    return 1 if findings else 0


def selftest():
    """The gate has teeth: each of these must be caught, and the clean forms must pass."""
    caught = [
        'let a: usize = app.label(a, "Saved", 0)',
        'arena_add(kx, ", selected")',
        'arena_add(kx, "working")',
        'return "No results"',
        'var w: str = " items"',
        'return "Zurück"',
    ]
    clean = [
        'return uistr.t("common.back", "Back")',
        'if eq(name, "toggle") { return 1 }  // "Not a text"',
        'let p: str = "/.config/user-dirs.dirs"',
    ]
    bad = ["not caught: " + c for c in caught if not stray_literals(c)]
    bad += ["false alarm: " + c for c in clean if stray_literals(c)]
    classes = stylesheet_classes("/* .gone */ .nav { a: 1.5px; } .nav.on:hover, .apptitle { }")
    styled = 'nav_item(a, "nav on", tr_first()) + app.label(a, "apptitle", 0)'
    if classes != {"nav", "on", "apptitle"} or stray_literals(styled, classes):
        bad.append("stylesheet class names are not recognised")
    if not stray_literals('app.label(a, "Nav on", 0)', classes) or not stray_literals(styled):
        bad.append("text passes as a class name")
    tables = {"en": {}, "de": {"a.b": "x"}, "ar": {}}
    if not any(f.startswith("NO AR TEXT") for f in check_keys(tables, [("a.b", "X", "f:1")])):
        bad.append("a missing language is not caught")
    for line in bad:
        print(line)
    print("uistr audit selftest: %d findings" % len(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(selftest() if "--selftest" in sys.argv[1:] else audit())
