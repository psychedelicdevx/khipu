#include <stdio.h>

#define N 50

struct particle {
    long long x;
    long long y;
    long long vx;
    long long vy;
};

int main(void) {
    static struct particle particles[2000];
    for (long long i = 0; i < 2000; i++) {
        particles[i] = (struct particle){i % 1000, (i * 7) % 1000, i % 7 - 3, i % 5 - 2};
    }
    for (long long step = 0; step < N; step++) {
        for (int k = 0; k < 2000; k++) {
            struct particle *p = &particles[k];
            p->x = p->x + p->vx;
            p->y = p->y + p->vy;
            if (p->x < 0 || p->x > 1000) {
                p->vx = -p->vx;
            }
            if (p->y < 0 || p->y > 1000) {
                p->vy = -p->vy;
            }
        }
    }
    long long total = 0;
    for (int k = 0; k < 2000; k++) {
        total = total + particles[k].x + particles[k].y;
    }
    printf("%lld\n", total);
    return 0;
}
