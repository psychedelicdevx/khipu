import ctypes
import os
import subprocess
import time

FIELDS = (
    "user system idle_wakeups interrupt_wakeups pageins wired resident footprint started exited child_user child_system "
    "child_idle child_interrupt child_pageins child_elapsed read written qos_default qos_maintenance qos_background "
    "qos_utility qos_legacy qos_initiated qos_interactive billed serviced logical_writes lifetime_footprint instructions "
    "cycles billed_energy serviced_energy interval_footprint runnable flags user_performance system_performance "
    "performance_instructions performance_cycles energy performance_energy secure secure_performance neural "
    "neural_lifetime neural_interval conclave page_wait cache_hits r0 r1 r2 r3 r4 r5"
).split()


class Usage(ctypes.Structure):
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(name, ctypes.c_uint64) for name in FIELDS]


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


libc = ctypes.CDLL(None)
base = Timebase()
libc.mach_timebase_info(ctypes.byref(base))


def run(command, env=None):
    begun = time.perf_counter()
    child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env={**os.environ, **(env or {})})
    out, err = child.stdout.read(), child.stderr.read()
    os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)
    wall = time.perf_counter() - begun
    usage = Usage()
    failed = libc.proc_pid_rusage(child.pid, 6, ctypes.byref(usage))
    code = child.wait()
    assert failed == 0
    return {
        "ms": wall * 1000,
        "cpu": (usage.user + usage.system) * base.numer / base.denom / 1e6,
        "mj": usage.energy / 1e6,
        "cycles": usage.cycles / 1e6,
        "performance": usage.performance_cycles / max(usage.cycles, 1),
        "instructions": usage.instructions / 1e6,
    }, (code, out, err)


def median(samples, field):
    values = sorted(sample[field] for sample in samples)
    return values[len(values) // 2], values[0], values[-1]
