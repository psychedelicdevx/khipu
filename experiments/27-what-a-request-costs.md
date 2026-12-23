# Experiment 27 — what a request costs

## Hypothesis and threshold, written before anything was measured

From ROADMAP.md, Experimental phase 2:

> The profiler steers the search: a loop that runs the suite under a sampling profiler, takes the hottest function in the runtime, tries a rewrite of it, and keeps the rewrite only if the suite still passes and the benchmark gains more than its run-to-run spread, then goes again until a budget of attempts or a target is reached. [...] a thesis if the kept changes add up to 1.3× on any of the six without a loss elsewhere, and a result worth keeping either way if the log names a hot spot nobody had looked at.

Here the loop is run on the HTTP server and not on the six benchmarks: `/hello` and `/json` of `benchmarks/http/server.kp`.

**The number.** CPU time of the server process, user and system, divided by the requests it answered, under `wrk -t2 -c32`. Requests per second are reported beside it and do not decide, since `wrk` runs on the same ten cores.

**The thesis stands** if the kept changes together take that number down by 1.3× on `/hello` or on `/json`, final binary against the base in one interleaved run, with no loss elsewhere: the other route, `/file`, 100 connections, one connection, and start-up of an empty program must not be worse by more than their spread.

**An attempt is kept** if in nine interleaved runs of two seconds each, against the binary with the attempts kept so far, all its runs on one of the two routes lie below all runs of the other binary, the other route is not worse by more than the spread, and the tests of the HTTP server and the log pass. Otherwise it is reverted. Both kinds are logged with their numbers. The budget is eight attempts.

**The judge is fixed**: `experiments/27-what-a-request-costs/load.py`, the server program and the tests are not changed to make an attempt pass.
