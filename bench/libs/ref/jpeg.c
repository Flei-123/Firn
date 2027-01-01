/* libjpeg-turbo: decode to RGBA and encode (quality 90, 4:2:0); ops as in firn/jpeg.fi. */
#include <libdeflate.h>
#include "harness.h"
#include <jpeglib.h>

static uint8_t *decode(const uint8_t *p, size_t n, size_t *size) {
    struct jpeg_decompress_struct d;
    struct jpeg_error_mgr err;
    d.err = jpeg_std_error(&err);
    jpeg_create_decompress(&d);
    jpeg_mem_src(&d, p, n);
    jpeg_read_header(&d, TRUE);
    d.out_color_space = JCS_EXT_RGBA;
    jpeg_start_decompress(&d);
    size_t stride = (size_t)d.output_width * 4;
    *size = stride * d.output_height;
    uint8_t *px = (uint8_t *)malloc(*size);
    while (d.output_scanline < d.output_height) {
        JSAMPROW row = px + stride * d.output_scanline;
        jpeg_read_scanlines(&d, &row, 1);
    }
    jpeg_finish_decompress(&d);
    jpeg_destroy_decompress(&d);
    return px;
}

static unsigned long encode(const uint8_t *px, int w, int h, unsigned char **out) {
    struct jpeg_compress_struct c;
    struct jpeg_error_mgr err;
    unsigned long n = 0;
    c.err = jpeg_std_error(&err);
    jpeg_create_compress(&c);
    jpeg_mem_dest(&c, out, &n);
    c.image_width = w;
    c.image_height = h;
    c.input_components = 4;
    c.in_color_space = JCS_EXT_RGBA;
    jpeg_set_defaults(&c);
    jpeg_set_quality(&c, 90, TRUE);
    jpeg_start_compress(&c, TRUE);
    while (c.next_scanline < c.image_height) {
        JSAMPROW row = (JSAMPROW)(px + (size_t)c.next_scanline * w * 4);
        jpeg_write_scanlines(&c, &row, 1);
    }
    jpeg_finish_compress(&c);
    jpeg_destroy_compress(&c);
    return n;
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    size_t n, size = 0;
    uint8_t *p = load(argv[2], &n);
    int reps = atoi(argv[3]);
    uint64_t best;
    if (!strcmp(argv[1], "encode")) {
        unsigned char *out = NULL;
        unsigned long len = 0;
        MEASURE(reps, best, { free(out); out = NULL; len = encode(p, atoi(argv[4]), atoi(argv[5]), &out); });
        if (argc > 6) dump(argv[6], out, len);
        report(len, best);
        return 0;
    }
    uint8_t *px = NULL;
    MEASURE(reps, best, { free(px); px = decode(p, n, &size); });
    if (argc > 4) dump(argv[4], px, size);
    report(libdeflate_crc32(0, px, size), best);
    return 0;
}
