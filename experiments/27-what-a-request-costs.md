# Experiment 27 — what a request costs

**Verdict: yes.** Six kept changes take the CPU time of a request from 30.0 to 21.5 µs on `/hello`, 1.40×, and from 32.3 to 22.2 µs on `/json`, 1.46×, with no loss elsewhere. The largest single gain on `/hello` came from the queue between the event loop and the workers, which woke two threads for each job.

## Hypothesis and threshold, written before anything was measured

From ROADMAP.md, Experimental phase 2:

> The profiler steers the search: a loop that runs the suite under a sampling profiler, takes the hottest function in the runtime, tries a rewrite of it, and keeps the rewrite only if the suite still passes and the benchmark gains more than its run-to-run spread, then goes again until a budget of attempts or a target is reached. [...] a thesis if the kept changes add up to 1.3× on any of the six without a loss elsewhere, and a result worth keeping either way if the log names a hot spot nobody had looked at.

Here the loop is run on the HTTP server and not on the six benchmarks: `/hello` and `/json` of `benchmarks/http/server.kp`.

**The number.** CPU time of the server process, user and system, divided by the requests it answered, under `wrk -t2 -c32`. Requests per second are reported beside it and do not decide, since `wrk` runs on the same ten cores.

**The thesis stands** if the kept changes together take that number down by 1.3× on `/hello` or on `/json`, final binary against the base in one interleaved run, with no loss elsewhere: the other route, `/file`, 100 connections, one connection, and start-up of an empty program must not be worse by more than their spread.

**An attempt is kept** if in nine interleaved runs of two seconds each, against the binary with the attempts kept so far, all its runs on one of the two routes lie below all runs of the other binary, the other route is not worse by more than the spread, and the tests of the HTTP server and the log pass. Otherwise it is reverted. Both kinds are logged with their numbers. The budget is eight attempts.

**The judge is fixed**: `experiments/27-what-a-request-costs/load.py`, the server program and the tests are not changed to make an attempt pass.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 8613044 for the attempts, e300caa for the final comparison |
| cpu, os | Apple M5, 10 cores, macOS 27.2 |
| an attempt | `python3 experiments/27-what-a-request-costs/load.py 9 /hello before after`, then `/json` |
| other loads | the same with `LOAD=4,100` or `LOAD=1,1` in the environment (threads, connections) |
| profile | `python3 experiments/27-what-a-request-costs/profile.py binary /hello` |
| the floor | `clang -O2 floor.c`, run by a one-line script as `floor 0` (a thread per connection) or `floor N` (N event loops), judged by the same `load.py` |

`load.py` starts the server, runs `wrk` against it for two seconds, stops it, and divides the CPU time the system charged to the process by the requests `wrk` counted. It also prints instructions and cycles per request from `proc_pid_rusage`, a second look at each number that hardly depends on the load of the machine. It runs on macOS only.

Other work shared the machine. Measuring turns were taken under a lock that kept heavy work off. The base against a copy of itself, seven runs each: 28.82 and 28.90 µs on `/hello`, 31.97 and 31.76 µs on `/json`, with ranges about 3% wide.

## The first profile

A `/hello` on the base costs 28.8 µs of CPU, 9.5 of them in user code. It makes 5.0 Unix system calls and 1.1 context switches. CPU samples of the workers, with time spent asleep left out:

| | `/hello` | `/json` |
|---|---|---|
| `sendto` | 30% | 25% |
| `recvfrom` | 23% | 24% |
| `getentropy` | 7.5% | 5.9% |
| the interpreter, the allocator, the server's own code | the rest, no single function over 7% | the same |

Every sample of `getentropy` has the server's worker as its caller, so the lead from Experiment 10 holds: it was `request_id`, and nothing else on the path of a request asks for random bytes.

The sampler cannot tell a thread that sleeps inside `poll` from one that works there, so `poll` is missing from the table.

## The attempts

CPU time per request in µs, median and range of nine runs, against the binary with the attempts kept before it.

