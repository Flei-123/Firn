import sys, re, subprocess, bisect
binp, out = sys.argv[1], sys.argv[2]
syms = []
for line in subprocess.run(["nm", "-n", binp], capture_output=True, text=True).stdout.splitlines():
    p = line.split()
    if len(p) == 3 and p[1] in "tT":
        syms.append((int(p[0], 16), p[2]))
addrs = [a for a, _ in syms]
def name(a):
    i = bisect.bisect_right(addrs, a) - 1
    return syms[i][1] if i >= 0 else "?"
ann = subprocess.run(["callgrind_annotate", out], capture_output=True, text=True).stdout
tot = {}
for line in ann.splitlines():
    m = re.match(r"\s*([\d,]+)\s+\(\s*[\d.]+%\)\s+(\S+?):(0x[0-9a-f]+)", line)
    if m:
        ir = int(m.group(1).replace(",", ""))
        n = name(int(m.group(3), 16))
        tot[n] = tot.get(n, 0) + ir
for n, v in sorted(tot.items(), key=lambda x: -x[1])[:int(sys.argv[3]) if len(sys.argv) > 3 else 25]:
    print("%14s  %s" % (format(v, ","), n))
