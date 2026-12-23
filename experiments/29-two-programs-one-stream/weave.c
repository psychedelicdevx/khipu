#include <assert.h>
#include <libproc.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

#define INLINE static inline __attribute__((always_inline))
#define CORES 4
#define RUNS 11

typedef enum { DOT, SCALE_ADD, LOOP, REMAINDER, MANDELBROT } Kind;

typedef struct {
    double *x, *y;
    double x_len, y_len, total, i, limit, outer;
    double cx, cy, a, b, shift, from;
    int64_t at, end, turns, rounds;
    int failed;
} Loop;

__attribute__((preserve_all, noinline)) static double slow_remainder(double a, double b) { return fmod(a, b); }

INLINE bool small_whole(double v) { return (v == trunc(v)) & (fabs(v) < 0x1p53); }

INLINE double remainder_of(double a, double b) {
    if ((int)small_whole(a) & (int)small_whole(b) & (int)(b != 0.0))
        return copysign((double)((int64_t)a % (int64_t)b), a);
    return slow_remainder(a, b);
}

INLINE bool inside(double index, double len) { return (index == trunc(index)) & (index >= 0.0) & (index < len); }

INLINE void begin(Kind kind, Loop *l, int64_t round) {
    l->at = 0;
    l->end = l->turns;
    l->outer = l->from + (double)round;
    if (kind == LOOP) l->limit = (double)((round + 1) * l->turns);
    if (kind == MANDELBROT) {
        int64_t side = l->turns;
        l->cx = (double)(round % side) * 3.0 / (double)side - 2.0 + l->shift;
        l->cy = (double)(round / side) * 2.0 / (double)side - 1.0;
        l->a = l->b = l->i = 0;
    }
}

INLINE bool more(Kind kind, Loop *l, int step) {
    if (kind == LOOP) return l->i < l->limit;
    if (kind == MANDELBROT) return l->i < 50 && l->a * l->a + l->b * l->b <= 4;
    return l->at + step - 1 < l->end;
}

INLINE bool turn(Kind kind, bool checked, Loop *l) {
    if (kind == LOOP) {
        l->total = l->total + l->i;
        l->i = l->i + 1;
        return true;
    }
    if (kind == MANDELBROT) {
        double t = l->a * l->a - l->b * l->b + l->cx;
        l->b = 2 * l->a * l->b + l->cy;
        l->a = t;
        l->i = l->i + 1;
        return true;
    }
    double index = (double)l->at;
    int64_t at = l->at;
    if (kind == REMAINDER) {
        l->total = l->total + remainder_of(l->outer * index, 7);
    } else {
        if (checked) {
            if (!inside(index, l->x_len)) return false;
            if (!inside(index, l->y_len)) return false;
            at = (int64_t)index;
        }
        if (kind == DOT) l->total = l->total + l->x[at] * l->y[at];
        if (kind == SCALE_ADD) l->y[at] = l->y[at] + 3 * l->x[at];
    }
    l->at++;
    return true;
}

INLINE void finish(Kind kind, Loop *l) {
    if (kind == MANDELBROT && l->i == 50) l->total = l->total + 1;
}

INLINE void rest(Kind kind, bool checked, Loop *l) {
    while (!l->failed && more(kind, l, 1))
        if (!turn(kind, checked, l)) l->failed = 1;
}

INLINE void rounds(Kind kind, bool checked, Loop *l, int64_t round) {
    for (; round < l->rounds && !l->failed; round++) {
        begin(kind, l, round);
        rest(kind, checked, l);
        finish(kind, l);
    }
}

INLINE void alone(Kind kind, bool checked, Loop *out) {
    Loop l = *out;
    rounds(kind, checked, &l, 0);
    *out = l;
}

INLINE void woven(Kind first, Kind second, int step, bool checked, Loop *a_out, Loop *b_out) {
    Loop a = *a_out, b = *b_out;
    int64_t round = 0;
    for (; round < a.rounds && round < b.rounds && !a.failed && !b.failed; round++) {
        begin(first, &a, round);
        begin(second, &b, round);
        while (more(first, &a, 1) && more(second, &b, step)) {
            if (!turn(first, checked, &a)) { a.failed = 1; break; }
            if (!turn(second, checked, &b)) { b.failed = 1; break; }
            if (step == 2 && !turn(second, checked, &b)) { b.failed = 1; break; }
        }
        rest(first, checked, &a);
        rest(second, checked, &b);
        finish(first, &a);
        finish(second, &b);
    }
    rounds(first, checked, &a, round);
    rounds(second, checked, &b, round);
    *a_out = a;
    *b_out = b;
}

