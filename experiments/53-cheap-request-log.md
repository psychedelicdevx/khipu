# Experiment 53: a cheap line for each request

**Verdict: no.** Nothing that writes each line at once can bring the request log down to 5% of a request. With one connection it costs 16.7% today, 14.2% when the line is made as cheaply as it was possible here, and 1.8% when the line is made and not written. The system call is nearly all of it. Only lines that are held for a millisecond and written together pass, with 4.3% and 2.6%, and a server that is killed loses the ones it holds. That is a decision and not a measurement, so `src/` stays as it is.

The sections up to "Machine and commands" are the protocol, committed before anything was measured.

## Context

[Experiment 52](52-server-dreams.md) looked for the processor time of a request of the example backend and found that `Log.requests(true)`, one line for each request, takes 12 to 18% of it, more than all the bytecode. With the log off a request took 1.21× less with one connection and 1.22× less with 16.

What happens today for one line, all of it after the answer has been sent:

1. The method and the path are copied into two strings before the handler runs, and the clock is read.
2. Four fields are made, each a name in a string of its own and a JSON value.
3. The date is computed from the seconds since 1970 and formatted into a string.
4. The line is formatted from those, the message, the method, the path and the request's id each made into a JSON value first.
5. The lock of standard error is taken and the line is written with one system call, or more if the system takes only a part.

What a line promises today, from the source, the reference and the tests:

- It is one JSON object, with `time`, `level`, `message`, `request`, `method`, `path`, `status` and `ms` in that order.
- Lines never mix, whichever thread writes them.
- The lines of a request stand in the order they were written, and the server's line comes last. The lines of one connection stand in the order of its requests.
- A line that was written is with the system. A program that is killed afterwards does not take it along. What a kill can lose is the line of an answer that was sent a few microseconds before.
- Standard error that is slow stops the worker that writes, and with it the server, instead of growing the memory. Standard error that is closed loses the lines and nothing else.

## Hypothesis and threshold, written before anything was measured

**The hypothesis**: most of the cost is in making the line and in one system call for each, and both can go without changing a byte of the line or a promise about it.

**Passes** when all of these hold:

- **Cost.** On the day of experiment 52 without passwords, 3,000 requests, `1 - without / with` is at most **5%** with 1 and with 16 connections. `with` and `without` are the processor time of the server for each request with `Log.requests` on and off, medians of seven interleaved runs.
- **The same bytes.** The old and the new way of making a line give the same bytes for at least 10,000 generated requests, with control characters, quotes, bytes that are not UTF-8 and very long paths among them.
- **Nothing lost.** In 100,000 requests over 32 connections no line is lost, doubled, torn or out of order within a connection, also when the server is stopped with SIGTERM on the way.
- **Nothing else pays.** `/hello` without the log costs what it cost, within 2% or the spread of the old build beside itself, whichever is larger.

**A design that keeps finished lines for a while** can lose them when the process is killed. If only such a design passes the first point, the write-up says what is lost and how much time that is, and it stays out of the branch. The branch then holds the part that keeps every promise, if it saves at least 5% of a request with 1 or with 16 connections, and otherwise nothing.

**Expected.** One write for each line cannot pass with one connection: 5% of that request is about 1.1 µs, and the write alone took 2.05 µs in a program that does nothing else. So with one connection only keeping lines can pass. With 16 connections the lines cost 9.3 µs each, far more than a line can take to make and write, so most of that should be threads that wait for each other.

## What was built

Four ways, all measured and none kept:

- **Made directly.** The method and the path are written as JSON text into one buffer before the handler runs, and the rest of the line into a buffer of the thread. No JSON value and no string for a name is made. The text of the date is kept and only its last three digits change within a second. One write for each line, as today. This is way 1 of [`ways.patch`](53-cheap-request-log/ways.patch).
- **Together with those who wait.** Lines go into one buffer that all threads share. The thread that finds it empty takes the lock of standard error and writes all that is there by then. The others leave their line to it. A line waits no longer than for the write before it, as today. This is [`together.patch`](53-cheap-request-log/together.patch).
- **Made and not written.** Way 2, which no program could use. It shows what is left when the system call is gone.
- **Held.** Way 4: the first line in an empty buffer wakes a thread that sleeps for 1 ms and then writes all there is.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24, 05:55 to 06:35 |
| base | `main` at 68d50c0 |
| cpu, os | Apple M5, 10 cores, macOS 27.2 |
| the day | the one of [experiment 52](52-server-dreams.md) without passwords, 3,000 requests, Postgres on the same machine, the log in a file |
| cost | `python3 ways.py 7 1,16 khipu-,khipu,khipu:KHIPU_WAY=1`, where `-` turns the log off and `khipu` is a build with one of the patches |
| the same bytes | `python3 check.py same old new 20000` |
| nothing lost | `python3 check.py lost khipu 100000 20` |
| how it ends | `python3 check.py ends khipu 15`, with `KHIPU_WAY=4` for held |

