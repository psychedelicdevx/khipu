#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

enum { TASKS = 100000, TURNS = 1000, MODULUS = 1000003, LANES = 32 };

#define RUN(name, type) \
    static long name(void) { \
        long sum = 0; \
        for (int first = 0; first < TASKS; first += LANES) { \
            type seed[LANES], product[LANES] = {0}, total[LANES] = {0}; \
            for (int lane = 0; lane < LANES; lane++) seed[lane] = first + lane + 1; \
            for (int i = 0; i < TURNS; i++) \
                for (int lane = 0; lane < LANES; lane++) { \
                    type next = total[lane] + product[lane]; \
                    total[lane] = next >= MODULUS ? next - MODULUS : next; \
                    next = product[lane] + seed[lane]; \
                    product[lane] = next >= MODULUS ? next - MODULUS : next; \
                } \
            for (int lane = 0; lane < LANES; lane++) sum += total[lane]; \
        } \
        return sum; \
    }

RUN(whole, uint32_t)
RUN(real, double)

static long plain(void) {
    long sum = 0;
    for (int first = 0; first < TASKS; first += LANES) {
        double seed[LANES], total[LANES] = {0};
        for (int lane = 0; lane < LANES; lane++) seed[lane] = first + lane + 1;
        for (int i = 0; i < TURNS; i++)
            for (int lane = 0; lane < LANES; lane++) {
                double next = total[lane] + i * seed[lane];
                total[lane] = next - __builtin_floor(next / MODULUS) * MODULUS;
            }
        for (int lane = 0; lane < LANES; lane++) sum += total[lane];
    }
    return sum;
}

int main(int count, char **arguments) {
    int runs = atoi(arguments[2]);
    long sum = 0;
    for (int run = 0; run < runs; run++) sum += arguments[1][0] == 'w' ? whole() : arguments[1][0] == 'r' ? real() : plain();
    printf("%ld\n", sum / runs);
}
