#!/usr/bin/env python3
"""usage: wav_level.py <pcm16.wav> <min-peak> -- fails unless the file holds audible samples."""
import array
import sys

data = open(sys.argv[1], "rb").read()
# a file sink that was interrupted has no final sizes in its header: read the samples behind the data tag
start = data.find(b"data") + 8
samples = array.array("h", data[start:start + (len(data) - start) // 2 * 2])
peak = max((abs(x) for x in samples), default=0)
print(f"  wav samples={len(samples)} peak={peak}")
sys.exit(0 if peak >= int(sys.argv[2]) else 1)
