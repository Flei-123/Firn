/* libdeflate: zlib streams and checksums; ops as in firn/zlib.fi. */
#include <libdeflate.h>
#include "harness.h"

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    size_t n, got = 0;
    uint8_t *p = load(argv[2], &n);
    int reps = atoi(argv[3]);
    size_t cap = n * 20 + 1024;
    uint8_t *out = (uint8_t *)malloc(cap);
    uint64_t best, check = 0;
    const char *op = argv[1];
    if (!strcmp(op, "inflate")) {
        struct libdeflate_decompressor *d = libdeflate_alloc_decompressor();
        MEASURE(reps, best, { if (libdeflate_zlib_decompress(d, p, n, out, cap, &got)) exit(1); });
        check = libdeflate_crc32(0, out, got);
    } else if (!strncmp(op, "deflate", 7)) {
        struct libdeflate_compressor *c = libdeflate_alloc_compressor(atoi(op + 7));
        MEASURE(reps, best, { got = libdeflate_zlib_compress(c, p, n, out, cap); });
        check = got;
    } else if (!strcmp(op, "crc32")) {
        MEASURE(reps, best, { check = libdeflate_crc32(0, p, n); });
    } else {
        MEASURE(reps, best, { check = libdeflate_adler32(1, p, n); });
    }
    if (argc > 4) dump(argv[4], out, got);
    report(check, best);
    return 0;
}