#define ALONE(name, kind, checked) __attribute__((noinline)) static void name(Loop *a) { alone(kind, checked, a); }
#define WOVEN(name, first, second, step, checked) \
    __attribute__((noinline)) static void name(Loop *a, Loop *b) { woven(first, second, step, checked, a, b); }

ALONE(dot_once, DOT, false)
ALONE(dot_each, DOT, true)
ALONE(scale_add_once, SCALE_ADD, false)
ALONE(scale_add_each, SCALE_ADD, true)
ALONE(loop_alone, LOOP, false)
ALONE(remainder_alone, REMAINDER, false)
ALONE(mandelbrot_alone, MANDELBROT, false)
WOVEN(dot_dot_once, DOT, DOT, 1, false)
WOVEN(dot_dot_each, DOT, DOT, 1, true)
WOVEN(dot_scale_once, DOT, SCALE_ADD, 1, false)
WOVEN(dot_scale_each, DOT, SCALE_ADD, 1, true)
WOVEN(dot_scale2_once, DOT, SCALE_ADD, 2, false)
WOVEN(dot_scale2_each, DOT, SCALE_ADD, 2, true)
WOVEN(scale_scale_once, SCALE_ADD, SCALE_ADD, 1, false)
WOVEN(scale_scale_each, SCALE_ADD, SCALE_ADD, 1, true)
WOVEN(loop_remainder, LOOP, REMAINDER, 1, false)
WOVEN(remainder_remainder, REMAINDER, REMAINDER, 1, false)
WOVEN(mandelbrot_mandelbrot, MANDELBROT, MANDELBROT, 1, false)

#define SUMS(count) \
    __attribute__((noinline)) static void dot_sums_##count(Loop *l) { \
        const double *x = l->x, *y = l->y; \
        for (int64_t round = 0; round < l->rounds; round++) { \
            double sum[count] = {0}; \
            int64_t i = 0; \
            for (; i + count <= l->turns; i += count) { \
                _Pragma("clang loop unroll(full)") for (int k = 0; k < count; k++) \
                    sum[k] = sum[k] + x[i + k] * y[i + k]; \
            } \
            for (; i < l->turns; i++) sum[0] = sum[0] + x[i] * y[i]; \
            for (int k = 0; k < count; k++) l->total = l->total + sum[k]; \
        } \
    }
SUMS(2)
SUMS(4)
SUMS(8)

typedef struct {
    const char *name;
    Kind first, second;
    void (*a)(Loop *), (*b)(Loop *);
    void (*both)(Loop *, Loop *);
    int64_t turns_a, turns_b, rounds;
} Pair;

static const Pair PAIRS[] = {
    {"1 dot+dot", DOT, DOT, dot_once, dot_once, dot_dot_once, 2000, 2000, 10000},
    {"2 dot+scale_add", DOT, SCALE_ADD, dot_once, scale_add_once, dot_scale_once, 2000, 2000, 10000},
    {"3 dot+2 scale_add", DOT, SCALE_ADD, dot_once, scale_add_once, dot_scale2_once, 1000, 2000, 15000},
    {"4 loop+nested_loops", LOOP, REMAINDER, loop_alone, remainder_alone, loop_remainder, 2000, 2000, 5000},
    {"5 nested+nested", REMAINDER, REMAINDER, remainder_alone, remainder_alone, remainder_remainder, 2000, 2000, 5000},
    {"6 scale_add+scale_add", SCALE_ADD, SCALE_ADD, scale_add_once, scale_add_once, scale_scale_once, 2000, 2000, 20000},
    {"7 mandelbrot+mandelbrot", MANDELBROT, MANDELBROT, mandelbrot_alone, mandelbrot_alone, mandelbrot_mandelbrot, 750, 750, 562500},
    {"1 dot+dot, each turn", DOT, DOT, dot_each, dot_each, dot_dot_each, 2000, 2000, 10000},
    {"2 dot+scale_add, each turn", DOT, SCALE_ADD, dot_each, scale_add_each, dot_scale_each, 2000, 2000, 10000},
    {"3 dot+2 scale_add, each turn", DOT, SCALE_ADD, dot_each, scale_add_each, dot_scale2_each, 1000, 2000, 10000},
    {"6 scale_add+scale_add, each turn", SCALE_ADD, SCALE_ADD, scale_add_each, scale_add_each, scale_scale_each, 2000, 2000, 10000},
    {"1 dot+dot, half as long", DOT, DOT, dot_once, dot_once, dot_dot_once, 2000, 1000, 10000},
    {"1 dot+dot, a tenth as long", DOT, DOT, dot_once, dot_once, dot_dot_once, 2000, 200, 10000},
    {"1 dot+dot, 2,000,000 items", DOT, DOT, dot_once, dot_once, dot_dot_once, 2000000, 2000000, 10},
    {"2 dot+scale_add, 2,000,000 items", DOT, SCALE_ADD, dot_once, scale_add_once, dot_scale_once, 2000000, 2000000, 10},
};
enum { PAIR_COUNT = sizeof PAIRS / sizeof *PAIRS };

