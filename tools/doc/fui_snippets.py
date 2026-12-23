#!/usr/bin/env python3
"""Write every ```firn block of the given Markdown files to <outdir>/<file>_<n>.fi and print the paths."""
import os
import sys


def blocks(path):
    current = None
    with open(path, encoding="utf-8") as f:
        for line in f:
            if current is None and line.rstrip() == "```firn":
                current = []
            elif current is not None and line.rstrip() == "```":
                yield "".join(current)
                current = None
            elif current is not None:
                current.append(line)


def main(argv):
    outdir = argv[0]
    for path in argv[1:]:
        stem = os.path.splitext(os.path.basename(path))[0].replace("-", "_")
        for index, code in enumerate(blocks(path)):
            target = os.path.join(outdir, "%s_%d.fi" % (stem, index))
            with open(target, "w", encoding="utf-8") as f:
                f.write(code)
            print(target)


if __name__ == "__main__":
    main(sys.argv[1:])
