"""usage: options_keys_check.py <decompiled Options + InputConstants> <our options.txt>"""
import re
import sys

# Added by vanilla after 1.20.1; 1.20.1 ignores an unknown key, so writing it is harmless.
NEWER_KEYS = {"hideSplashTexts"}


def main():
    java = open(sys.argv[1], encoding="utf-8").read()
    known = set(re.findall(r'process\("([A-Za-z0-9_]+)"', java)) | NEWER_KEYS
    binds = set(re.findall(r'KeyMapping\(\s*"(key\.[A-Za-z0-9.]+)"', java))
    names = set(re.findall(r'"(key\.(?:keyboard|mouse)\.[a-z0-9.]+)"', java))
    sounds = "master music record weather block hostile neutral player ambient voice".split()
    parts = "cape jacket left_sleeve right_sleeve left_pants_leg right_pants_leg hat".split()
    known |= {"soundCategory_" + s for s in sounds} | {"modelPart_" + p for p in parts}
    known |= {"key_" + b for b in binds}
    bad = []
    count = 0
    for line in open(sys.argv[2], encoding="utf-8").read().splitlines():
        if not line:
            continue
        key, value = line.split(":", 1)
        count += 1
        if key not in known:
            bad.append("vanilla does not read " + key)
        elif key.startswith("key_") and value not in names:
            bad.append("vanilla has no key named " + value)
    for problem in bad:
        print("  FAIL  " + problem)
    print("  checked %d lines against %d vanilla bindings and %d key names" % (count, len(binds), len(names)))
    sys.exit(1 if bad or count < 60 or len(binds) < 30 else 0)


main()
