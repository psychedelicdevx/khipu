#include <dirent.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <sys/attr.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

#define GATED(name) __attribute__((used, section("__DATA,__interpose"))) static struct { const void *ours, *theirs; } _##name = { (const void *)gated_##name, (const void *)name }

static struct { atomic_int calls, stop_at, state; } *gate;

__attribute__((constructor)) static void look(void) {
    const char *path = getenv("GATE");
    if (!path) return;
    int fd = open(path, O_RDWR);
    if (fd < 0) return;
    void *at = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    close(fd);
    if (at != MAP_FAILED) gate = at;
}

static void pass(void) {
    if (!gate) return;
    int stop_at = atomic_load(&gate->stop_at);
    if (atomic_fetch_add(&gate->calls, 1) + 1 != stop_at) return;
    atomic_store(&gate->state, 1);
    while (atomic_load(&gate->state) == 1) usleep(20);
}

static int gated_open(const char *path, int flags, ...) { va_list a; va_start(a, flags); int mode = va_arg(a, int); va_end(a); pass(); return open(path, flags, mode); }
static int gated_lstat(const char *path, struct stat *to) { pass(); return lstat(path, to); }
static int gated_stat(const char *path, struct stat *to) { pass(); return stat(path, to); }
static int gated_fstat(int fd, struct stat *to) { pass(); return fstat(fd, to); }
static ssize_t gated_read(int fd, void *to, size_t size) { pass(); return read(fd, to, size); }
static ssize_t gated_write(int fd, const void *from, size_t size) { pass(); return write(fd, from, size); }
static ssize_t gated_readlink(const char *path, char *to, size_t size) { pass(); return readlink(path, to, size); }
static int gated_getattrlist(const char *path, void *list, void *to, size_t size, unsigned int options) { pass(); return getattrlist(path, list, to, size, options); }
static int gated_fcntl(int fd, int what, ...) { va_list a; va_start(a, what); void *to = va_arg(a, void *); va_end(a); if (what == F_GETPATH) pass(); return fcntl(fd, what, to); }
static int gated_unlink(const char *path) { pass(); return unlink(path); }

GATED(open); GATED(lstat); GATED(stat); GATED(fstat); GATED(read); GATED(write);
GATED(readlink); GATED(getattrlist); GATED(fcntl); GATED(unlink);
