#include <arpa/inet.h>
#include <fcntl.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern char **environ;

static double now(void) {
    return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000.0;
}

static int ready(int port) {
    struct sockaddr_in to = {.sin_family = AF_INET, .sin_port = htons(port)};
    to.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int s = socket(AF_INET, SOCK_STREAM, 0);
    int ok = connect(s, (struct sockaddr *)&to, sizeof to) == 0;
    close(s);
    return ok;
}

static int order(const void *a, const void *b) {
    double x = *(double *)a, y = *(double *)b;
    return (x > y) - (x < y);
}

int main(int argc, char **argv) {
    int port = atoi(argv[1]), runs = atoi(argv[2]), count = argc - 3;
    double *took = malloc(sizeof(double) * runs * count);
    posix_spawn_file_actions_t quiet;
    posix_spawn_file_actions_init(&quiet);
    posix_spawn_file_actions_addopen(&quiet, 1, "/dev/null", O_WRONLY, 0);
    posix_spawn_file_actions_addopen(&quiet, 2, "/dev/null", O_WRONLY, 0);
    for (int run = -2; run < runs; run++)
        for (int c = 0; c < count; c++) {
            char *words[16], line[1024];
            int n = 0;
            strlcpy(line, argv[3 + c], sizeof line);
            for (char *w = strtok(line, " "); w; w = strtok(NULL, " ")) words[n++] = w;
            words[n] = NULL;
            pid_t child;
            double from = now();
            if (posix_spawn(&child, words[0], &quiet, NULL, words, environ)) return 1;
            if (port) {
                while (!ready(port)) if (now() - from > 5e6) return 2;
            } else {
                int status = 0;
                waitpid(child, &status, 0);
                if (status) fprintf(stderr, "failed: %s\n", argv[3 + c]);
            }
            double took_now = now() - from;
            if (port) {
                kill(child, SIGKILL);
                waitpid(child, NULL, 0);
            }
            if (run >= 0) took[c * runs + run] = took_now;
        }
    for (int c = 0; c < count; c++) {
        qsort(took + c * runs, runs, sizeof(double), order);
        printf("%8.0f us  (%.0f to %.0f)  %s\n", took[c * runs + runs / 2], took[c * runs],
               took[c * runs + runs - 1], argv[3 + c]);
    }
}