All in `experiments/53-cheap-request-log/`. The measurement had the machine to itself, and every round ran all eight builds in turn.

## What a line costs

Processor time of the server for a request, µs, median and range of seven runs. The share is `1 - without / with`.

| | 1 connection | share | 16 connections | share |
|---|---|---|---|---|
| without the log | 21.7 (21.5–21.8) | | 42.4 (41.8–43.6) | |
| **as today** | 26.1 (25.5–26.3) | **16.7%** | 51.5 (50.9–52.1) | **17.6%** |
| made directly | 25.4 (25.1–25.6) | 14.2% | 51.3 (49.8–53.4) | 17.2% |
| together with those who wait | 25.6 (24.5–26.0) | 15.2% | 50.8 (50.1–52.2) | 16.4% |
| the same, at most 512 bytes in one write | 25.7 (24.5–26.0) | 15.3% | 51.1 (50.1–59.5) | 17.0% |
| made and not written | 22.1 (21.8–22.2) | 1.8% | 43.4 (42.4–44.8) | 2.3% |
| **held for 1 ms** | 22.7 (22.3–23.6) | **4.3%** | 43.6 (42.6–48.8) | **2.6%** |

Without the log, the build of `together.patch` took 21.6 and 43.2 µs, so 1.7% is within what two builds differ by.

- **The write is the cost.** Of the 4.4 µs with one connection it is 3.3, the difference between made directly and not written. With 16 connections it is 7.9 of 9.1.
- **Making the line is not.** The values, the date and the text of JSON were 0.7 µs with one connection, 2.7% of a request, and nothing that can be told from the noise with 16.
- **Threads hardly wait for each other.** The protocol expected that with 16 connections. If it were so, writing together with those who wait would have saved much of the 9.1 µs, and it saved 0.7. The same system call simply costs more than twice as much there. Why was not looked into.

## Against the threshold

| | asked | written at once, best | held for 1 ms |
|---|---|---|---|
| cost, 1 connection | at most 5% | 14.2%, no | 4.3%, yes |
| cost, 16 connections | at most 5% | 16.4%, no | 2.6%, yes |
| the same bytes | 10,000 requests | yes, 20,000 | yes, the line is made by the same code |
| nothing lost at SIGTERM | 100,000 requests | yes | no, not in this prototype |
| kept, if every promise holds | saves 5% of a request | 0.7 µs of 26.1, 2.7%, no | not asked, it breaks one |

`check.py same` sent 20,000 generated requests with control characters, quotes, characters of every length in UTF-8 and paths of up to 28 KB as JSON. The two builds wrote the same 18,420 lines but for the time and `ms`, whose text a test compared apart, and refused the same 1,580 requests. A request whose head is not UTF-8 is answered with a 400 and has no line, before and after.

`check.py lost` found every line of `together.patch` once, whole and in order: 100,000 requests over 32 connections, the same with a line of the program in each, 518,995 answers over 20 stops with SIGTERM, and 9,984 into a pipe that is read slowly.

## What holding loses

32 connections ask as fast as they can, about 40,000 to 80,000 requests a second, and the server is ended after 0.05 to 0.3 s, 15 times each way. Lost are the answers that a client has and the log has not:

| Ended by | as today, median | most | held, median | most |
|---|---|---|---|---|
| SIGTERM | 0 | 0 | 0 | 2 |
| SIGINT | 0 | 0 | 0 | 35 |
| `Process.exit` | 0 | 0 | 0 | 0 |
| SIGABRT, as when the program itself breaks | 2 | 14 | 20 | 76 |
| SIGKILL | 0 | 19 | 57 | 145 |

- **A kill loses the last millisecond or two** of request lines: 57 lines at this load, and at 1,000 requests a second about one. Every line before those is there, none is missing in the middle.
- **Today loses some too**, up to 19, the lines of workers that had answered and not yet written.
- **The losses at SIGTERM and SIGINT are the prototype's fault**, which did not wait for its thread at the end. A finished version has to, and must be checked again.


## What was not done

- **A helper process.** Lines in memory shared with a second process would outlive a SIGKILL of the server without a system call for each. It is a second process for every server with a log, it dies with the server when a container is killed, and it is far more than the 150 lines this was allowed.
- **Other systems and other ends.** The log went to a file on this machine. A pipe, a terminal and Linux, where a write may cost less, were not measured.
- **The system call itself.** No other call was tried in place of `write`.

## What would come next

A decision about one promise: today a line is with the system a few microseconds after its answer, and whoever gives that up for a millisecond gets most of the 17% back. The lines a program writes with `Log.info` need not change for it.

## The held lines, finished

The verdict above stands for the rule that was written first. This is the version that breaks the one promise and keeps the others, built so that the decision can be made with its real numbers. It was made on 24 December 2026: a few percent of the processor time of every request are worth more than the last lines before a `kill -9`, so the lines are held.

How it works, in `src/log.rs`:

