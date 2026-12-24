# Experiment 60 — room for one more request

## Context

[Experiment 48](48-loops-give-way.md) made long calculations in tasks give way, so that a small request answered by a task waits 17 ms at most. It built nothing for the handlers of a server. `Http.serve` starts two threads for each core, 20 here, and a handler keeps its thread until it has answered. When all 20 calculate, the next request waits for the first of them to end, 1.1 to 1.7 s. The same must happen when all 20 wait: for a slow database, for `Http.get`, for a channel. One slow endpoint then takes the whole server down with it, and that is the first thing that breaks in a real backend.

## Hypothesis and threshold

Written before anything was measured for this experiment.

**Hypothesis.** A server that starts more threads for its handlers when a request waits and no handler is free, and ends them after a quiet time, answers small requests at once whatever the other handlers do, and costs nothing when that does not happen.

**The verdict is yes if all of these hold:**

1. With 20 handlers that calculate for a second each, small requests take at most 20 ms at p99.
2. With 200 handlers that wait 500 ms each, small requests take at most 20 ms at p99. This is measured for each way of waiting: a database behind a socket, `Http.get`, and a channel.
3. Fast handlers lose nothing: requests a second and processor time for each request of `/hello` and `/json` with 1, 16 and 256 connections are not worse than on `main` beyond the spread, with `main` beside itself.
4. An idle server takes at most 5% more memory than on `main`. After a burst it is back within 10% of its idle size in a minute.
5. `SIGTERM` still lets running requests finish.
6. A recorded run still replays, or says clearly that it cannot.

**What is tried,** a rough form of each before anything is built:

1. more threads when a request has waited for a few ms while all are busy, up to a limit, ended after a quiet time;
2. a calculating handler gives way as a task does in experiment 48, and the next request runs on top of the paused loop;
3. handlers as tasks on the workers, with the calls that wait handed to other threads.

**A second question** is what a server should do when even the limit is reached. Today the request waits without end. A clear 503 after a time may be better. It is built only if it is small.

**Expected.** The second way cannot help a handler that waits inside a system call. The third needs a thread for each waiting call too, since the database and the HTTP client block, and saves only the copy of the program's values that each handler thread keeps. How large that copy is decides between the first and the third.
