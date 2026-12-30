# Language comparison: Firn, Rust, Blood (Rattle: documentation only)

Purpose: repeatable measurements of run time, compile time, size, compiler memory and safety.
Results and interpretation: `docs/compare/LANGUAGES.md`.

## Run

    /root/jarvis/bin/heavy tools/compare/languages/run.py \
        --firn <dir with bin/firnc and lib/> --rust <rustc sysroot> --blood <unpacked release> --out <dir>
    python3 tools/compare/languages/report.py <dir>

Needs Docker. Foreign compilers are NOT part of this repository: take Blood only from the
official GitHub release and verify it against its `SHA256SUMS.txt`. Every compiler and every
program it produces runs as `nobody` in a container without network or host directories.

## Layout

- `programs/` one folder per benchmark, the same algorithm in each language; outputs must match.
- `safety/` small faulty programs; verdict is `build`, `runtime`, `crash`, `silent` or `hang`.
- `harness/` runs inside the container. New language: add a class in `toolchains.py`
  and a generator in `project.py`.
- `run.py` starts the containers, `report.py` renders the tables.
- `scale/` check and build times after one changed line, up to 1 million lines (own README).
