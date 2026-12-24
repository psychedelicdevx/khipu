# Experiment 52: the server dreams

**Verdict: no.** The example backend with everything taken out that a change to its source could take out needs 1.14× less processor time for a request, where 1.2× was asked, and on a day with passwords the gain is lost in the spread. So no search was written, and how many wrong changes it would let through was not measured. The night would have been spent on the wrong part: the program's own bytecode is 9 to 12% of a request, and the line the server logs for each request costs 12 to 18%.

The sections up to "The day" are the protocol, committed before anything was measured. One sentence in it is wrong, that nothing can do less than `floor.kp`; "Is the floor low enough" corrects it.

## Context

From phase 6 of the Experimental section of ROADMAP.md:

> at night, with little traffic, a server replays the requests it recorded during the day against changed versions of itself, keeps a change only if every answer is the same and the work is less, and wakes up as the best one. [...] Experiment: record a day of the example backend with `khipu --record`, one night of changes, then the next day's traffic. The thesis needs 1.2× less processor time for each request and not one different answer. Known failures: a change that is right for yesterday and wrong for tomorrow, a night spent on changes smaller than the noise, and recordings that hold private data

A changed version can only do less of what the program does. It cannot make the system's sockets, the server's own code in Rust, Postgres, or the hash of a password cheaper. [Experiment 32](32-request-as-difference.md) measured that share on other servers: with the whole handler gone for free, `/hello` gains 1.10 to 1.14× and `/json` 1.23 to 1.34×. It left `examples/backend` out, because it needs a Postgres and a Redis. The roadmap names that server, so its ceiling comes first here, before any search is written.

## Hypothesis and threshold, written before anything was measured

**The thesis**: after one night of changes the example backend takes 1.2× less processor time for each request of the next day, and gives not one different answer.

**The ceiling.** `floor.kp` is the backend with everything taken out that a change to its source could take out. It makes the same calls to the outside in the same order, with the same values: sessions, tokens, Postgres, Redis, the audit table, the log and the counters. It hashes and checks the same passwords. All the rest is gone: the router, the checks of the input, the building of pages and JSON. The answers are constants, so it is wrong on purpose, and no version with the right answers can do less.

The calls to the outside stay because the recording cannot judge a version without them. One that no longer asks Postgres for something asked the world another question, and only the world knows whether that matters.

**What decides.** Processor time of the server for each request over the day below, the backend against `floor.kp`, medians of seven interleaved runs:

- The ceiling is **under 1.2×** with 1 and with 16 connections: the thesis is a **no**, and no search is written, since no search can find more than there is.
- It is **1.2× or more** in either: the search is written, and it needs 1.2× on a second day and no different answer on that day and on requests held back.

Signing up and in hash a password on purpose slowly, which hides everything else. So the same day without those two routes is measured as well, and the thesis gets the better of the two: it is a no only if both fall short.

**Expected.** Under 1.1× for the day and about 1.1× without passwords. Handlers of a few lines, and a round trip to Postgres in most of them.

## The day

3,000 requests from 20 users who signed up before the clock starts, each with ten notes. `day.py` draws them with a fixed seed:

| Share | Request |
|---|---|
| 20% | `GET /`, half of them by a visitor who is not signed in |
| 20% | `GET /me` |
| 24% | `GET /api/notes` |
| 12% | `POST /api/notes`, one in ten empty or longer than 1,000 characters |
| 6% | `GET /api/audit` |
| 6% | `GET /health` |
| 5% | a path that is not there |
| 3% | `GET /me` or `/api/notes` without a session |
| 2% | `POST /signin`, one in four with a wrong password and one in ten with `[1]` as its body |
| 1% | `POST /signup`, half of them with a name that is taken |
| 1% | `POST /signout` |

Half of the users send a cookie and half a token. Every run starts the server again with empty tables.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24, 03:45 to 05:00 |
| base | `main` at b7bf7c5 |
| cpu, os | Apple M5, 10 cores, macOS 27.2.1 |
| Postgres | 18.7, on the same machine, started empty by the script |
| Redis | not installed; `day.py` answers the five commands the backend uses, and its limit never refuses |
| the day | `python3 day.py khipu day 7 3000` |
| each route | `python3 day.py khipu routes 5 1000` |
| without the request log | `python3 day.py khipu log 9 3000` |
| bytecode and calls | `python3 inside.py traced 5 3000`, where `traced` is a build with [`tracer.patch`](32-request-as-difference/tracer.patch) of experiment 32 |
| profiles | `python3 profile_day.py khipu notes 1 40000 notes1.json`, then `python3 share_day.py notes1.json` |
| log lines | `cc -O2 lines.c`, run as `lines file threads together` |
| what a replay notices | `python3 taped.py khipu` |

