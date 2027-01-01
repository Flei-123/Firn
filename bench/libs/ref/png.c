/* libpng: decode to straight RGBA. check = CRC-32 of the pixels. */
#include <libdeflate.h>
#include <png.h>
#include "harness.h"

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    size_t n, size = 0;
    uint8_t *p = load(argv[2], &n);
    uint8_t *pixels = NULL;
    uint64_t best;
    MEASURE(atoi(argv[3]), best, {
        png_image im;
        memset(&im, 0, sizeof im);
        im.version = PNG_IMAGE_VERSION;
        if (!png_image_begin_read_from_memory(&im, p, n)) exit(1);
        im.format = PNG_FORMAT_RGBA;
        size = PNG_IMAGE_SIZE(im);
        pixels = (uint8_t *)realloc(pixels, size);
        if (!png_image_finish_read(&im, NULL, pixels, 0, NULL)) exit(1);
    });
    if (argc > 4) dump(argv[4], pixels, size);
    report(libdeflate_crc32(0, pixels, size), best);
    return 0;
}
