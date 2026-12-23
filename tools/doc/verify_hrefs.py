#!/usr/bin/env python3
"""Check the relative links, anchors and images of Markdown files. Usage: verify_hrefs.py FILE.md ..."""
import os
import re
import sys

LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)|<img src=\"([^\"]+)\"")
FENCE = re.compile(r"```.*?```|`[^`\n]*`", re.S)


def anchors(path):
    with open(path, encoding="utf-8") as f:
        headings = re.findall(r"^#+\s+(.*)$", f.read(), re.M)
    return {re.sub(r"[^\w\- ]", "", h.strip().lower()).replace(" ", "-") for h in headings}


def broken(path):
    with open(path, encoding="utf-8") as f:
        text = FENCE.sub("", f.read())
    for match in LINK.finditer(text):
        link = match.group(1) or match.group(2)
        if "://" in link or link.startswith("mailto:"):
            continue
        target, _, fragment = link.partition("#")
        file = os.path.normpath(os.path.join(os.path.dirname(path), target)) if target else path
        if not os.path.exists(file):
            yield link
        elif fragment and file.endswith(".md") and fragment not in anchors(file):
            yield link


def main(paths):
    failed = 0
    for path in paths:
        for link in broken(path):
            print("%s: broken link %s" % (path, link), file=sys.stderr)
            failed = 1
    return failed


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
