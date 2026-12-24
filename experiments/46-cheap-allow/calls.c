#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <sys/attr.h>
#include <sys/stat.h>
#include <unistd.h>

#define SEEN(name, real) __attribute__((used, section("__DATA,__interpose"))) static struct { const void *ours, *theirs; } _##name = { (const void *)seen_##name, (const void *)real }

static void say(const char *what, const char *path) {
    char line[1400];
    int size = snprintf(line, sizeof line, "%-12s %s\n", what, path ? path : "");
    write(2, line, size);
}

static int seen_open(const char *path, int flags, ...) { va_list a; va_start(a, flags); int mode = va_arg(a, int); va_end(a); say("open", path); return open(path, flags, mode); }
static int seen_close(int fd) { say("close", 0); return close(fd); }
static int seen_lstat(const char *path, struct stat *to) { say("lstat", path); return lstat(path, to); }
static int seen_stat(const char *path, struct stat *to) { say("stat", path); return stat(path, to); }
static int seen_fstat(int fd, struct stat *to) { say("fstat", 0); return fstat(fd, to); }
static ssize_t seen_read(int fd, void *to, size_t size) { say("read", 0); return read(fd, to, size); }
static ssize_t seen_readlink(const char *path, char *to, size_t size) { say("readlink", path); return readlink(path, to, size); }
static int seen_getattrlist(const char *path, void *list, void *to, size_t size, unsigned int options) { say("getattrlist", path); return getattrlist(path, list, to, size, options); }
static int seen_fcntl(int fd, int what, ...) { va_list a; va_start(a, what); void *to = va_arg(a, void *); va_end(a); say(what == F_GETPATH ? "F_GETPATH" : "fcntl", 0); return fcntl(fd, what, to); }

SEEN(open, open); SEEN(close, close); SEEN(lstat, lstat); SEEN(stat, stat); SEEN(fstat, fstat);
SEEN(read, read); SEEN(readlink, readlink); SEEN(getattrlist, getattrlist); SEEN(fcntl, fcntl);
