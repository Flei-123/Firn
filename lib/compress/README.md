# compress

Compression formats and checksums in Firn. Callers: `std.deflate`, `std.gzip`-style users,
`compress.auto`, and the libraries that read archives, PNG, PDF or HTTP bodies.

- `crc32_slice.fi` CRC-32 (tables); long input goes to `crc32_clmul.fi` (carry-less multiply).
- `adler32.fi` Adler-32, 32 octets a step with SSSE3/NEON, else in general registers.
- `flate/` parts of DEFLATE (own README); the other files are one format each.

Tests: `tests/7993_checksums.fi` (both paths against a bitwise reference), speed:
`python3 bench/libs/run.py --lib zlib`.
