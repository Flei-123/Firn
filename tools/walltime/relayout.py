import re, sys

INV = {"jl": "jge", "jge": "jl", "jle": "jg", "jg": "jle", "jb": "jae", "jae": "jb", "jbe": "ja", "ja": "jbe",
       "je": "jne", "jne": "je", "js": "jns", "jns": "js", "jo": "jno", "jno": "jo", "jz": "jnz", "jnz": "jz",
       "jp": "jnp", "jnp": "jp", "jc": "jnc", "jnc": "jc"}

def parse(path, fn_label):
    lines = open(path).read().split("\n")
    start = lines.index(fn_label + ":")
    end = next(i for i in range(start + 1, len(lines)) if lines[i].startswith(".globl") or lines[i].startswith(".type") or lines[i].startswith(".size"))
    return lines[:start], lines[start:end], lines[end:]

def split_blocks(body, prefix):
    pro = []
    blocks = []
    names = []
    cur = None
    lab = re.compile(r"^(\.L" + re.escape(prefix) + r"__bb\d+):$")
    for ln in body:
        m = lab.match(ln)
        if m:
            cur = []
            blocks.append(cur)
            names.append(m.group(1))
        elif cur is None:
            pro.append(ln)
        else:
            cur.append(ln)
    return pro, names, blocks

def insn_lines(b):
    return [l for l in b if l.strip() and not l.strip().startswith(".loc") and not l.strip().startswith(".p2align")]

def term(b):
    ins = insn_lines(b)
    if ins and ins[-1].strip().startswith("jmp "):
        return ("jmp", ins[-1].split()[1], None)
    if ins and ins[-1].strip().startswith("ret"):
        return ("ret", None, None)
    if ins and re.match(r"\s*j[a-z]+ ", ins[-1]) :
        op, tgt = ins[-1].split()
        return ("jcc", tgt, op)
    return ("fall", None, None)

def relayout(path, fn_label, prefix, order, out):
    pre, body, post = parse(path, fn_label)
    pro, names, blocks = split_blocks(body, prefix)
    idx = {n: i for i, n in enumerate(names)}
    orig_next = {names[i]: (names[i + 1] if i + 1 < len(names) else None) for i in range(len(names))}
    order_names = [".L%s__bb%d" % (prefix, k) for k in order]
    assert sorted(order_names) == sorted(names), (set(names) ^ set(order_names))
    res = list(pre) + list(pro)
    for pos, n in enumerate(order_names):
        b = list(blocks[idx[n]])
        kind, tgt, op = term(b)
        nxt = order_names[pos + 1] if pos + 1 < len(order_names) else None
        res.append(n + ":")
        ins_pos = [i for i, l in enumerate(b) if l.strip() and not l.strip().startswith(".loc")]
        if kind == "fall":
            fall = orig_next[n]
            res.extend(b)
            if fall is not None and nxt != fall:
                res.append("    jmp " + fall)
        elif kind == "ret":
            res.extend(b)
        elif kind == "jmp":
            if tgt == nxt:
                res.extend(b[: ins_pos[-1]])
            else:
                res.extend(b)
        else:
            fall = orig_next[n]
            body_wo = b[: ins_pos[-1]]
            if nxt == fall:
                res.extend(b)
            elif nxt == tgt:
                res.extend(body_wo)
                res.append("    %s %s" % (INV[op], fall))
            else:
                res.extend(b)
                res.append("    jmp " + fall)
    res.extend(post)
    open(out, "w").write("\n".join(res))

if __name__ == "__main__":
    path, fn_label, prefix, orderfile, out = sys.argv[1:6]
    order = [int(x) for x in open(orderfile).read().split()]
    relayout(path, fn_label, prefix, order, out)
