#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e6 + t.tv_nsec / 1e3;
}

static double used(int who) {
    struct rusage u;
    getrusage(who, &u);
    return (u.ru_utime.tv_sec + u.ru_stime.tv_sec) * 1e6 + u.ru_utime.tv_usec + u.ru_stime.tv_usec;
}

static void all(int fd, char *at, size_t n, int out) {
    while (n) {
        ssize_t done = out ? write(fd, at, n) : read(fd, at, n);
        if (done <= 0) exit(1);
        at += done;
        n -= done;
    }
}

int main(void) {
    size_t sizes[] = {16, 1500, 4000};
    for (int s = 0; s < 3; s++) {
        size_t size = sizes[s];
        for (int batch = 1; batch <= 64; batch *= 8) {
            for (int answer = batch == 1; answer >= 0; answer--) {
                int fds[2];
                socketpair(AF_UNIX, SOCK_STREAM, 0, fds);
                int turns = 40000 / batch;
                char *buffer = calloc(batch, size);
                double cpu = used(RUSAGE_SELF) + used(RUSAGE_CHILDREN), start = now();
                pid_t child = fork();
                if (!child) {
                    for (int i = 0; i < turns; i++) {
                        all(fds[1], buffer, size * batch, 0);
                        if (answer) all(fds[1], buffer, 16, 1);
                    }
                    _exit(0);
                }
                for (int i = 0; i < turns; i++) {
                    all(fds[0], buffer, size * batch, 1);
                    if (answer) all(fds[0], buffer, 16, 0);
                }
                waitpid(child, 0, 0);
                double messages = (double)turns * batch;
                printf("%5zu bytes, %2d at a time, %s: %.2f us a message, %.2f us of processor\n", size, batch,
                       answer ? "answered" : "one way ", (now() - start) / messages,
                       (used(RUSAGE_SELF) + used(RUSAGE_CHILDREN) - cpu) / messages);
                close(fds[0]);
                close(fds[1]);
                free(buffer);
            }
        }
    }
}
