import sys, re, subprocess, bisect
out, binp, fn_filter, topn = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
src_root = sys.argv[5]
syms = []
for line in subprocess.run(["nm", "-n", binp], capture_output=True, text=True).stdout.splitlines():
    p = line.split()
    if len(p) == 3 and p[1] in "tT":
        syms.append((int(p[0], 16), p[2]))
addrs = [a for a, _ in syms]
def name(a):
    i = bisect.bisect_right(addrs, a) - 1
    return syms[i][1] if i >= 0 else "?"
files = {}
cur_file = None
cost = {}
instr_cost = {}
last_instr = 0
last_line = 0
skip_next = False
def parse_pos(tok, last):
    if tok == "*":
        return last
    if tok.startswith("+"):
        return last + int(tok[1:], 0)
    if tok.startswith("-"):
        return last - int(tok[1:], 0)
    return int(tok, 0)
for raw in open(out):
    raw = raw.rstrip("\n")
    m = re.match(r"(fl|fi|fe|cfl|cfi)=\((\d+)\)(?: (.*))?", raw)
    if m:
        if m.group(3):
            files[m.group(2)] = m.group(3)
        if m.group(1) in ("fl", "fi", "fe"):
            cur_file = files.get(m.group(2))
        continue
    if raw.startswith("calls="):
        skip_next = True
        continue
    if raw and (raw[0] in "0123456789+-*"):
        parts = raw.split()
        if len(parts) < 3:
            continue
        last_instr = parse_pos(parts[0], last_instr)
        last_line = parse_pos(parts[1], last_line)
        if skip_next:
            skip_next = False
            continue
        c = int(parts[2])
        if name(last_instr) == fn_filter or fn_filter == "ALL":
            key = (cur_file, last_line)
            cost[key] = cost.get(key, 0) + c
            instr_cost[last_instr] = instr_cost.get(last_instr, 0) + c
tot = sum(cost.values())
print("total", tot)
cache = {}
def src_line(f, n):
    if f not in cache:
        try:
            cache[f] = open(src_root + "/" + f.lstrip("./")).read().split("\n")
        except Exception:
            cache[f] = []
    L = cache[f]
    return L[n - 1].strip() if 0 < n <= len(L) else "?"
for (f, n), c in sorted(cost.items(), key=lambda x: -x[1])[:topn]:
    print("%10d %5.1f%%  %s:%d  %s" % (c, 100.0 * c / tot, (f or "?").split("/")[-1], n, src_line(f or "?", n)[:90]))
