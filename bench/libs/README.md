# bench/libs

Firn against the C/C++/Rust libraries people would otherwise use: JSON (simdjson),
zlib (libdeflate), literal text search (ripgrep), PNG (libpng), JPEG (libjpeg-turbo).

    python3 bench/libs/run.py --simdjson <dir> --rg <path to rg>

Needs g++, valgrind, Pillow and the dev packages of libdeflate, libpng, libjpeg-turbo.
simdjson (release amalgamation) and rg are not vendored; fetch them into a temp folder.

- `run.py` entry point; `cases.py` the case list; `build.py`, `measure.py`, `compare.py`.
- `firn/`, `ref/`: harnesses with one protocol (`<op> <input> <reps>` -> `check best_ns`).
- Instructions (callgrind, one operation) are stable under load; CPU milliseconds are not.
  Callgrind counts every round of `rep movs`, so copy-heavy code looks worse there than on a clock.
- The run is also the comparison test: it exits non-zero when a result differs from the reference.
- `check_decoders.py`: PNG/JPEG edge cases (filters, sizes, subsampling) against Pillow.
- The `ref ms` of ripgrep include its process start (about 9 ms); compare search by instructions.
