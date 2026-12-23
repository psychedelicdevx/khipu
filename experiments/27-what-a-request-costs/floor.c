#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <unistd.h>
static const char *ANSWER = "HTTP/1.1 200 OK\r\ncontent-type: text/plain; charset=utf-8\r\nx-request-id: 0123456789abcdef\r\ncontent-length: 5\r\nconnection: keep-alive\r\n\r\nhello";
static size_t LENGTH;
static void *blocking(void *arg) {
    int fd = (int)(long)arg; char buf[16384];
    while (recv(fd, buf, sizeof buf, 0) > 0) send(fd, ANSWER, LENGTH, 0);
    close(fd); return 0;
}
static void *loop(void *arg) {
    int kq = (int)(long)arg; char buf[16384]; struct kevent got[64];
    for (;;) {
        int n = kevent(kq, 0, 0, got, 64, 0);
        for (int i = 0; i < n; i++) {
            int fd = (int)got[i].ident;
            if (recv(fd, buf, sizeof buf, 0) <= 0) { close(fd); continue; }
            send(fd, ANSWER, LENGTH, 0);
        }
    }
}
int main(int argc, char **argv) {
    int loops = atoi(argv[1]), port = atoi(getenv("PORT")), on = 1, turn = 0, kq[64];
    LENGTH = strlen(ANSWER);
    int l = socket(AF_INET, SOCK_STREAM, 0);
    setsockopt(l, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on);
    struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    if (bind(l, (void *)&a, sizeof a) || listen(l, 128)) return 1;
    pthread_t t;
    for (int i = 0; i < loops; i++) { kq[i] = kqueue(); pthread_create(&t, 0, loop, (void *)(long)kq[i]); }
    for (;;) {
        int fd = accept(l, 0, 0);
        if (!loops) { pthread_create(&t, 0, blocking, (void *)(long)fd); continue; }
        struct kevent e; EV_SET(&e, fd, EVFILT_READ, EV_ADD, 0, 0, 0);
        kevent(kq[turn++ % loops], &e, 1, 0, 0, 0);
    }
}
