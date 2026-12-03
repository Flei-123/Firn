#!/usr/bin/env python3
import os
import re
import sys

FENCE = re.compile(r"^```(\S*)\s*$")
DIRECTIVE = re.compile(r"^//\s*(error|stdin|exit|build-only|args):?\s*(.*)$")
MODES = ("firn", "firn-error", "firn-test")


def read_blocks(path):
    blocks = []
    current = None
    with open(path, encoding="utf-8") as handle:
        for number, line in enumerate(handle, 1):
            line = line.rstrip("\n")
            match = FENCE.match(line)
            if current is None:
                if match and match.group(1):
                    current = {"lang": match.group(1), "line": number, "text": []}
            elif line.startswith("```"):
                blocks.append(current)
                current = None
            else:
                current["text"].append(line)
    return blocks


def split_directives(text):
    directives = {}
    for line in text:
        match = DIRECTIVE.match(line)
        if not match:
            break
        directives.setdefault(match.group(1), []).append(match.group(2))
    return directives


def write(path, content):
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(content)


def emit_case(work, doc, index, block, expected_output):
    base = os.path.join(work, "case%03d" % index)
    directives = split_directives(block["text"])
    write(base + ".fi", "\n".join(block["text"]) + "\n")
    if expected_output is not None:
        write(base + ".expected", "\n".join(expected_output) + "\n")
    for name, values in directives.items():
        write(base + "." + name, "\n".join(values) + "\n")
    return "%s\t%s\t%s:%d" % (block["lang"], base + ".fi", os.path.basename(doc), block["line"])


def extract(doc, work):
    blocks = read_blocks(doc)
    cases = []
    for index, block in enumerate(blocks):
        if block["lang"] not in MODES:
            continue
        following = blocks[index + 1] if index + 1 < len(blocks) else None
        expected = following["text"] if following and following["lang"] == "output" else None
        cases.append(emit_case(work, doc, len(cases), block, expected))
    return cases


if __name__ == "__main__":
    for case in extract(sys.argv[1], sys.argv[2]):
        print(case)
