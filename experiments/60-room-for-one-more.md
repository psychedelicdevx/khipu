# Experiment 60 — room for one more request

**Verdict: no by its thresholds, three of six are missed.** What it was made for works: with 20 to 100 requests that calculate, `main` gives a small request no answer in 4 seconds, and the changed server answers the first in 7 ms and the next in 0.2. The price is memory, about 39 MB a minute after a burst where `main` has 9, and about 108 where it has 21 if the handlers call `Http.get`.

| | asked | found | |
|---|---|---|---|
| 1 | 20 calculate, p99 at most 20 ms | 17.9 to 36.0 ms, 1,497 on `main` | no, and an idle server beside it had the same |
| 2 | 200 wait, p99 at most 20 ms | 16.4, 17.3 and 6.4 ms | yes |
| 3 | fast handlers lose nothing | one of twelve numbers is worse, 2.7% more processor time for `/hello` with 256 connections | no |
| 4 | idle at most 5% more, after a burst within 10% of idle | idle the same, after a burst 5 to 15 times idle | no |
| 5 | `SIGTERM` lets running requests finish | they do | yes |
| 6 | a recorded run replays | it does | yes |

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

## How it was

**Threads.** `Http.serve` starts two threads for each core, at least 4 and at most 64, and never another. The thread that called it runs the event loop: it accepts, reads and parses, and puts each whole request into a queue. A handler's thread takes one, answers it, and looks for a millisecond whether the same client asks again.

**What each thread holds** is a copy of the handler and of everything it reaches, made from one packed graph ([experiment 40](40-workers-share-what-never-changes.md)), and a stack.

**A full queue stopped more than the queue.** It had room for two requests for each thread. The loop waited for room in the middle of its work, so behind 60 slow requests it accepted no connection, read no websocket and closed nobody who had gone silent.

**The database pool** has at most 20 connections for each address, and a call that needed a 21st stopped with an error. On this machine 20 handlers could never need more. On one with more than ten cores, or with transactions, they could.

**Recorded runs** give each handler's thread a number when the server starts, and each line of the recording belongs to a number.

**Order.** The requests of one connection are answered in order because one thread has the connection at a time. Between connections nothing is promised.

**A deadlock** is reported to a handler that waits on a channel when every handler's thread and every task wait too.

Khipu has no `sleep`, so the third way of waiting is a channel.

## The three ways

**What one more thread costs.** The size of an idle server with a fixed number of threads, and the time until its first answer:

| program | 20 | 64 | 256 | 1,000 |
|---|---:|---:|---:|---:|
| the small server of this experiment | 7.6 MB, 7 ms | 14.2 MB, 5 ms | 44.0 MB, 9 ms | 158.4 MB, 24 ms |
| `benchmarks/http/server.kp` | 4.7 MB, 8 ms | 8.5 MB, 5 ms | 25.2 MB, 6 ms | 88.6 MB, 18 ms |
| a catalogue that every handler reads | 148.9 MB, 25 ms | 432.5 MB, 36 ms | 1,632 MB, 120 ms | not run |

For a small program a thread is 0.1 to 0.16 MB. For one with a large table it is the table, once for each thread.

**1. More threads.** The roughest form is 256 threads from the start. It answered small requests in 1.4 to 6.4 ms at p99 in every case below, for 37 MB more in an idle server, and in 1.6 GB for the catalogue. So threads are enough, and the work is to start them only when they are needed.

**2. A handler that gives way** was not built. It can help only a handler that calculates. One that waits for a database or for `Http.get` is inside a system call, where no loop can hand over the thread, and those are the usual slow handlers.

**3. Handlers as tasks** was not built either. The database and the HTTP client block, so each waiting call would need a thread of its own all the same, and only the copy of the program's values would be saved. For a small program that is a tenth of a megabyte for each request that waits. The limits below keep the large ones in bounds.

Ways 2 and 3 were decided by this argument and by experiment 48's numbers for tasks (10 to 17 ms at worst), not by a rough form of their own.

## What was built

**More threads.** The event loop wakes every 5 ms while requests wait. If nobody took a request in the last 5 ms, every handler is in the middle of something long, and it starts a thread for each request that waits. If the queue moves but the process used less than 80% of the cores over 50 ms, the handlers wait more than they calculate, and it starts as many as wait, at most doubling the number. A queue that moves while the cores are full is ordinary load and gets nothing.

