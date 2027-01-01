#!/usr/bin/env python3
"""Measures the Firn libraries against simdjson, libdeflate, ripgrep, libpng and libjpeg-turbo.

    run.py [--lib json,search] [--simdjson DIR] [--rg PATH] [--no-instructions] [--markdown FILE]
"""
import argparse
import os
import subprocess
import sys
import tempfile

import build
import compare
import measure
from cases import CASES


def parse_args():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--lib", default=",".join(build.LIBS))
    ap.add_argument("--simdjson", default=os.environ.get("SIMDJSON_DIR", ""))
    ap.add_argument("--rg", default=os.environ.get("RG", "rg"))
    ap.add_argument("--no-instructions", action="store_true")
    ap.add_argument("--markdown")
    return ap.parse_args()


def measure_case(case, args, work, inputs):
    firn, ref = os.path.join(work, "firn_" + case.lib), os.path.join(work, "ref_" + case.lib)
    dumps = [os.path.join(work, side + ".dump") if case.check in ("pixels", "jpeg") else None
             for side in ("firn", "ref")]
    f_check, f_ms = measure.harness_run(firn, case, inputs, dumps[0])
    f_ins = None if args.no_instructions else measure.harness_instructions(firn, case, inputs, work)
    if case.lib == "search":
        r_check, r_ms, r_ins = measure.rg_run(args.rg, case, inputs, work)
    else:
        r_check, r_ms = measure.harness_run(ref, case, inputs, dumps[1])
        r_ins = None if args.no_instructions else measure.harness_instructions(ref, case, inputs, work)
    wrong = compare.verdict(case, f_check, r_check, dumps[0], dumps[1], os.path.join(inputs, case.file))
    return f_ms, r_ms, f_ins, r_ins, wrong


def row(case, result):
    f_ms, r_ms, f_ins, r_ins, wrong = result
    ins = "%.1f | %.1f | %.2f" % (f_ins / 1e6, r_ins / 1e6, f_ins / r_ins) if f_ins and r_ins else "- | - | -"
    return "| %s | %s | %.2f | %.2f | %.2f | %s |" % (
        case.name, ins, f_ms, r_ms, f_ms / r_ms if r_ms else 0, wrong or "ok")


def main():
    args = parse_args()
    libs = args.lib.split(",")
    if "json" in libs and not args.simdjson:
        sys.exit("json needs --simdjson DIR (amalgamated simdjson.h and simdjson.cpp)")
    header = ["| case | Firn M instr | ref M instr | x | Firn ms | ref ms | x | result |",
              "|---|---|---|---|---|---|---|---|"]
    print("\n".join(header), flush=True)
    lines, failed = list(header), 0
    with tempfile.TemporaryDirectory(prefix="libbench-") as work:
        inputs = os.path.join(work, "inputs")
        subprocess.run([sys.executable, os.path.join(build.HERE, "gen_inputs.py"), inputs], check=True)
        build.build(work, libs, args.simdjson)
        for case in [c for c in CASES if c.lib in libs]:
            result = measure_case(case, args, work, inputs)
            failed += bool(result[4])
            lines.append(row(case, result))
            print(lines[-1], flush=True)
    if args.markdown:
        with open(args.markdown, "w") as f:
            f.write("\n".join(lines) + "\n")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