- The line of a request is written as text into a buffer that all threads share. If the last write was more than about a millisecond ago, it is written at once, as before. Otherwise it is held, and a thread that has been asleep until then writes all there is every millisecond, until a millisecond passes with nothing to write.
- Only the lines of `Log.requests` are held. What the program logs, prints or reports as an error first writes what is held, so the order stays as it was.
- At 4 KB the thread that brings the next line writes the buffer itself, so a slow or stuck reader stops the server, as before, and the memory does not grow.
- A server that stops, a program that ends and a panic of Khipu write what is held. A terminal gets every line at once.

It adds 149 lines to `src/` and takes 44 away, with 128 lines of tests. The text of the date, which the prototype kept for a second, is made anew for each line: keeping it saved nothing that could be measured.

### What it costs

Base `main` at e227fe0, 09:05 to 09:36, the same commands as above. *Without* is the same build with the log turned off. The share is against that.

| | 1 connection | share | 16 connections | share |
|---|---|---|---|---|
| before, without | 20.7 (20.5–21.0) | | 41.0 (39.7–41.7) | |
| before | 25.3 (24.7–25.7) | 18.1% | 50.0 (49.3–50.6) | 18.0% |
| held, without | 20.7 (20.6–21.3) | | 40.4 (39.8–42.7) | |
| **held** | 21.6 (21.4–21.7) | **4.2%** | 42.5 (41.7–43.8) | **4.9%** |

Both are under 5%, but not by much. An earlier build of the same design, which still kept the date, had 5.7% and 3.2% in a run of its own at 07:00, so the honest figure is about 5%, from 18.

`/hello` without the log, nine runs: 6.6 µs (6.6–6.7) before and 6.6 (6.5–6.6) now.

As a user of the server would see it, `python3 people.py 7 day,notes before-,before,held`, where each connection asks from a process of its own. Requests a second and processor time for each:

| | before | | held | | time |
|---|---|---|---|---|---|
| the day, 1 | 17,823 a second | 25.1 µs | 18,297 a second | 21.1 µs | 1.19× less |
| the day, 16 | 46,142 (33,430–48,060) | 64.0 µs | 51,304 (42,167–55,333) | 56.9 µs | 1.12× less |
| `/api/notes`, 1 | 12,580 | 31.6 µs | 12,855 | 29.2 µs | 1.08× less |
| `/api/notes`, 16 | 52,466 | 67.4 µs | 53,836 | 57.8 µs | 1.17× less |

The requests a second grow by 2 to 3%, since the line is written after the answer and Postgres and the client share the machine. The 11% of the day with 16 connections are inside its range. What is gained is processor time.

### What each end loses

`python3 check.py ends khipu 15`: 32 connections as fast as they can, about 100,000 requests a second, 15 ends of each kind. Lines of answers that a client has and the log has not:

| Ended by | before, median | most | held, median | most |
|---|---|---|---|---|
| SIGTERM | 0 | 0 | 0 | 0 |
| SIGINT | 0 | 0 | 0 | 0 |
| `Process.exit` | 0 | 0 | 0 | 0 |
| a run-time error in a task | 5 | 19 | 9 | 20 |
| a panic of Khipu | | | 4 | 14 |
| SIGABRT | 11 | 17 | 10 | 21 |
| SIGKILL | 12 | 15 | 8 | 24 |

At this load the 4 KB are full before the millisecond is over, so a kill loses hardly more than before. In the run at 07:00 it was 74 lines at most. The difference is larger on a server with less to do: with 1,000 requests a second it is the last line or two, where before it was almost always none. The panic was tried with the earlier build, and with a request that panics put in on purpose.

### What else was checked

- `check.py same`: the same 18,420 lines for 20,000 generated requests as `main`, but for the time and `ms`.
- `check.py lost`: 100,000 requests over 32 connections, the same with a line of the program in each, 647,983 answers over 20 stops with SIGTERM and 9,984 into a slow pipe. Every line once, whole and in order.
- `check.py rest`: none of 500 lines came to a terminal later than 0.5 ms after the answer. After 2,000 requests an idle server woke 97 times in 5 seconds, 96 before, which is its own clock. With a closed pipe 96,000 requests took it from 7.3 to 15.5 MB, 7.1 to 15.0 before. With a full pipe that nobody reads all 64 connections wait, at 7.2 MB, 7.1 before.
- A test stops a busy server with SIGTERM, SIGINT and `Process.exit` and compares every line, those the handler logs and prints among them. It fails when the end does not wait for held lines, and when `print` does not write them first.

### What is not covered

- **Two programs that write into one full pipe.** Several lines go in one write of up to about 4 KB or a little more. A system promises to keep only a short write whole, 512 bytes on macOS and 4,096 on Linux, so when the pipe is full the lines of the other program can come in between. A single line was short enough for that before.
- **SIGHUP and SIGQUIT** end a server without a word, as before, and now lose what is held like SIGKILL.
- **Linux** was not measured.