typedef struct { double ms, instructions, cycles, performance; } Sample;

static Sample now(void) {
    struct rusage_info_v6 info;
    assert(proc_pid_rusage(getpid(), RUSAGE_INFO_V6, (rusage_info_t *)&info) == 0);
    return (Sample){(double)clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6, (double)info.ri_instructions,
                    (double)info.ri_cycles, (double)info.ri_pcycles};
}

static Sample since(Sample from) {
    Sample to = now();
    return (Sample){to.ms - from.ms, to.instructions - from.instructions, to.cycles - from.cycles,
                    to.performance - from.performance};
}

static void reset(Loop *l, int seed) {
    Loop fresh = {.x = l->x, .y = l->y, .x_len = l->x_len, .y_len = l->y_len, .turns = l->turns,
                  .rounds = l->rounds, .shift = seed * 0.13, .from = seed * 1000};
    *l = fresh;
    if (l->x)
        for (int64_t i = 0; i < l->turns; i++) {
            l->x[i] = (double)(i % 10) * 0.1 + seed;
            l->y[i] = (double)(i % 7) * 0.3;
        }
}

static Loop make(Kind kind, int64_t turns, int64_t rounds, int seed) {
    Loop l = {.turns = turns, .rounds = rounds, .x_len = (double)turns, .y_len = (double)turns};
    if (kind == DOT || kind == SCALE_ADD) {
        l.x = malloc((size_t)turns * sizeof(double));
        l.y = malloc((size_t)turns * sizeof(double));
    }
    reset(&l, seed);
    return l;
}

static void drop(Loop *l) { free(l->x); free(l->y); }

static uint64_t digest(const Loop *l) {
    uint64_t hash, bits;
    memcpy(&hash, &l->total, 8);
    hash += (uint64_t)l->failed;
    if (l->y)
        for (int64_t i = 0; i < l->turns; i++) {
            memcpy(&bits, &l->y[i], 8);
            hash = hash * 1099511628211u + bits;
        }
    return hash;
}

static int by_ms(const void *a, const void *b) {
    double x = ((const Sample *)a)->ms, y = ((const Sample *)b)->ms;
    return (x > y) - (x < y);
}

static double show(const char *name, Sample *samples, double turns) {
    qsort(samples, RUNS, sizeof(Sample), by_ms);
    Sample m = samples[RUNS / 2];
    printf("    %-14s %8.2f ms (%.2f-%.2f)  %6.2f instructions a turn  %5.2f cycles a turn  %5.2f a cycle  %3.0f%% on P\n", name,
           m.ms, samples[0].ms, samples[RUNS - 1].ms, m.instructions / turns, m.cycles / turns,
           m.instructions / m.cycles, 100 * m.performance / m.cycles);
    return m.ms;
}

static double turns_of(const Pair *p) { return (double)(p->first == MANDELBROT ? p->rounds : p->turns_a * p->rounds); }

static void one_core(const Pair *p) {
    Loop a = make(p->first, p->turns_a, p->rounds, 1), b = make(p->second, p->turns_b, p->rounds, 2);
    Sample samples[4][RUNS];
    uint64_t expected[2] = {0};
    for (int run = -1; run < RUNS; run++)
        for (int way = 0; way < 4; way++) {
            reset(&a, 1);
            reset(&b, 2);
            Sample from = now();
            if (way == 0) p->a(&a);
            if (way == 1) p->b(&b);
            if (way == 2) { p->a(&a); p->b(&b); }
            if (way == 3) p->both(&a, &b);
            if (run >= 0) samples[way][run] = since(from);
            if (way == 2) { expected[0] = digest(&a); expected[1] = digest(&b); }
            if (way == 3) assert(expected[0] == digest(&a) && expected[1] == digest(&b));
        }
    double turns = turns_of(p);
    printf("%s\n", p->name);
    show("A", samples[0], turns);
    show("B", samples[1], turns);
    double after = show("A then B", samples[2], turns), both = show("woven", samples[3], turns);
    printf("    gain %.2fx\n", after / both);
    fflush(stdout);
    drop(&a);
    drop(&b);
}