All in `experiments/52-server-dreams/`. Only the server's processor time is counted, as the system charges it to the process, not that of Postgres, the client or the stand-in for Redis. Every measurement had the machine to itself. After the first two, `day.py` was split into functions and learned to leave the request log out; the requests and the way of counting are the same.

## The ceiling

Processor time for a request, µs, median and range. *Again* is the backend beside itself.

| | Connections | Backend | Again | Floor | Ceiling |
|---|---|---|---|---|---|
| the day | 1 | 397.9 (364.2–431.8) | 401.1 (374.6–433.6) | 381.6 (369.4–434.9) | 1.04× |
| the day | 16 | 645.7 (634.7–739.8) | 644.1 (640.7–707.4) | 649.5 (632.6–669.2) | 0.99× |
| without passwords | 1 | 27.6 (26.5–37.3) | 27.1 (26.3–32.1) | 24.1 (23.3–40.8) | **1.143×** |
| without passwords | 16 | 57.4 (55.3–70.2) | 57.7 (54.8–62.9) | 50.2 (47.2–62.1) | **1.144×** |

All four are under 1.2×, so the rule written first says no. On the day with passwords, 3.5% of the requests sign up or in, and the hash takes 93% of the time.

One route at a time, one connection:

| Route | Backend | Floor | Ceiling |
|---|---|---|---|
| `GET /` | 15.6 (15.5–15.7) | 14.2 (13.8–14.3) | 1.10× |
| `GET /me` | 26.1 (25.8–26.5) | 23.2 (22.9–23.8) | 1.13× |
| `GET /api/notes` | 34.1 (33.9–34.4) | 29.4 (29.4–29.7) | 1.16× |
| `POST /api/notes` | 24.3 (24.1–24.5) | 22.3 (22.1–22.6) | 1.09× |
| `GET /api/audit` | 23.9 (23.8–24.4) | 21.1 (20.7–21.9) | 1.13× |
| `GET /health` | 31.8 (31.5–32.2) | 28.8 (28.7–29.1) | 1.10× |
| a path that is not there | 13.2 (13.1–13.4) | 12.0 (11.3–12.0) | 1.10× |
| not signed in | 14.2 (14.1–14.3) | 13.1 (12.9–14.2) | 1.08× |
| `POST /signin` | 9,074 (8,954–9,546) | 9,005 (8,960–9,087) | 1.01× |

No route reaches 1.2×.

## Is the floor low enough

1.14 is not far from 1.2, so the floor was looked at from inside, with every built-in timed and counted. Both programs call the outside exactly as often: 1,672 queries, 793 Redis commands, 28 log lines, 298 counters, and the same sessions and tokens. The bytecode is 2.57 µs of a request in the backend and still **1.51 µs in the floor**, for choosing the route, making the arguments of a query and entering the interpreter. So the protocol was wrong to say that nothing can do less.

Two bounds that need no program:

- **The floor without a single instruction**, which cannot answer anything: 1.23× with one connection. This one is over 1.2.
- **The backend without any bytecode, but with the right answers.** Then the JSON has to be written, 1.47 µs a request, since it depends on what Postgres said. What can go is 2.57 µs of bytecode and 0.29 of other pure built-ins, and at most 0.75 more that the floor saves outside the handler, probably by sending shorter answers. That gives 1.12 to **1.15×**.

The second is the honest limit for a version that is right, and it is under 1.2×. A real night would find a small part of it: these handlers have no loop to move work out of, no search in a list but the router's, and no result that is thrown away.

## What the recording can judge

Nothing yet. A recording holds what the program was given, not what it gave: neither the answers of a server nor the text of its queries are in the file. `taped.py` records two requests, changes the program inside the recording and replays it:

| The changed program | `khipu replay` |
|---|---|
| gives another answer | exit status 0, nothing said |
| sends another query, a `delete` for a `select` | exit status 0, nothing said |
| sends one query more | exit status 0, nothing said |
| sends one query less | never ends |

This is not a mistake in `replay`, which always runs the program that was recorded. But "keeps a change only if every answer is the same" would first need the answers, the queries and their arguments in the file, and a replay that stops at the first difference. The same goes for replaying a recording to try a repair, which [Experiment 30](30-crash-writes-the-fix.md) left open.

## Where the rest of a request goes

Samples of the threads that were running, one each millisecond, by the system's time profiler. A sample belongs to one part, so JSON made for a log line counts as the log, and it is a system call or allocation if that is where it was at that moment. 1,300 samples with one connection and 2,700 to 2,800 with 16, so a share of 10% is good to about 1.6 and 1.1 points. The day is the one without passwords; with them, 93% is the hash.

