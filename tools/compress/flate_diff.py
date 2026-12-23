#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""tools/compress/flate_diff.py -- the shared inflater against zlib.

    flate_diff.py <probe> [rounds] [seed]

Both front ends of lib/compress/flate (std.deflate, compress.gzip) decode a
seeded corpus made by zlib with every level, strategy and framing, then mutated
and truncated copies of it. Required: the same accept/reject decision as zlib and
the same octets on accept. Exit 1 on any difference.
"""
import gzip, os, random, shutil, subprocess, sys, tempfile, zlib

PROBE = os.path.abspath(sys.argv[1])
ROUNDS = int(sys.argv[2]) if len(sys.argv) > 2 else 200
RND = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
WORK = tempfile.mkdtemp(prefix="flate-diff-")

FRAMES = {"gzip": 31, "zlib": 15, "deflate": -15}
FRONTS = {"gzip": ("std-gzip", "gz"), "zlib": ("std-zlib", "zlib"), "deflate": ("std-deflate", "deflate")}
STRATEGIES = (zlib.Z_DEFAULT_STRATEGY, zlib.Z_FIXED, zlib.Z_HUFFMAN_ONLY, zlib.Z_RLE, zlib.Z_FILTERED)


def plain():
    n = RND.choice((0, 1, 2, 7, 100, 300, 4000, 70000, 200000))
    kind = RND.randrange(4)
    if kind == 0:
        return RND.randbytes(n)
    if kind == 1:
        return bytes([RND.randrange(256)]) * n
    words = [RND.randbytes(RND.randrange(1, 9)) for _ in range(RND.choice((2, 20, 500)))]
    out = bytearray()
    while len(out) < n:
        out += RND.choice(words)
        if kind == 3 and len(out) > 40:
            start = RND.randrange(len(out) - 30)
            out += out[start:start + RND.randrange(3, 300)]
    return bytes(out[:n])


def pack(data, frame):
    c = zlib.compressobj(RND.randrange(0, 10), zlib.DEFLATED, FRAMES[frame], 9, RND.choice(STRATEGIES))
    out = bytearray()
    step = RND.choice((len(data) + 1, 1000, 37))
    for at in range(0, len(data), step):
        out += c.compress(data[at:at + step])
        if step != len(data) + 1 and RND.randrange(20) == 0:
            out += c.flush(zlib.Z_FULL_FLUSH)
    out += c.flush()
    return bytes(out)


def mutate(z):
    b = bytearray(z)
    k = RND.randrange(5)
    if not b:
        return bytes(b)
    at = RND.randrange(len(b))
    if RND.randrange(2):
        at = RND.randrange(min(len(b), 120))  # headers and code tables
    if k == 0:
        b[at] ^= 1 << RND.randrange(8)
    elif k == 1:
        b[at] = RND.randrange(256)
    elif k == 2:
        del b[at:]
    elif k == 3:
        del b[at:at + RND.randrange(1, 6)]
    else:
        b[at:at] = RND.randbytes(RND.randrange(1, 6))
    return bytes(b)


def raw_stream(z):
    """The octets of the raw DEFLATE stream at the start of z, or None."""
    d = zlib.decompressobj(-15)
    try:
        out = d.decompress(z, 1 << 24)
    except zlib.error:
        return None
    return out if d.eof else None


def reference_stream(z, frame):
    """compress.gzip: gzip takes members and zero padding (as python's gzip
    does); zlib and raw streams ignore what follows them."""
    if frame == "deflate":
        return raw_stream(z)
    try:
        if frame == "gzip":
            # python ignores the reserved flag bits; RFC 1952 says to refuse them
            return gzip.decompress(z) if z and not (len(z) > 3 and z[3] & 0xE0) else None
        d = zlib.decompressobj(15)
        out = d.decompress(z, 1 << 24)
    except (OSError, EOFError, zlib.error):
        return None
    return out if d.eof else None


def gzip_body(z):
    """Offset of the DEFLATE data behind a gzip header, or None."""
    if len(z) < 18 or z[:3] != b"\x1f\x8b\x08" or z[3] & 0xE0:
        return None
    flags, at = z[3], 10
    if flags & 4:
        at += 2 + int.from_bytes(z[at:at + 2], "little")
    for bit in (8, 16):
        if flags & bit:
            end = z.find(b"\0", at)
            at = len(z) + 1 if end < 0 else end + 1
    if flags & 2:
        at += 2
    return at if at + 8 <= len(z) else None


def reference_std(z, frame):
    """std.deflate: one member, the trailer is taken from the END of the input."""
    if frame == "deflate":
        return raw_stream(z)
    if frame == "zlib":
        if len(z) < 6 or z[0] & 15 != 8 or z[0] >> 4 > 7 or (z[0] * 256 + z[1]) % 31 or z[1] & 32:
            return None
        out = raw_stream(z[2:-4])
        good = out is not None and zlib.adler32(out) == int.from_bytes(z[-4:], "big")
        return out if good else None
    at = gzip_body(z)
    if at is None:
        return None
    out = raw_stream(z[at:-8])
    trailer = None if out is None else zlib.crc32(out).to_bytes(4, "little") + (len(out) & 0xFFFFFFFF).to_bytes(4, "little")
    return out if trailer == z[-8:] else None


def run(mode, fmt, src):
    dst = os.path.join(WORK, "out")
    args = [PROBE, mode, fmt, src, dst]
    if mode == "ds":
        args.append(str(RND.choice((1, 3, 977, 65536))))
    p = subprocess.run(args, capture_output=True, timeout=60)
    if p.returncode != 0 or not p.stdout.startswith((b"OK", b"ERROR")):
        return "crash rc=%d %r" % (p.returncode, p.stderr[-200:])
    if p.stdout.startswith(b"ERROR"):
        return None
    with open(dst, "rb") as f:
        return f.read()


def check(z, frame, label):
    src = os.path.join(WORK, "in")
    with open(src, "wb") as f:
        f.write(z)
    std, stream = FRONTS[frame]
    wanted = {std: reference_std(z, frame), stream: reference_stream(z, frame)}
    runs = [("d", std), ("d", stream)]
    if label == "valid" or len(z) < 4000:
        runs.append(("ds", stream))
    for mode, fmt in runs:
        want = wanted[fmt]
        got = run(mode, fmt, src)
        if got == want:
            continue
        keep = "/tmp/flate-diff-bad-%d" % len(FAILED)
        shutil.copy(src, keep)
        FAILED.append("%s %s %s: zlib=%s ours=%s saved %s" % (label, mode, fmt, brief(want), brief(got), keep))


def brief(v):
    if v is None:
        return "reject"
    return "%d octets" % len(v) if isinstance(v, bytes) else v


FAILED = []
try:
    for i in range(ROUNDS):
        data = plain()
        frame = RND.choice(list(FRAMES))
        z = pack(data, frame)
        check(z, frame, "valid")
        for _ in range(4):
            check(mutate(z), frame, "damaged")
        if len(FAILED) >= 10:
            break
finally:
    shutil.rmtree(WORK, ignore_errors=True)
for line in FAILED:
    print(line)
print("flate_diff: %d rounds, %d differences" % (i + 1, len(FAILED)))
sys.exit(1 if FAILED else 0)
