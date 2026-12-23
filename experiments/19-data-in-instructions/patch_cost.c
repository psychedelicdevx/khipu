#include <libkern/OSCacheControl.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>

typedef double (*Kernel)(uint64_t turns, void *place);
enum { REGISTER, ONE_LOAD, TWO_LOADS, IMMEDIATE, LITERAL, SHAPES };
static const char *NAMES[] = {"register", "one load", "two loads (as Khipu)", "immediate", "literal pool"};
static uint32_t *code[SHAPES];
static uint32_t *patch_at[SHAPES];

static double now(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }

static void immediate(uint32_t *at, double value) {
    uint64_t bits;
    memcpy(&bits, &value, 8);
    for (uint32_t part = 0; part < 4; part++)
        at[part] = (part ? 0xF2800000u : 0xD2800000u) | part << 21 | (uint32_t)(bits >> 16 * part & 0xFFFF) << 5 | 9;
}

static void build(int shape, uint32_t *at) {
    code[shape] = at;
    uint32_t *p = at;
    *p++ = 0x2F00E400;
    if (shape == REGISTER) *p++ = 0xFD400021;
    uint32_t *top = p;
    if (shape == ONE_LOAD) *p++ = 0xFD400021;
    if (shape == TWO_LOADS) { *p++ = 0xF940002A; *p++ = 0xFD400141; }
    if (shape == IMMEDIATE) { patch_at[shape] = p; immediate(p, 1.1); p += 4; *p++ = 0x9E670121; }
    uint32_t *literal = p;
    if (shape == LITERAL) *p++ = 0;
    *p++ = 0x1E612800;
    *p++ = 0xF1000400;
    *p = 0x54000001u | ((uint32_t)(top - p) & 0x7FFFF) << 5;
    p++;
    *p++ = 0xD65F03C0;
    if (shape == LITERAL) {
        if ((p - at) % 2) p++;
        double value = 1.1;
        memcpy(p, &value, 8);
        *literal = 0x5C000001u | (uint32_t)(p - literal) << 5;
        patch_at[shape] = p;
    }
}

static void patch(int shape, double value, int flush) {
    pthread_jit_write_protect_np(0);
    if (shape == IMMEDIATE) immediate(patch_at[shape], value);
    else memcpy(patch_at[shape], &value, 8);
    pthread_jit_write_protect_np(1);
    if (flush) sys_icache_invalidate(patch_at[shape], 16);
}

static int ascending(const void *a, const void *b) {
    double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

#define MEDIAN(label, count, body) do { \
    double times[11]; \
    for (int run = 0; run < 11; run++) { double from = now(); body; times[run] = (now() - from) / (count); } \
    qsort(times, 11, sizeof *times, ascending); \
    printf("%-46s %9.3f ns  (%.3f to %.3f)\n", label, times[5], times[0], times[10]); \
} while (0)

int main(void) {
    char *page = mmap(NULL, 65536, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANON | MAP_JIT, -1, 0);
    if (page == MAP_FAILED) { perror("mmap"); return 1; }
    pthread_jit_write_protect_np(0);
    for (int shape = 0; shape < SHAPES; shape++) build(shape, (uint32_t *)(page + 256 * shape));
    pthread_jit_write_protect_np(1);
    sys_icache_invalidate(page, 65536);

    volatile double global = 1.1;
    double *pointer = (double *)&global;
    void *place[SHAPES] = {pointer, pointer, &pointer, NULL, NULL};
    const uint64_t TURNS = 20000000;
    const int WRITES = 100000;
    double seen = 0, wanted = ((Kernel)code[REGISTER])(1000, pointer);
    for (int shape = 0; shape < SHAPES; shape++)
        if (((Kernel)code[shape])(1000, place[shape]) != wanted) { puts("a kernel is wrong"); return 1; }

    puts("read-heavy: one read of the global and one addition a turn");
    for (int shape = 0; shape < SHAPES; shape++)
        MEDIAN(NAMES[shape], TURNS, seen += ((Kernel)code[shape])(TURNS, place[shape]));

    puts("\none write, with no read after it");
    MEDIAN("store to memory", WRITES, for (int i = 0; i < WRITES; i++) global = i);
    MEDIAN("write protection off and on", WRITES, for (int i = 0; i < WRITES; i++) { pthread_jit_write_protect_np(0); pthread_jit_write_protect_np(1); });
    MEDIAN("instruction cache flush, 16 bytes", WRITES, for (int i = 0; i < WRITES; i++) sys_icache_invalidate(patch_at[IMMEDIATE], 16));
    MEDIAN("patch an immediate, all of it", WRITES, for (int i = 0; i < WRITES; i++) patch(IMMEDIATE, i, 1));
    MEDIAN("patch a literal, no flush", WRITES, for (int i = 0; i < WRITES; i++) patch(LITERAL, i, 0));

    puts("\nwrite-heavy: one write, then one read through a call");
    double sums[3] = {0};
    MEDIAN("memory, two loads", WRITES, sums[0] = 0; for (int i = 0; i < WRITES; i++) { global = i; sums[0] += ((Kernel)code[TWO_LOADS])(1, &pointer); });
    MEDIAN("patched immediate", WRITES, sums[1] = 0; for (int i = 0; i < WRITES; i++) { patch(IMMEDIATE, i, 1); sums[1] += ((Kernel)code[IMMEDIATE])(1, NULL); });
    MEDIAN("patched literal", WRITES, sums[2] = 0; for (int i = 0; i < WRITES; i++) { patch(LITERAL, i, 0); sums[2] += ((Kernel)code[LITERAL])(1, NULL); });
    printf("\nsums after the writes: %.0f %.0f %.0f, all %s\n", sums[0], sums[1], sums[2], sums[0] == sums[1] && sums[1] == sums[2] ? "equal" : "DIFFERENT");
    return seen == 0 || sums[0] != sums[1] || sums[1] != sums[2];
}
