#include <IOKit/IOKitLib.h>
#include <libproc.h>
#include <spawn.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/proc_info.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { PERIOD = 10000000, LIMIT = 40000, TAIL = 4, NEURAL_ENERGY = 39, COALITION_FLAVOR = 20 };

typedef struct {
    uint32_t key;
    uint8_t version[8];
    uint16_t limits[8];
    struct { uint32_t size, type; uint8_t attributes; } info;
    uint8_t result, status, command;
    uint32_t index;
    uint8_t bytes[32];
} Request;

int coalition_info_resource_usage(uint64_t, void *, size_t);
extern char **environ;

static io_connect_t sensors;
static double at[LIMIT], watts[LIMIT];
static int count;

static double seconds(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e9; }

static float power(void) {
    Request in = {.key = 'PSTR', .info = {.size = 4}, .command = 5}, out = {0};
    size_t size = sizeof out;
    if (IOConnectCallStructMethod(sensors, 2, &in, sizeof in, &out, &size) || out.result) exit(1);
    float value;
    memcpy(&value, out.bytes, 4);
    return value;
}

static bool sample(int queue) {
    if (count < LIMIT) { at[count] = seconds(); watts[count++] = power(); }
    struct kevent event;
    return kevent(queue, NULL, 0, &event, 1, &(struct timespec){.tv_nsec = PERIOD}) > 0;
}

static double neural(void) {
    uint64_t ids[8] = {0}, usage[128] = {0};
    proc_pidinfo(getpid(), COALITION_FLAVOR, 1, ids, 40);
    if (coalition_info_resource_usage(ids[0], usage, sizeof usage)) exit(1);
    return usage[NEURAL_ENERGY] / 1e9;
}

static double mean(double from, double to) {
    double sum = 0;
    int n = 0;
    for (int i = 0; i < count; i++) if (at[i] >= from && at[i] < to) { sum += watts[i]; n++; }
    return sum / n;
}

int main(int parts, char **words) {
    if (sizeof(Request) != 80) return 1;
    io_service_t service = IOServiceGetMatchingService(0, IOServiceMatching("AppleSMC"));
    if (IOServiceOpen(service, mach_task_self(), 0, &sensors)) return 1;
    double most = atof(words[1]), rest = atof(words[2]), booked = 0;
    int inside = atoi(words[3]), runs = 0;
    int queue = kqueue();
    double opened = seconds();
    while (seconds() - opened < rest) sample(queue);
    double begun = seconds(), engine = neural();
    while (seconds() - begun < most) {
        pid_t child;
        posix_spawn_file_actions_t files;
        posix_spawn_file_actions_init(&files);
        posix_spawn_file_actions_addopen(&files, 1, "/dev/null", 1, 0);
        if (posix_spawn(&child, words[4], &files, NULL, words + 4, environ)) return 1;
        struct kevent ends;
        EV_SET(&ends, child, EVFILT_PROC, EV_ADD | EV_ONESHOT, NOTE_EXIT, 0, NULL);
        if (!kevent(queue, &ends, 1, NULL, 0, NULL)) while (!sample(queue));
        siginfo_t info;
        waitid(P_PID, child, &info, WEXITED | WNOWAIT);
        struct rusage_info_v6 usage;
        if (!proc_pid_rusage(child, RUSAGE_INFO_V6, (rusage_info_t *)&usage)) booked += usage.ri_energy_nj / 1e9;
        int status;
        waitpid(child, &status, 0);
        if (status) return 1;
        runs += inside;
    }
    double ended = seconds();
    engine = neural() - engine;
    while (seconds() - ended < TAIL + rest) sample(queue);
    double first = mean(opened, begun), last = mean(ended + TAIL, ended + TAIL + rest), low = (first + last) / 2;
    double sum = 0;
    for (int i = 1; i < count; i++) if (at[i] >= begun && at[i] < ended + TAIL) sum += (watts[i] - low) * (at[i] - at[i - 1]);
    printf("%d runs, %.1f ms, whole machine above rest %.1f mJ, booked %.1f mJ, engine %.1f mJ, rest %.2f and %.2f W\n", runs,
        (ended - begun) / runs * 1e3, sum / runs * 1e3, booked / runs * 1e3, engine / runs * 1e3, first, last);
    if (getenv("TRACE"))
        for (int i = 1; i < count; i++) if (watts[i] != watts[i - 1]) fprintf(stderr, "%.2f s %.2f W\n", at[i] - begun, watts[i]);
}