**Fewer again.** Every 10 seconds as many threads leave as were idle all that time, down to the first ones. A thread that leaves frees its copy of the program and ends. If it has compiled a loop it parks instead and is the first to be used again, because compiled code is never freed and must not be made anew with every burst.

**Handlers share machine code.** Each thread compiled its own copy of every hot loop. The code of a thread that is no worker of the tasks depends on nothing but the loop, so the threads for the handlers now look in one place first and a loop is compiled once.

**A limit.** There are at most 256 handlers, or `max_handlers`. Each thread has its own copy of the values that the handler reaches. Without `max_handlers` the later threads get 256 MB of copies together, so a program with a large table gets fewer of them. The size is an estimate, made on the packed graph before the first later thread is started. It counts what lists, records, instances, enums, captured variables, globals, methods and names hold. A text that several places share may count more than once, which only makes the limit lower. The code of a function does not count, so a very long text written out in the source is not seen. The first threads have their copies whatever the size, as before.

**An answer when that is full.** A request that waited 30 seconds (`wait_timeout`) for a handler gets a 503 with `retry-after: 1`, and the log says how many did. Before, it waited without end.

**The loop never stops.** The queue has no bound any more that the loop would wait at without end. It waits at most 5 ms for room, so new connections, websockets and time limits are looked after when every handler is stuck.

**The database pool waits.** With more handlers than its 20 connections, a handler now waits up to 30 seconds for a free one instead of stopping with an error. A task still gets the error at once, and so does a handler that already holds a connection of that pool, since it could wait for itself.

**Recordings** write down each later group of threads, and a replay starts the same ones at the same place. The format has a new number, 2. Recordings of the first format still replay.

## Runs that lost

**Without waiting for room** the first form was 2 to 3% slower at 256 connections and used 8 to 11% more processor time for each request (table below). The full queue on `main` had a use nobody had written down: while the loop waited there, more requests arrived, and it read them in larger pieces. Looking at the queue less often changed nothing. Waiting for room, for 5 ms at most, brought both back.

**Doubling a stuck crew** took four turns of about 12 ms from 20 threads to 220, and the small requests that came in the meantime waited up to 50 ms. That was over the threshold in a run of three seconds. A stuck queue now gets all of them at once.

**A size that missed values.** The first estimate counted a text held by a captured variable, by a global or by the handler itself as nothing, so a program with 100 MB there would have been given 256 copies. Every kind of value now has its own line in the estimate, and a test holds a large text in each of those places.

**A copy that was never freed.** The first form ended its threads but kept what they had held. The functions and the globals of a program point at each other, so dropping a thread's copy frees nothing: that is the work of the collector, and nobody called it for a thread that ended. After a burst with 230 later threads, 26 MB in 343,000 allocations were still alive, and the next burst would have added as much. On `main` this could not happen, since its threads never end. A thread now runs the collector as its last act.

**Machine code used up.** A process compiles at most 2,000 times, a bound against programs that make functions without end. With 20 threads nobody comes near it. With 230 new threads for each burst, a server whose handler has 12 loops was past it in the first one, and every later thread stayed on the bytecode for good. One request at a time, after each of three bursts of 250 ([`loops.py`](60-room-for-one-more/loops.py)), median ms:

| | before | after 1 | after 2 | after 3 |
|---|---:|---:|---:|---:|
| `main` | 10.7 | 10.7 | 10.7 | 9.2 |
| each thread compiles | 9.2 | 10.2 | 38.7 | 52.0 |
| code is shared | 10.7 | 10.7 | 10.7 | 10.7 |

**Parking every thread** instead of ending it bounds what a thread leaves behind and was the shorter program. But a parked thread keeps its stack and its functions: 40 seconds after a burst 27 MB more were in use than before it, and 8 to 20 MB of stacks. Only threads that compiled something park now.

**Asking the system for the pages back.** `malloc_zone_pressure_relief`, called once after the last extra thread of a burst had ended, returned 0 bytes after at most 6 µs, twelve times of twelve, and the server was as large as without it. A program of a few lines outside Khipu that had just freed 60 MB got the same 0. On macOS 27.2.1 the call does nothing, and it is not in the change. `malloc_trim` on Linux was not tried.

## The case that decides

