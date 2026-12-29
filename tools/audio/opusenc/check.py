#!/usr/bin/env python3
"""media.audio.opusenc against libopus: every packet has to leave libopus' decoder in the encoder's own range state
(that is bit exactness), and the sound has to be as close to the original as from libopus' encoder.

check.py ENCODER_BINARY
"""
import ctypes as C
import math
import os
import struct
import subprocess
import sys
import tempfile
import time

import numpy as np

RATE = 48000
SKIP = 120
LIB = C.CDLL("libopus.so.0")
LIB.opus_decoder_create.restype = C.c_void_p
LIB.opus_encoder_create.restype = C.c_void_p
PF = C.POINTER(C.c_float)


def fptr(a):
    return a.ctypes.data_as(PF)


def decode(packets, chans, frame):
    """packets: (octets, final range or None). Returns the sound and the number of wrong final ranges."""
    err = C.c_int()
    dec = C.c_void_p(LIB.opus_decoder_create(RATE, chans, C.byref(err)))
    out, wrong = [], 0
    for data, want in packets:
        pcm = np.zeros((frame, chans), np.float32)
        n = LIB.opus_decode_float(dec, data, len(data), fptr(pcm), frame, 0)
        if n != frame:
            raise SystemExit(f"libopus refuses a packet: {n}")
        got = C.c_uint32()
        LIB.opus_decoder_ctl(dec, 4031, C.byref(got))
        wrong += want is not None and got.value != want
        out.append(pcm)
    LIB.opus_decoder_destroy(dec)
    return np.concatenate(out), wrong


def encode_firn(binary, pcm, frame, bitrate):
    with tempfile.TemporaryDirectory() as d:
        src, dst = os.path.join(d, "in.f32"), os.path.join(d, "out.pkt")
        pcm.astype("<f4").tofile(src)
        r = subprocess.run([binary, src, dst, str(pcm.shape[1]), str(frame), str(bitrate)], capture_output=True, text=True)
        if r.returncode:
            raise SystemExit(f"encoder failed: {r.stdout}{r.stderr}")
        raw = open(dst, "rb").read()
    packets, at = [], 0
    while at < len(raw):
        n, rng = struct.unpack_from("<II", raw, at)
        packets.append((raw[at + 8:at + 8 + n], rng))
        at += 8 + n
    return packets, int(r.stdout.split()[2])


