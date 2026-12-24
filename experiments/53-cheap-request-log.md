# Experiment 53: a cheap line for each request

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
