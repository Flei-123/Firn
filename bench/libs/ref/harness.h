/* Timing loop of the reference benchmarks, same protocol as firn/harness.fi. */
#ifndef BENCH_HARNESS_H
#define BENCH_HARNESS_H
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t cpu_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &ts);
    return (uint64_t)ts.tv_sec * 1000000000u + (uint64_t)ts.tv_nsec;
}

/* Padded by 64 zero octets because simdjson reads past the end. */
static uint8_t *load(const char *path, size_t *n) {
    FILE *f = fopen(path, "rb");
    if (!f) { perror(path); exit(2); }
    fseek(f, 0, SEEK_END);
    *n = (size_t)ftell(f);
    rewind(f);
    uint8_t *p = (uint8_t *)calloc(*n + 64, 1);
    if (!p || fread(p, 1, *n, f) != *n) exit(2);
    fclose(f);
    return p;
}

static void dump(const char *path, const void *p, size_t n) {
    FILE *f = fopen(path, "wb");
    if (!f || fwrite(p, 1, n, f) != n) exit(2);
    fclose(f);
}

#define MEASURE(reps, best, stmt)                  \
    do {                                           \
        best = UINT64_MAX;                         \
        for (int rep_ = 0; rep_ < (reps); rep_++) { \
            uint64_t t0_ = cpu_ns();               \
            stmt;                                  \
            uint64_t t1_ = cpu_ns();               \
            if (t1_ - t0_ < best) best = t1_ - t0_; \
        }                                          \
    } while (0)

static void report(uint64_t check, uint64_t best) {
    printf("%llu %llu\n", (unsigned long long)check, (unsigned long long)best);
}
#endif