A number of requests that calculate for many seconds arrive, and 0.6 seconds later six that need nothing, one after the other, each given 4 seconds. Time of the six in ms, in one of two runs that came out alike:

| slow requests | `main` | this change |
|---:|---|---|
| 0 | 8.8, then 0.2 to 0.3 | 1.4, then 0.4 to 0.7 |
| 9 | 0.7, then 0.2 to 0.3 | 0.8, then 0.2 to 0.3 |
| 12 | 0.6, then 0.2 | 0.9, then 0.2 to 0.3 |
| 20 | **no answer**, six of six | 6.9, then 0.1 to 0.2 |
| 41 | **no answer**, six of six | 7.1, then 0.1 to 0.2 |
| 100 | **no answer**, six of six | 7.3, then 0.2 to 0.3 |
| 300 | connection refused or cut, six of six | **no answer**, six of six |

The first of the six pays for the 5 ms after which the server sees that it is stuck. At 300 the limit of 256 is reached. The requests past it, and the small ones with them, got the 503 after 30.0 s. With `max_handlers: 1000` the same 300 were let in, and the small requests took 7.1 and 0.4 ms. With 300 slow requests the server had 30 to 34 MB.

## Results

Three rounds of 3 seconds for each line. The given number of connections ask for the slow answer without a pause, and a small request comes on a new connection every 10 ms. Times of the small requests in ms ([`busy.py`](60-room-for-one-more/busy.py)):

| the others | | median | p99 | worst | over 20 ms |
|---|---|---:|---:|---:|---:|
| nobody | `main` | 0.6 | 1.0 | 1.7 | 0 of 757 |
| | new | 0.6 | 0.9 | 2.0 | 0 of 758 |
| 20 calculate for a second | `main` | 729 | 1,497 | 1,572 | 728 of 754 |
| | new | 0.3 | **26.7** | 54.2 | 13 of 756 |
| 200 wait for the database | `main` | 6,791 | 7,534 | 7,546 | 387 of 387, and 375 cut |
| | new | 0.6 | 16.4 | 37.0 | 6 of 767 |
| 200 wait in `Http.get` | `main` | 6,627 | 7,558 | 7,571 | 386 of 386, and 379 cut |
| | new | 0.5 | 17.3 | 39.3 | 7 of 762 |
| 200 wait for a channel | `main` | 11,972 | 13,099 | 13,120 | 387 of 387, and 370 cut |
| | new | 0.6 | 6.4 | 27.4 | 4 of 760 |

With 200 at the database each request waits longer than its 500 ms, since the pool has 20 connections. "Cut" are connections that the system refused or closed because nobody accepted them.

**20 that calculate, once more.** That number had been 1.0 and 17.9 ms in builds before the last one, so a larger sample was fixed before it was run: three times three rounds, taken as they come. As a control the same small requests went to a second server that had nothing else to do, while the first one calculated (`--aside`):

| small requests to | p99, three times | over 20 ms |
|---|---|---:|
| the new server that calculates | 17.9, 36.0, 24.8 | 33 of 2,269 |
| an idle server beside it | 30.5, 29.9, 40.7 | 38 of 2,265 |
| an idle server beside `main` | 29.4, 30.0, 23.0 | 32 of 2,263 |

The threshold is missed. But a server with nothing to do is as late, so what is left over 20 ms is the wait for one of ten cores that 20 threads keep busy, and no longer the wait for a handler.

**Beyond what was asked.** 200 connections with shorter waits, and more of everything:

| | | median | p99 | worst |
|---|---|---:|---:|---:|
| database, 10 ms | `main` | 162 | 211 | 213 |
| | new | 0.6 | 11.6 | 25.4 |
| database, 2 ms | `main` | 35.8 | 47.9 | 51.6 |
| | new | 5.9 | 29.4 | 34.8 |
| 100 calculate | `main` | 8,688 | 9,430 | 9,449 |
| | new | 1.3 | 39.0 | 140 |
| 250 calculate | `main` | 18,617 | 19,412 | 19,423 |
| | new | 1.3 | 315 | 323 |
| 400 in `Http.get`, over the limit | `main` | 10,338 | 11,067 | 11,079 |
| | new | 274 | 522 | 540 |

**Fast handlers.** Six rounds of 2 seconds with `wrk` ([`fast.py`](60-room-for-one-more/fast.py)), against `main`, with a copy of `main` beside it:

