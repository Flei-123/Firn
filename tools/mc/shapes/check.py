#!/usr/bin/env python3
"""check.py <dump-output> <minecraft-data/data/pc/1.20 dir> -- compares the collision boxes of lib/mc/mc_shapes.fi (dump.fi) with
minecraft-data blockCollisionShapes for EVERY state of the modelled families (s11: panes, bars, anvils, cauldrons, hoppers, farmland, dirt path, soul sand, mud, honey), as 1/32 voxel sets (union of boxes).
Prints 'ok <family> <n>' lines, 'MISSING' for states of the families that got no shape, 'DIFF' lines; exit 1 on any difference.
Informational: block names with a partial (non-cube) shape that mc_shapes does not model."""
import functools, json, sys
dump, d = sys.argv[1], sys.argv[2]
cs = json.load(open(d + "/blockCollisionShapes.json"))
bl = json.load(open(d + "/blocks.json"))
shapes = cs["shapes"]

# A shape is one integer with a bit per 1/32 voxel: 64 KiB at most. A set of tuples took megabytes per
# shape, and a broken dump with huge coordinates filled the memory of the whole machine.
LOW, SIDE = -16, 80

def vox(boxes):
    return vox_(tuple(tuple(b) for b in boxes))

@functools.lru_cache(maxsize=1024)
def vox_(boxes):
    mask = 0
    for b in boxes:
        x0, y0, z0, x1, y1, z1 = [round(c * 32) - LOW for c in b]
        if not all(0 <= v <= SIDE for v in (x0, y0, z0, x1, y1, z1)):
            sys.exit("DIFF box outside the voxel grid: %r" % (b,))
        if x1 <= x0 or y1 <= y0 or z1 <= z0:
            continue
        row = ((1 << (z1 - z0)) - 1) << z0
        plane = 0
        for y in range(y0, y1):
            plane |= row << (y * SIDE)
        for x in range(x0, x1):
            mask |= plane << (x * SIDE * SIDE)
    return mask

def voxels(mask):
    return bin(mask).count("1")

got = {}
for line in open(dump):
    t = line.split()
    if not t or t[0] != "S":
        continue
    st, code, nb = int(t[1]), int(t[2]), int(t[3])
    nums = list(map(int, t[4:]))
    # A wrong box count would otherwise build boxes until the memory of the machine is full.
    if len(nums) != nb * 6:
        sys.exit("DIFF state %d: %d boxes announced, %d numbers follow" % (st, nb, len(nums)))
    got[st] = (code, [tuple(c / 32 for c in nums[i * 6:i * 6 + 6]) for i in range(nb)])

fams = [("fence", lambda n: n.endswith("_fence")), ("fence_gate", lambda n: n.endswith("_fence_gate")),
        ("wall", lambda n: n.endswith("_wall")), ("door", lambda n: n.endswith("_door")),
        ("trapdoor", lambda n: n.endswith("_trapdoor")), ("bed", lambda n: n.endswith("_bed")),
        ("chest", lambda n: n in ("chest", "trapped_chest", "ender_chest")),
        ("pane", lambda n: n.endswith("glass_pane") or n == "iron_bars"), ("anvil", lambda n: n.endswith("anvil")),
        ("cauldron", lambda n: n.endswith("cauldron")), ("hopper", lambda n: n == "hopper"),
        ("low", lambda n: n in ("farmland", "dirt_path", "soul_sand", "mud", "honey_block"))]
# s14: every other block with a partial shape comes from the generated table mc_shape_data
RULE = ("_slab", "_stairs", "_carpet")
tabnames = set()
for b in bl:
    n = b["name"]
    if n.endswith(RULE) or n == "snow" or any(p(n) for _, p in fams):
        continue
    ids = cs["blocks"].get(n)
    for i in set(ids if isinstance(ids, list) else [ids]):
        if shapes[str(i)] not in ([], [[0, 0, 0, 1, 1, 1]]):
            tabnames.add(n)
            break
fams.append(("tab", lambda n: n in tabnames))
bad = 0
cnt = {}
modelled = set()
for b in bl:
    name = b["name"]
    fam = next((f for f, p in fams if p(name)), None)
    if not fam:
        continue
    modelled.add(name)
    ids = cs["blocks"].get(name)
    for st in range(b["minStateId"], b["maxStateId"] + 1):
        sid = ids[st - b["minStateId"]] if isinstance(ids, list) else ids
        if name == "scaffolding":
            if st in got and got[st][0] in (728, 729):
                cnt["scaffold_dynamic"] = cnt.get("scaffold_dynamic", 0) + 1
            else:
                bad += 1
                print("DIFF scaffold dynamic code", name, st)
            continue
        exp = vox(shapes[str(sid)])
        if st not in got:
            if exp:
                bad += 1
                print("MISSING", fam, name, st)
            else:
                cnt[fam] = cnt.get(fam, 0) + 1
            continue
        code, boxes = got[st]
        have = vox(boxes) if code != 65535 else 0
        if have != exp:
            bad += 1
            if bad < 30:
                print("DIFF", fam, name, st, "code", code, "missing", voxels(exp & ~have), "extra", voxels(have & ~exp))
        else:
            cnt[fam] = cnt.get(fam, 0) + 1
for f, n in cnt.items():
    print("  ok", f, n, "states")
print("  info: tab blocks", len(tabnames))
if len(tabnames) < 100:
    bad += 1
    print("DIFF tab: too few table blocks", len(tabnames))
print("RESULT mc-shapes-data:", "FAIL" if bad else "ok", bad)
sys.exit(1 if bad else 0)
