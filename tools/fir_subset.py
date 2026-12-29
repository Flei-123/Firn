#!/usr/bin/env python3
# tools/fir_subset.py A B -- exit 0 when every function of B (one-file dump) appears byte-identical in A
# (firnc0 merged program, which also holds runtime functions pulled in by the implicit gc import).
# Prints the instruction count of the compared functions.
import re
import sys

ALLOC_CALL = re.compile(r"call\.ptr @__gc_alloc_raw\((%\d+),")


def mask_type_ids(body):
    # The GC type id of a record counts the classes registered before it, and only the merged
    # program registers those of the runtime.
    for value in ALLOC_CALL.findall(body):
        body = re.sub(rf"(?m)^(  {value} = const\.u64 )\d+$", r"\g<1>TYPE_ID", body)
    return body


def number_texts(body):
    # firnc0 names a static text by its content hash, firnc1 by lowering order: compare by first use.
    names = {}
    return re.sub(r"@text#[0-9a-f]+", lambda m: names.setdefault(m.group(0), f"@text#{len(names)}"), body)


def blocks(path):
    out = {}
    name = None
    cur = []
    for line in open(path).read().split("\n"):
        if line.startswith("fn @"):
            name = line.split("(")[0]
            cur = [line]
        elif name is not None:
            cur.append(line)
            if line == "}":
                out[name] = number_texts(mask_type_ids("\n".join(cur)))
                name = None
    return out


a = blocks(sys.argv[1])
b = blocks(sys.argv[2])
if not b:
    sys.exit(1)
count = 0
for k, v in b.items():
    if a.get(k) != v:
        sys.exit(1)
    count += sum(1 for l in v.split("\n") if l.startswith("  "))
print(count)