static void several_sums(void) {
    void (*ways[])(Loop *) = {dot_once, dot_sums_2, dot_sums_4, dot_sums_8};
    const char *names[] = {"1 sum", "2 sums", "4 sums", "8 sums"};
    Sample samples[4][RUNS];
    double totals[4], first = 0;
    Loop l = make(DOT, 2000, 20000, 1);
    for (int run = 0; run < RUNS; run++)
        for (int way = 0; way < 4; way++) {
            reset(&l, 1);
            Sample from = now();
            ways[way](&l);
            samples[way][run] = since(from);
            totals[way] = l.total;
        }
    printf("dot with several sums\n");
    for (int way = 0; way < 4; way++) {
        double ms = show(names[way], samples[way], 2000.0 * 20000);
        if (way == 0) first = ms;
        printf("    gain %.2fx, total %.17g\n", first / ms, totals[way]);
    }
    drop(&l);
}

typedef struct {
    const Pair *pair;
    int way, thread;
    atomic_int *ready, *go;
    double ended;
} Work;

static void *worker(void *argument) {
    Work *w = argument;
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    const Pair *p = w->pair;
    Loop a = make(p->first, p->turns_a, p->rounds, 1), b = make(p->second, p->turns_b, p->rounds, 2);
    atomic_fetch_add(w->ready, 1);
    while (!atomic_load(w->go)) {}
    if (w->way == 0) { p->a(&a); p->b(&b); }
    if (w->way == 1) p->both(&a, &b);
    if (w->way == 2 && w->thread == 0) p->a(&a);
    if (w->way == 2 && w->thread == 1) p->b(&b);
    w->ended = now().ms;
    drop(&a);
    drop(&b);
    return NULL;
}

static Sample together(const Pair *p, int way, int threads) {
    pthread_t ids[CORES];
    Work work[CORES];
    atomic_int ready = 0, go = 0;
    for (int t = 0; t < threads; t++) {
        work[t] = (Work){p, way, t, &ready, &go, 0};
        pthread_create(&ids[t], NULL, worker, &work[t]);
    }
    while (atomic_load(&ready) < threads) {}
    Sample from = now();
    atomic_store(&go, 1);
    double last = 0;
    for (int t = 0; t < threads; t++) {
        pthread_join(ids[t], NULL);
        last = fmax(last, work[t].ended);
    }
    Sample took = since(from);
    took.ms = last - from.ms;
    return took;
}

static void many_cores(const Pair *p) {
    Sample samples[5][RUNS];
    int ways[] = {0, 1, 2, 0, 1}, threads[] = {1, 1, 2, CORES, CORES};
    const char *names[] = {"1 core, A, B", "1 core, woven", "2 cores, A | B", "4 cores, A, B", "4 cores, woven"};
    for (int run = 0; run < RUNS; run++)
        for (int way = 0; way < 5; way++) samples[way][run] = together(p, ways[way], threads[way]);
    double turns = turns_of(p), ms[5];
    printf("%s\n", p->name);
    for (int way = 0; way < 5; way++) ms[way] = show(names[way], samples[way], turns * threads[way]);
    printf("    one core woven %.2fx, two cores %.2fx, four cores woven %.2fx\n", ms[0] / ms[1], ms[0] / ms[2], ms[3] / ms[4]);
    fflush(stdout);
}

static void check(void) {
    for (int at = 0; at < PAIR_COUNT; at++) {
        const Pair *p = &PAIRS[at];
        bool each = strstr(p->name, "each turn") != NULL;
        for (int64_t n = 0; n < 9; n++)
            for (int64_t m = 0; m < 9; m++)
                for (int fail = 0; fail < (each ? 3 : 1); fail++) {
                    Loop a = make(p->first, n, 3, 1), b = make(p->second, m, 3, 2);
                    if (fail == 1) a.y_len = (double)n - 2;
                    if (fail == 2) b.x_len = (double)m - 2;
                    if (p->first == MANDELBROT) { a.rounds = n * n; b.rounds = m * m; }
                    p->a(&a);
                    p->b(&b);
                    uint64_t first = digest(&a), second = digest(&b);
                    reset(&a, 1);
                    reset(&b, 2);
                    p->both(&a, &b);
                    assert(first == digest(&a) && second == digest(&b));
                    drop(&a);
                    drop(&b);
                }
    }
}

int main(int argc, char **argv) {
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    check();
    if (argc < 2) return 0;
    if (!strcmp(argv[1], "pairs")) for (int at = 0; at < PAIR_COUNT; at++) one_core(&PAIRS[at]);
    if (!strcmp(argv[1], "sums")) several_sums();
    if (!strcmp(argv[1], "cores")) for (int at = 0; at < 7; at++) many_cores(&PAIRS[at]);
}
