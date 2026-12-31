# scale: check and build times after one changed line

The same program (same functions, same module graph) in Rust, Blood and Firn, up to 4,501 files and about
1,045,000 lines. Measured: a cold run and the run after one line changed in the last and in a middle package.

| File | Task |
|---|---|
| `third_party/blood_benchmarks/` | the generator of the Rust and Blood workspaces, unchanged, with its MIT licence |
| `rs2fi.py` | the Firn workspace from the Rust one |
| `toolchains.py` | how each compiler checks and builds; a new compiler is a class here |
| `duel.py` | edits and measures |

## Run

    D=$(mktemp -d)
    python3 third_party/blood_benchmarks/gen_matrix.py --scale large --out $D/large --langs rust,blood
    python3 rs2fi.py $D/large/rust $D/large/firn
    FIRNC=<firnc> FIRNLIB=<repo>/lib DUEL_TMP=$D/tmp /root/jarvis/bin/heavy python3 duel.py firn $D/large 3
    rm -rf $D

`--scale medium` is about 35,000 lines. Foreign compilers are not part of this repository; run them as
`../README.md` describes (in a container without network). Times depend on the load of the machine, so note it
and compare runs taken side by side. Gate for the work after an edit: `tools/check/scale_gate.sh`.
