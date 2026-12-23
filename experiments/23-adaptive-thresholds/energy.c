#include <libproc.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <fcntl.h>
#include <mach/mach_time.h>
extern char **environ;
int main(int c, char **v) {
  pid_t p; posix_spawn_file_actions_t a; posix_spawn_file_actions_init(&a);
  posix_spawn_file_actions_addopen(&a, 1, "/dev/null", O_WRONLY, 0);
  uint64_t t = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
  if (posix_spawnp(&p, v[1], &a, 0, v + 1, environ)) return 1;
  siginfo_t s; waitid(P_PID, p, &s, WEXITED | WNOWAIT);
  uint64_t e = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - t;
  struct rusage_info_v6 r = {0};
  int ok = proc_pid_rusage(p, RUSAGE_INFO_V6, (rusage_info_t *)&r);
  int st; waitpid(p, &st, 0);
  printf("%d %llu %llu %llu %llu %d\n", ok, e, r.ri_energy_nj, r.ri_penergy_nj, r.ri_instructions, st);
}