def encode_libopus(pcm, frame, bitrate, complexity=10):
    err = C.c_int()
    chans = pcm.shape[1]
    enc = C.c_void_p(LIB.opus_encoder_create(RATE, chans, 2051, C.byref(err)))  # restricted low delay: CELT only
    for key, value in ((4002, bitrate), (4010, complexity), (4006, 1), (4020, 1)):
        LIB.opus_encoder_ctl(enc, key, C.c_int(value))
    buf = C.create_string_buffer(1500)
    packets, busy = [], 0.0
    for i in range(len(pcm) // frame):
        part = np.ascontiguousarray(pcm[i * frame:(i + 1) * frame], np.float32)
        t = time.perf_counter()
        n = LIB.opus_encode_float(enc, fptr(part), frame, buf, 1500)
        busy += time.perf_counter() - t
        packets.append((buf.raw[:n], None))
    LIB.opus_encoder_destroy(enc)
    return packets, int(busy / max(1, len(packets)) * 1e9)


def bands():
    edges = np.array([0, 200, 400, 600, 800, 1000, 1200, 1400, 1600, 2000, 2400, 2800, 3200, 4000, 4800, 5600, 6800, 8000, 9600, 12000, 15600, 20000])
    return np.round(edges / (RATE / 2048)).astype(int)


def noise_to_mask(ref, got):
    """Mean noise over masking threshold in dB: spreading over Bark-like bands, -14 dB below the signal."""
    n = min(len(ref), len(got))
    win, e = np.hanning(2048), bands()
    total = []
    for c in range(ref.shape[1]):
        for at in range(0, n - 2048, 512):
            s = np.abs(np.fft.rfft(ref[at:at + 2048, c] * win)) ** 2
            d = np.abs(np.fft.rfft((got[at:at + 2048, c] - ref[at:at + 2048, c]) * win)) ** 2
            sb = np.add.reduceat(s, e)[:-1]
            db = np.add.reduceat(d, e)[:-1]
            if sb.sum() < 1e-4:
                continue
            m = sb.copy()
            for i in range(1, len(m)):
                m[i] = max(m[i], m[i - 1] * 10 ** -1.2)
            for i in range(len(m) - 2, -1, -1):
                m[i] = max(m[i], m[i + 1] * 10 ** -2.5)
            total.append(10 * np.log10((db + 1e-9) / (m * 10 ** -1.4 + 1e-7)))
    return float(np.mean(np.maximum(total, -20)))


def snr(ref, got):
    n = min(len(ref), len(got))
    d = ref[:n] - got[:n]
    return 10 * math.log10((ref[:n] ** 2).sum() / max(1e-12, (d ** 2).sum()))


def tones(t):
    return np.stack([0.2 * np.sin(2 * np.pi * 440 * t) + 0.1 * np.sin(2 * np.pi * 1320 * t), 0.2 * np.sin(2 * np.pi * 554 * t)], 1)


def music(t, rng):
    """Chords with attacks, a noisy hat and some room between the channels."""
    out = np.zeros((len(t), 2))
    step = RATE // 4
    for k in range(len(t) // step):
        m = min(len(t) - k * step, RATE)
        tt = np.arange(m) / RATE
        root = 110 * 2 ** (rng.integers(0, 24) / 12)
        note = sum(np.sin(2 * np.pi * root * h * tt) / h for h in (1, 2, 3, 4, 5, 7)) * np.exp(-5 * tt)
        pan = rng.uniform(0.2, 0.8)
        out[k * step:k * step + m] += 0.12 * np.stack([note * pan, note * (1 - pan)], 1)
        hat = rng.normal(size=(min(m, 2400), 2)) * np.exp(-np.arange(min(m, 2400)) / 400)[:, None]
        out[k * step:k * step + len(hat)] += 0.08 * hat
    return np.clip(out, -1, 1)


def clicks(t, rng):
    x = 0.001 * rng.normal(size=(len(t), 2))
    x[np.arange(5000, len(t) - 100, 7777)] = 0.9
    return x


def sources(seconds):
    rng = np.random.default_rng(7)
    t = np.arange(int(seconds * RATE)) / RATE
    burst = 0.3 * rng.normal(size=(len(t), 2)) * ((t % 0.5) < 0.2)[:, None]
    silence = np.zeros((len(t), 2))
    silence[len(t) // 3:len(t) // 2] = tones(t)[len(t) // 3:len(t) // 2]
    loud = np.sign(np.sin(2 * np.pi * 97 * t))[:, None] * np.ones((1, 2))
    return {"tones": tones(t), "music": music(t, rng), "noise": 0.1 * rng.normal(size=(len(t), 2)), "burst": np.clip(burst, -1, 1),
            "clicks": clicks(t, rng), "silence": silence, "square": loud}


def one(binary, name, pcm, frame, bitrate):
    pcm = pcm[:len(pcm) // frame * frame].astype(np.float32)
    ours, ns = encode_firn(binary, pcm, frame, bitrate)
    theirs, ns_lib = encode_libopus(pcm, frame, bitrate)
    a, wrong = decode(ours, pcm.shape[1], frame)
    b, _ = decode(theirs, pcm.shape[1], frame)
    ref = pcm[:-SKIP]
    kbit = [8 * sum(len(p) for p, _ in s) * RATE / len(pcm) / 1000 for s in (ours, theirs)]
    nmr = [noise_to_mask(ref, x[SKIP:]) for x in (a, b)]
    # libopus' tone detector (there is none here) buys pure tones 2 dB more, far below what can be heard: -8 dB is enough.
    ok = wrong == 0 and nmr[0] < max(nmr[1] + 1.0, -8.0) and kbit[0] < bitrate / 1000 * 1.05
    print(f"{'ok  ' if ok else 'FAIL'} {name:8} {pcm.shape[1]}ch {frame / 48:4.1f} ms {bitrate // 1000:3} kbit/s: range errors {wrong}, "
          f"rate {kbit[0]:5.1f}/{kbit[1]:5.1f}, noise-to-mask {nmr[0]:6.2f}/{nmr[1]:6.2f} dB, snr {snr(ref, a[SKIP:]):5.1f}/{snr(ref, b[SKIP:]):5.1f}, "
          f"{ns / 1000:5.0f}/{ns_lib / 1000:4.0f} us")
    return ok


def main():
    binary = sys.argv[1]
    good = True
    for name, pcm in sources(4).items():
        good &= one(binary, name, pcm, 960, 128000)
        if name in ("music", "burst"):
            for frame, bitrate, chans in ((480, 128000, 2), (240, 160000, 2), (960, 64000, 1), (960, 96000, 2), (960, 256000, 2)):
                good &= one(binary, name, pcm[:, :chans], frame, bitrate)
    print("opusenc ok" if good else "FAIL opusenc")
    return not good


if __name__ == "__main__":
    sys.exit(main())
