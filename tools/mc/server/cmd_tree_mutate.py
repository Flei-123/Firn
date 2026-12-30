# Counter-check input for cmd_tree_cmp.py: renames every "day" literal of /time in a captured declare_commands frame.
# usage: python3 -I cmd_tree_mutate.py <frames.json> <out.json>
import json
import sys

# Length-prefixed names as they appear on the wire. The node must be part of the compared subset, otherwise the
# mutation is invisible to the comparison and the counter-check proves nothing.
ORIGINAL = b"\x03day".hex()
MUTATED = b"\x03dax".hex()

frames = json.load(open(sys.argv[1]))
if ORIGINAL not in frames[-1]:
    sys.exit("no 'day' literal in the frame")
frames[-1] = frames[-1].replace(ORIGINAL, MUTATED)
json.dump(frames, open(sys.argv[2], "w"))
