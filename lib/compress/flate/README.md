# compress.flate

The one DEFLATE (RFC 1951) inflater: two level decode tables, 64 bit refill, a
fast loop with a careful fallback at chunk, input and output borders.

| File | Task |
|---|---|
| `flate_input.fi` | bit input over memory chunks, `more` callback for the next one |
| `flate_tables.fi` | code lengths to decode table, validity rules of zlib |
| `flate_symbols.fi` | the symbols of one Huffman block |
| `flate_stream.fi` | block headers, stored blocks, `flate_run` |
| `flate_bitwriter.fi` | bit output of the compressor in `std.deflate` |
| `flate_matcher.fi` | match search of the compressor (hash chains) |

Callers: `std.deflate` (whole buffer; zlib and gzip framing), `compress.gzip`
(streaming). `std.deflate` must stay translatable by firnc1, so nothing here may
import `compress.common` or use vector intrinsics.

Tests: `tests/1611`, `tests/2185`, `tests/7260`, `tests/8474` (matcher at the page end); `tools/compress/flate_diff.py`
(differential against zlib, part of `tools/compress/run.sh`), `tools/compress/fuzz.py`.