| | Attempt | `/hello` before | after | | `/json` before | after | | |
|---|---|---|---|---|---|---|---|---|
| 1 | request ids from a batch of random bytes | 28.78 (28.33–29.12) | 27.30 (27.03–27.44) | 1.054× | 32.21 (32.01–32.36) | 30.55 (30.02–31.07) | 1.054× | kept |
| 2 | one timed read for `poll` and a read | 27.40 (27.17–27.73) | 26.35 (26.21–27.04) | 1.040× | 30.56 (29.76–31.06) | 30.01 (29.69–30.22) | 1.019× | kept |
| 3 | a response written into one buffer | 26.62 (26.27–26.77) | 25.09 (24.64–25.37) | 1.061× | 29.89 (29.56–30.30) | 28.25 (27.91–28.46) | 1.058× | kept |
| 4 | mimalloc for the system's allocator | 25.09 (24.76–25.51) | 22.65 (22.12–22.88) | 1.108× | 28.20 (27.80–28.49) | 24.57 (24.39–24.73) | 1.148× | set aside |
| 5 | paths matched without splitting them | 25.06 (24.64–25.34) | 23.24 (22.84–23.66) | 1.078× | 28.08 (27.98–28.32) | 24.72 (24.45–25.04) | 1.136× | kept |
| 6 | metric labels written into one kept buffer | 23.18 (22.94–23.45) | 22.52 (22.22–22.84) | 1.029× | 24.71 (24.58–25.17) | 24.39 (23.70–24.63) | 1.013× | kept |
| 7 | a job wakes one worker, not two | 22.60 (22.37–22.82) | 20.06 (19.66–20.28) | 1.126× | 24.39 (24.25–24.72) | 22.07 (21.74–22.47) | 1.105× | kept |
| 8 | workers take connections from the poller themselves | 20.49 (20.37–20.57) | 25.37 (25.32–25.53) | 0.808× | not run | | | reverted |

Attempt 8 was tried as a prototype with five runs of one second. Attempts 4 and 5 were both measured on top of attempt 3.

**1. Request ids.** An id is eight bytes from the system's random source, one call for each request. The bytes now come 256 at a time, enough for 32 ids, into a buffer of the worker's own. Each id is as random as it was, no two threads share bytes, and nothing is kept across a restart. A cheaper generator or a counter was not used: ids once came from the generator behind `random()`, which let a client predict its next numbers, and a counter tells a client how many requests the server has had. Sessions, tokens and websocket masks still ask the system each time.

**2. The timed read.** After a response a worker waits up to a millisecond for the same connection's next request. It called `poll` and then `read`. A plain connection is now switched to blocking, with a millisecond as its read timeout, the first time a worker waits on it, and switched back when the worker gives it up to the event loop or a websocket. The simpler way, a blocking socket and `MSG_DONTWAIT` elsewhere, was tried in a small program first and is wrong on macOS: `send` ignores the flag and blocks, which would let one client that does not read stop the event loop. TLS keeps `poll`, since one TLS read is many reads of the socket and a client sending a byte at a time could hold a worker.

**3. The response.** A header was copied into two strings, lowered into a third and formatted into a fourth; the body was copied before it was copied into the response. All is now written once. `split`, `lines`, `chars` and `Json.stringify` made a string and then copied it into the value, and no longer do. They charge the same work to the counter behind `costs`.

**4. The allocator.** One line and one crate, and the numbers pass the rule for keeping it. It is left out of the kept changes all the same, a decision taken after seeing them: it adds a dependency written in C to a project that counts its dependencies, it changes every Khipu program and not only the server, and the server's peak memory under 100 connections rose from 77 MB to 102. On top of the six kept changes, on `main` at 4020b1a, it is worth 1.08× on `/hello` and 1.10× on `/json`. The suite was not run with it.

**5. The matcher.** `match_path` in the prelude split the pattern and the path into lists for every route it tried. It is now a built-in that walks both once. This gain looked too large, so it was checked on its own: a program that makes the two calls of a `/json` request saves 34.1 thousand instructions per pair, and the server saved 34.2 thousand per request. It grows with the number of routes ahead of the one that matches.

**6. The labels.** The server counts its requests even when nobody asks for the metrics, since a program may ask later. The label text was built from about ten small strings per request.

**7. The queue.** This is the spot nobody had looked at. Idle workers shared the receiving end of a channel behind a mutex: one slept in the channel and the others slept on the mutex. A job woke the first, which let go of the mutex, which woke a second only to sleep in the first one's place. A queue with a condition variable wakes one. It holds back the event loop at the same length as before and is emptied before the server ends.

**8. The poller.** A worker gave its connection back and took any ready one in the same system call, to sleep less. It was slower without waiting (25.4 µs) and worse the longer a worker waited on the poller: 27.8 µs with 50 µs, 38.1 µs with a millisecond. The likely reason is that several threads now wait on one poller and are woken for the same event; it was not looked into further.

## The floor

A C program that reads a request and sends a fixed answer of the same size, judged by the same script:

