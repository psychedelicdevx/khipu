# Experiment 52: the server dreams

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