| | connections | requests a second, copy | new | processor time for each, copy | new |
|---|---:|---:|---:|---:|---:|
| `/hello` | 1 | 0.997× | 0.995× | 1.002× | 1.007× |
| | 16 | 1.000× | 0.998× | 1.005× | 1.007× |
| | 256 | 0.995× | 0.993× | 1.007× | **1.027×** |
| `/json` | 1 | 1.005× | 0.996× | 0.989× | 1.001× |
| | 16 | 1.001× | 0.997× | 1.004× | 1.005× |
| | 256 | 0.996× | 1.001× | 1.000× | 1.019× |

`/hello` with 256 connections takes 20.29 µs (20.01 to 20.56) of processor time where `main` takes 19.75 (19.63 to 19.97) and its copy 19.90 (19.55 to 19.98). The ranges do not meet, so this is a loss.

**Memory** in MB, before, in and a minute after bursts of 250 requests at a time for 3 seconds. Three runs of three bursts, median and range ([`memory.py`](60-room-for-one-more/memory.py)). This was measured one step earlier, on `cd5b0ee` and the same change. The third is the change together with the allocator of experiment 49:

| | | idle | in the burst | a minute after |
|---|---|---:|---:|---:|
| database | `main` | 7.4 (7.3–7.4) | 8.7 (8.4–9.0) | 8.7 (8.4–9.0) |
| | new | 7.5 (7.3–7.5) | 49.7 (49.5–50.0) | **38.8** (24.4–39.1) |
| | with 49 | 8.0 (7.8–8.1) | 58.1 (57.4–58.6) | 35.9 (34.6–37.8) |
| `Http.get` | `main` | 7.4 (7.3–7.4) | 25.3 (18.6–25.8) | 21.3 (16.4–25.5) |
| | new | 7.3 (7.0–7.5) | 154.8 (47.8–168.4) | **108.3** (25.5–133.2) |
| | with 49 | 7.9 (7.7–8.1) | 172.3 (136.9–180.4) | 104.8 (92.5–138.2) |

A minute after the burst the threads are gone: 33 as before it, and 0.9 to 1.8 MB of stacks. What the program holds is 4.5 to 5.0 MB, for 3.4 to 3.8 before. The rest, 17 to 125 MB, are pages that were freed and that the system's allocator keeps. It did not grow from burst to burst. `main` is not back within 10% either, with 18% over idle after the database and nearly three times idle after `Http.get`, but it is far closer.

The allocator of experiment 49 does not change that. The two buffers of 128 KB that the HTTP client takes for each request are too large for it. And after the database a few blocks that outlive the burst are spread over 1,400 of its spans of 16 KB, which cannot be given back.

## Limits

- **Calculating requests share the cores.** More threads let a small request through, they do not make long ones faster. With 100 handlers that calculate at the same time each takes ten times as long.
- **Other programs on the machine** can keep handlers from being taken up for 5 ms, and the server then starts threads it did not need. The limit bounds that, and they end again.
- **A table of more than 256 MB** gets no later threads at all, and the server behaves as before, with a 503 after 30 seconds.
- **More slow requests than the limit** hold the others up again, until the 503 after 30 seconds. `max_handlers` moves that point.
- **The 503 is not in a recording.** No handler ran for it, so a replay does not know of it.
- **Tasks** still get the error of a full database pool at once.
- **`Http.get` with very short waits** could not be measured: at 10 ms the 200 clients used up the ports of the machine.
- **Not measured:** Linux, TLS, websockets under a burst, and a real database. The database here is a socket that waits and answers.
- **Two things left for later.** The HTTP client takes two buffers of 128 KB for every request, which is most of what a burst of `Http.get` leaves in the allocator. And with threads added when needed, a server may not need to start with 20.

## Running it again

A MacBook with 10 cores and macOS 27.2.1, on `main` at `77d2558`, nothing else running while times were taken.

```sh
cd experiments/60-room-for-one-more
python3 busy.py khipu-main,khipu-new none:0 calculate:20 database:200 get:200 channel:200 --rounds 3
python3 busy.py khipu-main,khipu-new calculate:20 --rounds 9 --aside 1
python3 fast.py 6 2 khipu-main,khipu-main-copy,khipu-new ../../benchmarks/http/server.kp
python3 memory.py khipu-new get --rounds 3
python3 loops.py khipu-new
```
