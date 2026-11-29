# std.json and std.num speed

## Method

- Float to text: Schubfach (`lib/num/schubfach.fi`) with a 128 bit table of powers of ten (`lib/num/dtoa_table.fi`). It replaced the Dragon4 bignum path. Same digits as before (shortest, closest), no scratch memory.
- Text to float: Eisel-Lemire (`strtod_lemire` in `lib/num/strtod.fi`) with a 128 bit table of powers of five (`lib/num/strtod_table.fi`). Normal results only; subnormal, overflow, round-to-odd (f32) and ambiguous products still take the exact bignum path.
- JSON numbers: `parse_number_fast` in `lib/std/json.fi` scans the number once, collects up to 19 digits with 8-digit word steps and calls `num.f64_from_decimal`. Anything unusual returns false and the old scanner reports or parses it.
- Tables: `python3 tools/num/gen_pow_tables.py` rewrites both table files (`--check` verifies them). Then `python3 tools/strlib/expand.py --all`.

## Measuring

```
python3 tools/jsonbench/gen.py <dir>            mixed.json (17.8 MB), floats, ints, strings, pretty, floats100k
firnc --opt-level=release-fast -o bench tools/jsonbench/bench.fi
bench parse|write|writec|dump <file> <reps> <out>   best repetition in us (CPU time), dump = compact text
python3 tools/jsonbench/py_ref.py parse|write|writec <file> <reps>   Python yardstick
python3 tools/num/strtod_cross.py gen 600000 11 in.txt; strtod_cross in.txt out.txt; strtod_cross.py check in.txt out.txt
bash tools/dtoa_vectors/run.sh 400000 777       shortest digits against Rust
```

## Results (Desktop, Host Load 55-65, so only ratios count)

| Measurement | before | after |
|---|---|---|
| parse mixed.json 17.8 MB, instructions (release-fast) | 1227 M | 691 M |
| parse 3.3 MB x3, instructions (release-safe) | 794 M | 434 M |
| parse mixed.json, CPU time | 360 ms | 188 ms |
| parse floats.json 8.4 MB, CPU time | 310 ms | 103 ms |
| write 100k doubles (json.dumps defaults), CPU time | 450-670 ms | 48-60 ms |

Checked against Python (`tools/jsonsort_cross`: 35390 outputs byte for byte, 0 differences), against Rust (`dtoa_vectors`: 400000 shortest forms), against `float()` (`strtod_cross`: 600000 strings incl. exact midpoints, 0 differences), JSONTestSuite (y_ 95/95, n_ 188/188), a64 under qemu, Windows under wine and WebAssembly under node (all byte-identical to x86-64).

## Open

- WebAssembly size: the two tables cost about 20 KB (small JSON program, release-fast 45.6 KB to 67.1 KB).
- Remaining parse cost: `parse_value` (about 190 instructions per value), `parse_string_raw`, register pressure in `parse_number_fast`.