| | CPU per request | Requests/s |
|---|---|---|
| a thread per connection | 11.69 µs (11.53–11.93) | 165,080 |
| 8 event loops | 10.91 µs (10.86–10.98) | 170,110 |
| 4 event loops | 9.91 µs (9.75–10.00) | 176,570 |
| 2 event loops | 7.19 µs (6.86–7.42) | 196,370 |
| 1 event loop | 4.54 µs (4.37–4.65) | 217,890 |

All of them make one `recv` and one `send` for each request, and the loops a `kevent` for each batch on top. User time is 0.4 µs or less in every row, so the difference of 2.6 times is in the kernel. The likely reason is how often a thread goes to sleep and is woken, which grows with the number of threads. That was not counted for this program.

## The final comparison

The branch was moved to a newer `main`, e300caa, and both were built again. By then `main` counted the work of built-ins for `khipu test`, and gave a task, and so a worker, only the globals it reaches. The built-ins changed here charge the same work for the same strings, except `match_path`, which charges the length of the pattern and the path where it used to charge for its lists. One interleaved run per row, nine rounds, µs of CPU per request:

| Load | Route | `main` | with the six changes | |
|---|---|---|---|---|
| 32 connections | `/hello` | 30.04 (28.89–30.85) | 21.49 (20.52–22.64) | **1.398×** |
| | `/json` | 32.34 (31.99–32.79) | 22.15 (21.83–22.84) | **1.460×** |
| | `/file` | 78.03 (76.96–78.85) | 67.85 (66.41–68.89) | 1.150× |
| 100 connections | `/hello` | 26.74 (26.33–27.00) | 21.01 (19.74–21.35) | 1.273× |
| | `/json` | 30.52 (30.02–30.69) | 22.60 (22.42–22.88) | 1.350× |
| 1 connection | `/hello` | 12.24 (12.07–12.42) | 8.59 (8.38–8.70) | 1.426× |
| | `/json` | 14.16 (13.35–14.49) | 10.17 (9.95–10.36) | 1.393× |

| | `main` | with the six changes |
|---|---|---|
| an empty program, 41 runs | 4.62 ms (4.28–11.20) | 4.52 ms (4.24–10.92) |
| peak memory, `/json`, 100 connections, three runs | 67, 73, 76 MB | 68, 68, 70 MB |

In every row of the first table all runs of the branch lie below all runs of `main`. Instructions per request, which hardly depend on the load of the machine, say the same: 119.7 to 79.2 thousand on `/hello` and 148.5 to 88.9 thousand on `/json`, with 32 connections.

The same comparison had been made once before, against `main` at 4020b1a, and gave 1.38× on `/hello` and 1.46× on `/json`. The product of the kept attempts, each measured in its own turn, is 1.45× and 1.44×.

The profile script, run on the branch at that earlier point, counts 3.3 Unix system calls for a `/hello` where the base made 5.0, 1.00 context switches where it made 1.14, and no mach calls where it made 0.26. Its samples no longer say where the time goes, since a worker now sleeps inside `recvfrom`.

The answers were compared byte for byte: ten kinds of request, among them a pipelined pair, HTTP/1.0, a missing route and a malformed one, and one connection kept open with requests sent in two pieces and pauses of up to 0.2 s. With the made-up ids masked, the 2,138 bytes are the same from `main`, from every attempt and from the final binary.

## What this does not show

- Requests per second rose far less than CPU time fell, by 1.07× on `/hello`, where the ranges overlap, and 1.12× on `/json` in the final run. Between the first turn and the seventh they went from 140 to 154 thousand on `/hello` and from 136 to 151 on `/json`. `wrk` and the server share ten cores, and the time the server saves is partly spent idle.
- Everything was measured on macOS. The timed read, the queue and the ids are the same code on Linux, but their gains there are unknown.
- Two routes with handlers of one line. In a handler that asks a database, a gain of 8 µs is invisible.
- `/json` is the second route of three. The matcher gains less on a server with one route and more on one with many.
- The threshold was read as the roadmap writes it, on one of the routes without a loss elsewhere.

## What was not done

- The number of workers was not changed. The prototype of attempt 8 had a switch for it, and with 6 workers instead of 20 the binary of attempt 7 took 17.5 µs instead of 20.5 with 32 connections, and 17.0 instead of 21.4 with 100. But the number is also how many handlers may wait at once, for a database or for each other, so lowering it trades that away.
- TLS connections still take two system calls to wait.

## What would come next

Keep twenty workers and let fewer of them be awake: wake a second worker only when a job has waited longer than a handler usually takes. The ceiling is the row above, about 1.2×, and the test it has to pass exists, `a_slow_handler_does_not_delay_the_others`.