| | `/api/notes`, 1 | `/api/notes`, 16 | the day, 1 | the day, 16 |
|---|---|---|---|---|
| reading and writing HTTP | 24.1% | 23.0% | 28.7% | 27.6% |
| Postgres client | 38.2% | 36.7% | 19.7% | 21.6% |
| SQLite, the audit table | 0 | 0 | 9.0% | 6.1% |
| Redis client | 0 | 0 | 5.4% | 5.5% |
| the log | 11.6% | 11.7% | 14.1% | 13.1% |
| JSON | 11.4% | 11.6% | 6.5% | 10.3% |
| sessions and tokens | 4.5% | 4.8% | 3.9% | 3.9% |
| metrics | 0.6% | 0.4% | 0.4% | 0.4% |
| copying between tasks | 0 | 0 | 0 | 0 |
| **bytecode and its values** | **9.5%** | **11.8%** | **12.3%** | **11.4%** |

The same samples by kind:

| | `/api/notes`, 1 | `/api/notes`, 16 | the day, 1 | the day, 16 |
|---|---|---|---|---|
| the system | 53.2% | 46.4% | 56.4% | 51.1% |
| allocation | 17.4% | 27.5% | 14.7% | 22.0% |
| all other code | 29.4% | 26.2% | 28.9% | 26.8% |

- Nothing is copied between tasks, since a worker reads the request, runs the handler and writes the answer.
- `GET /api/notes` makes 5.0 system calls: one read and one write for the client, the same for Postgres, and the log line. Only the last can go. The reads alone are 28%, most of it a thread going to sleep and waking.
- Of the Postgres client in `/api/notes`, turning rows into records is 8 to 9% of the request. Making a second tree from those records for JSON, and dropping it, is 7 to 8%. Writing the text itself is 3 to 5%.

## Two places worth 10%

**1. The log line of each request.** `Log.requests(true)` writes one line for each request with one system call. The same backend with it off, nine interleaved runs, µs:

| | Connections | With | Without | |
|---|---|---|---|---|
| the day | 1 | 26.3 (25.8–27.6) | 21.8 (21.5–22.7) | 1.21× |
| the day | 16 | 52.2 (50.8–52.9) | 42.9 (41.3–43.6) | 1.22× |
| `/api/notes` | 1 | 32.6 (32.1–34.3) | 28.6 (28.1–29.3) | 1.14× |
| `/api/notes` | 16 | 64.0 (61.7–66.0) | 54.4 (53.0–56.1) | 1.18× |

So the line is 12 to 18% of a request, more than all the bytecode. Writing several lines with one call would save part of it. In a C program that does nothing else, a line costs 2.05 µs alone and 0.3 when eight go together, with one thread; with 16 threads 2.4 and 1.0. That is 7% of a request on the day with one connection and 3% with 16. In the server's profile the call itself is 7 to 11%, so the gain is somewhere between. To pass 10% the line would also have to be made more cheaply: today its fields become JSON values first and text afterwards. The price is that a crash loses the lines still held, so an error and the end of the program must write them out at once. The log went to a file here; a pipe or a terminal was not measured.

**2. Allocation.** It is 15 to 17% with one connection and 22 to 27% with 16. It is spread over every part, the Postgres client first, with 5 to 11% of the request. Experiment 27 measured another allocator on smaller requests, 1.08 to 1.15×, and left it out because it is a dependency in C and raised the peak memory from 77 to 102 MB. A request of this backend allocates more than those did, but the gain here was not measured. Without a new allocator, the piece to take is the tree between a record and its JSON text: 4 to 8% of a request, so under 10 alone.

Everything else is either the system's work for calls that have to be made, or under 10%.

## What this does not show

- One server decides, the one the roadmap names. A handler that computes has more to give: experiment 32 found a ceiling of 2.3 to 2.9× for a page made from a table in memory. A night might pay there, but its danger, a change that is right for yesterday and wrong for tomorrow, is unmeasured.
- The floor is a ceiling for changes to the program. Changes that ask the outside less, such as keeping a row of Postgres, could gain much more, and no recording can say whether they are right.
- The day was made up, and Postgres was on the same machine.
- Ranges of the first table are wide, up to 40.8 µs around a median of 24.1. The medians of the backend beside itself agree within 2%, and the routes, with narrow ranges, say the same.

## What would come next

Not a night of changes. The request log first, since it is 12 to 18% on any server that turns it on: lines written together, made without JSON values in between. Then the text of JSON written straight from the values.
