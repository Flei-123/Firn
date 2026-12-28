#!/usr/bin/env python3
"""Writes a clip for viewer.exe: access units of a moving test picture, each behind its length.

clip.py <out> <width> <height> <fps> <seconds> <kbit> [encoder]     needs PyAV; encoder: h264_nvenc (default), libx264
"""
import struct
import sys
from fractions import Fraction

import av

OPTIONS = {"h264_nvenc": {"preset": "p3", "tune": "ull", "zerolatency": "1", "delay": "0"},
           "libx264": {"preset": "ultrafast", "tune": "zerolatency"}}


def main(out, width, height, fps, seconds, kbit, encoder="h264_nvenc"):
    graph = av.filter.Graph()
    source = graph.add("testsrc2", f"size={width}x{height}:rate={fps}")
    pixels = graph.add("format", "yuv420p")
    sink = graph.add("buffersink")
    source.link_to(pixels)
    pixels.link_to(sink)
    graph.configure()
    codec = av.CodecContext.create(encoder, "w")
    codec.width, codec.height, codec.pix_fmt = int(width), int(height), "yuv420p"
    codec.time_base, codec.framerate = Fraction(1, int(fps)), Fraction(int(fps), 1)
    codec.gop_size, codec.max_b_frames = int(fps) * 4, 0
    codec.bit_rate, codec.options = int(kbit) * 1000, OPTIONS[encoder]
    with open(out, "wb") as file:
        for i in range(int(fps) * int(seconds)):
            frame = sink.pull()
            frame.pts, frame.time_base = i, codec.time_base
            unit = b"".join(bytes(packet) for packet in codec.encode(frame))
            if unit:
                file.write(struct.pack("<I", len(unit)) + unit)


main(*sys.argv[1:])
