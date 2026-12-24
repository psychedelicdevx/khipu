#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <unistd.h>

static int file, together;
static long each;
static pthread_mutex_t gate = PTHREAD_MUTEX_INITIALIZER;
static char kept[1 << 16];
static size_t held;
static const size_t SIZE = 230;

static void *run(void *unused) {
    (void)unused;
    char line[230];
    memset(line, 'x', SIZE);
    line[SIZE - 1] = '\n';
    for (long i = 0; i < each; i++) {
        pthread_mutex_lock(&gate);
        memcpy(kept + held, line, SIZE);
        held += SIZE;
        if (together > 0 && held >= SIZE * together) {
            if (write(file, kept, held) < 0) exit(1);
            held = 0;
        } else if (together == 0) {
            held = 0;
        }
        pthread_mutex_unlock(&gate);
        for (volatile int turn = 0; turn < 20000; turn++) {}
    }
    return 0;
}

static double spent(void) {
    struct rusage used;
    getrusage(RUSAGE_SELF, &used);
    return 1e6 * (used.ru_utime.tv_sec + used.ru_stime.tv_sec) + used.ru_utime.tv_usec + used.ru_stime.tv_usec;
}

int main(int count, char **words) {
    if (count < 4) return 2;
    int threads = atoi(words[2]);
    together = atoi(words[3]);
    each = 100000 / threads;
    pthread_t all[64];
    file = open(words[1], O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (file < 0) return 1;
    double before = spent();
    for (int i = 0; i < threads; i++) pthread_create(&all[i], 0, run, 0);
    for (int i = 0; i < threads; i++) pthread_join(all[i], 0);
    printf("%.2f\n", (spent() - before) / (each * threads));
    return 0;
}
