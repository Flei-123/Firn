# std.json and std.num speed

## Method

- Float to text: Schubfach (`lib/num/schubfach.fi`) with a 128 bit table of powers of ten (`lib/num/strtod_table.fi`, derived in `sf_power`). It replaced the Dragon4 bignum path. Same digits as before (shortest, closest), no scratch memory.
- Text to float: Eisel-Lemire (`strtod_lemire` in `lib/num/strtod.fi`) with a 128 bit table of powers of five (`lib/num/strtod_table.fi`). Normal results only; subnormal, overflow, round-to-odd (f32) and ambiguous products still take the exact bignum path.
- JSON numbers: `parse_number_fast` in `lib/std/json.fi` scans the number once, collects up to 19 digits with 8-digit word steps and calls `num.f64_from_decimal`. Anything unusual returns false and the old scanner reports or parses it.
- Parser structure: `parse_value` only dispatches on the first byte; objects, arrays and literals run in `parse_object`, `parse_array`, `parse_literal_value` (keeps the hot frame small). Children are linked through a local `prev` index, `last` and `nchild` are written once per container. Literals compare one 32 bit word.
- Digits: `non_digit_mask` finds the first non-digit byte of an 8 byte word, `partial_digits_value` converts the 1-7 leading digits in one word step (shift in ASCII zeros, `eight_digits_value`), so a number needs about 3 word steps instead of one loop round per digit.
- Strings: `parse_string_raw` scans one word at a time (SWAR) and, when the string ends in `"` without an escape, copies and returns; anything else goes to `parse_string_slow` (escapes, controls, unterminated).
- Positions: line and column are no longer tracked while parsing. `fail` counts the newlines in front of the cursor, once, when an error is recorded (same numbers as before, checked on 60983 documents).
- Nodes: 32 bytes (`kind`/`is_int`/`klen`, `koff`, `next`/`len`, `val`; `val` is the first child, the string offset or the number, by kind), written by `node_init` with four 64 bit stores; `node_new` is inlined, the grow path is out of line. Peak memory added by parsing (RSS, 23.12.2026, before with 64 byte nodes): mixed 17.8 MB 74 -> 34 MB, ints 8 MB 83 -> 38 MB, floats 8 MB 36 -> 16 MB.
- Tables: `python3 tools/num/gen_pow_tables.py` rewrites both table files (`--check` verifies them). Then `python3 tools/strlib/expand.py --all`.

## Measuring

```
python3 tools/jsonbench/gen.py <dir>            mixed.json (17.8 MB), floats, ints, strings, pretty, floats100k
firnc --opt-level=release-fast -o bench tools/jsonbench/bench.fi
bench parse|write|writec|dump <file> <reps> <out>   best repetition in us (CPU time), dump = compact text
python3 tools/jsonbench/py_ref.py parse|write|writec <file> <reps>   Python yardstick
python3 tools/jsonbench/probe_gen.py in.bin testdata/json/JSONTestSuite.tar.gz   framed mutants (60983 documents)
probe in.bin > out.txt   per document: error code, line, column, or hash of the dump and of every node field; compare two builds with cmp
python3 tools/num/strtod_cross.py gen 600000 11 in.txt; strtod_cross in.txt out.txt; strtod_cross.py check in.txt out.txt
bash tools/dtoa_vectors/run.sh 400000 777       shortest digits against Rust
```

## Results (Desktop, Host Load 55-70, so only ratios count)

| Measurement | start | after Schubfach + Lemire | now |
|---|---|---|---|
| parse mixed.json 17.8 MB, instructions (release-fast) | 1227 M | 691 M | 551 M |
| parse 3.3 MB x3, instructions (release-safe) | 794 M | 434 M | 341.5 M |
| parse 3.3 MB ints / floats / strings / pretty, instructions | | 84.9 / 63.3 / 34.5 / 53.9 M | 62.0 / 52.2 / 29.2 / 43.4 M |
| parse mixed.json, CPU time (best of 10) | 360 ms | 188 ms | 119.5 ms (Python 857 ms in the same minute, 567 ms on a quiet machine) |
| parse floats.json 8.4 MB, CPU time | 310 ms | 103 ms | 57 ms (Python 512 ms) |
| write 100k doubles (json.dumps defaults), CPU time | 450-670 ms | 48-60 ms | 46.5 ms (Python 163 ms) |

Checked against Python (`tools/jsonsort_cross`: byte for byte), against Rust (`dtoa_vectors`: 400000 shortest forms), against `float()` (`strtod_cross`: 600000 strings incl. exact midpoints, 0 differences), JSONTestSuite (y_ 95/95, n_ 188/188) and a differential probe of the old and the new parser on 60983 documents (all JSONTestSuite files, every truncation, every deletion and 40 byte substitutions of a dozen documents, nesting 198-205): error code, line, column and every node field are equal in release-fast and release-safe; a64 under qemu (new equals old), Windows under wine and WebAssembly under node give the same answers as x86-64.

## Open

- WebAssembly size: the two tables cost about 20 KB (small JSON program, release-fast 45.6 KB before the tables, 65.6 KB now).
- Remaining parse cost per value: `parse_number_fast` (about 225 instructions per number, the frame spills), `parse_string_raw` (about 118 per string and key), `parse_object` (four `skip_ws` and two `peek` per member). A 16 byte SIMD string scan is left out on purpose: `v128` does not build for every WebAssembly target.
