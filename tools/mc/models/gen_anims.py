# SPDX-License-Identifier: MPL-2.0
"""Writes the keyframe tables lib/mc/entity_models/data_anim*.fi from the DumpAnimations output."""

FIXED = 10000
KEY_WORDS = 5
KEYS_PER_FILE = 1200


def parse(path):
    anims, channel = [], None
    for line in open(path):
        f = line.split()
        if f[0] == "A":
            anims.append({"name": f[1], "length": float(f[2]), "loop": int(f[3]), "channels": []})
        elif f[0] == "B":
            channel = {"bone": f[1], "target": int(f[2]), "keys": []}
            anims[-1]["channels"].append(channel)
        elif f[0] == "K":
            channel["keys"].append([float(x) for x in f[1:]])
    return anims


def grouped(values, per_line):
    return ",\n".join(", ".join(str(v) for v in values[i:i + per_line]) for i in range(0, len(values), per_line))


def array(name, values, per_line):
    return "static mut %s: [i32; %d] = [\n%s]\n" % (name, len(values), grouped(values, per_line))


def write(out, header, anims, part_code):
    """part_code(bone) is the (name id, index) code rows carry; scale channels are not drawn."""
    heads, channels, keys = [], [], []
    for a in anims:
        first = len(channels) // 4
        for c in a["channels"]:
            code = part_code(c["bone"])
            if c["target"] == 2 or code == 0:
                continue
            channels += [code, c["target"], len(keys) // KEY_WORDS, len(c["keys"])]
            for t, x, y, z, smooth in c["keys"]:
                keys += [round(v * FIXED) for v in (t, x, y, z)] + [int(smooth)]
        heads += [round(a["length"] * FIXED), a["loop"], first, len(channels) // 4 - first]
    files = []
    step = KEYS_PER_FILE * KEY_WORDS
    for k in range(0, len(keys), step):
        n = k // step
        chunk = keys[k:k + step]
        (out / ("data_keys_%d.fi" % n)).write_text("%sexport { KEYS }\n\n%s" % (header, array("KEYS", chunk, 4 * KEY_WORDS)))
        files.append(n)
    lines = [header] + ["import mc.entity_models.data_keys_%d" % n for n in files]
    names = ["A_" + a["name"] for a in anims]
    lines += ["", "export { head_value, channel_value, key_value, %s }" % ", ".join(names), ""]
    lines += ["const %s: i32 = %d" % (name, i) for i, name in enumerate(names)]
    lines += ["", array("HEADS", heads, 16), array("CHANNELS", channels, 16)]
    lines += ["fn head_value(anim: i32, field: usize) -> i32 { return HEADS[(anim as usize) * 4 + field] }", "",
              "fn channel_value(channel: usize, field: usize) -> i32 { return CHANNELS[channel * 4 + field] }", "",
              "fn key_value(key: usize, field: usize) -> i32 {",
              "    let at: usize = (key %% %d) * %d + field" % (KEYS_PER_FILE, KEY_WORDS),
              "    let chunk: usize = key / %d" % KEYS_PER_FILE]
    lines += ["    if chunk == %d { return data_keys_%d.KEYS[at] }" % (n, n) for n in files]
    lines += ["    return 0", "}"]
    (out / "data_anim.fi").write_text("\n".join(lines) + "\n")
