# Experiment 24 — a task takes only what it reaches

## Context

Experiment 15 asked whether a GPU could run tasks faster than the thread pool and found that nine tenths of the thread pool's time was `spawn`. A task may read the globals of the module its function was written in, so `pack` in `src/task.rs` copies them, and it copies all of them: every function, struct and value of the program and of the standard library, whether the task names them or not. That was measured at about 29 µs a task and about 190 KB for each task that waits. A trial that left out what the task's code cannot reach took the same program from 2,859 to 314 ms. It was not meant to be merged, since it lost the globals of a function passed as an argument.

This experiment does it properly and measures what is left.

## Hypothesis and threshold, written before anything was measured

A task that gets only the globals it can reach is cheaper to start and to keep, and no program can tell.

- **Time.** `small.kp`: 100,000 tasks of `crunch` with 1,000 iterations, the program of Experiment 15, as a whole process. At least 5× faster than `main`.
- **Memory.** Peak memory for each waiting task, taken as the difference between a run with 4,000 tasks and a run with none. Twice: `parked.kp`, where every task has started and waits on a channel, and `queued.kp`, where every worker is busy and the tasks wait to start. Both at least 5× smaller.
- **Output.** Every program prints what it prints today, errors included: the test suite, the examples, and generated programs run by both binaries.

All of them are needed for a yes. A program whose output differs is a no whatever the numbers say.

## Verdict

**Two of the three lines hold and the third does not, so by its own rule this is not a yes.** Time and output hold: 100,000 small tasks take 292 ms instead of 3,237, 11.1× less, and no program was found whose output changes, apart from those where `main` gives a wrong answer that is corrected here.

Memory: yes for a task that has not started, 7.1× less. For a task that has started and waits, the measurement as written above says 3.9×, under the 5× asked for. The reason is the run with no tasks: it starts no workers, and ten workers with a library each are 35 MB that the subtraction then puts on 4,000 tasks. Between 100 and 20,000 tasks, where the workers are in both runs, a waiting task goes from 45 to 5.6 KB, 8× less. That second measurement was chosen after seeing the first, which is why it does not change the line above.

The change is worth merging all the same: nothing measured got worse except a call from the bytecode to a compiled function, by about 4 ns, and that pays for a wrong answer described below.

## What was built

Five commits change the source, in `src/task.rs`, `src/compiler.rs`, `src/gc.rs`, `src/native.rs` and `src/http/server.rs`, with one-line changes in `src/kernel.rs`, `src/value.rs` and `src/vm.rs`.

**The compiler writes down which globals a function names.** Every slot of a global is handed out in one place, `Compiler::global`, which adds it to `Proto::globals` of the function being compiled. A list made from the finished bytecode, as in the trial, would have had to know every instruction that holds a slot, and to be told about each new one.

**`pack` follows values, not code.** A function met anywhere in what is being copied goes into a queue. For each one, `pack` copies the values of the globals its list names, and those can hold more functions. So a function in an argument, in a captured variable, in a record in a list, in a method, or in another module is found the same way, because it is a value that is being copied. Recursion and cycles end because each global of each module is taken once. Nothing about what a function reaches in the end is kept between spawns: it depends on what the globals hold at that moment. What is kept is the list of each function, with its packed code.

**The names are shared.** A copy keeps the name of every global, so that `'x' is not defined` still names it, but all copies share one list of names through an `Arc`.

**Who else reads globals.** Three places read a global that no instruction names:

- The HTTP server looks up the struct `Request` in the handler's globals to make the request. It now packs that struct beside the handler.
- The kernel of a loop is bound to `range`, `len` and `push` even if the loop calls none of them, and compiles again when one is missing. Two tasks with the same loop, one of which passed a function that uses `len`, would have made a worker compile the loop at every change. The compiler adds the three to every function with a loop.
- A kernel that returns a struct looks for it by name. The function that builds the struct names it too, so nothing had to be done, and a test holds that.

**Nothing is refused that was not refused before.** The reference says that every value can be sent, and `pack` has no error to give, so there is no case where a global that is left out could have stopped a `spawn`. A channel or a database handle in a global the task does not use is no longer kept open by the task.

**The collector counts a module's globals by the room they take.** Without this `steady.kp`, which starts one task after another, went from 18 to over 40 MB when it was first run. A finished task leaves its globals and functions holding each other, and they wait for the collector, which comes after 32,768 new objects. A task used to bring every function of the library, so that number was reached quickly. Now it brings a few, and thousands of finished tasks waited, each with some 3 KB of places for globals. Those places now count.

**Code is handed on as it came.** A task that spawned its own function had the code copied again at every step, and both caches kept every copy. A chain of 4,000 such tasks took 2.2 GB and takes 21 MB, and one of 100,000 takes 27 MB.

**A compiled function is checked against the globals it is run with.** This is a wrong answer that `main` has today, and the paragraph above would have made it more common. A function that calls another through a global is compiled with the one it finds there. Two copies of it, made before and after that global changed, share their code on the thread that receives them, and the second ran what was compiled for the first:

```text
let pick = double
fn apply_pick(n: number) -> number { return pick(n) }
send(copies, apply_pick)
pick = triple
send(copies, apply_pick)
```

After many calls of the first copy, the second one doubled as well. A loop already had a check for this and a call did not. It was found late, by reading: the generated programs described below call each function too few times to compile it, and with two workers each sending a copy, `main` was right and this branch was wrong until the check was added. The check costs about 4 ns a call from the bytecode: 5 million calls of `n + 1` go from 196 to 217 ms, and a function that calls three others shows no difference.

**A range is written out when the task starts.** `range(3000000)` as an argument was copied as three million values. It now crosses as its two ends and becomes a list of numbers in the worker. Keeping it a range there as well was tried: it takes no memory, but a loop's kernel accepts a list and not a range, and `range_loop.kp`, which goes over the numbers 200 times, went from 15 to 125 ms.

## How it was measured

| | |
|---|---|
| date | 2026-12-23 |
| cpu | Apple M5, 10 cores, 16 GB |
| os | macOS 27.2 |
| before | `main` at 4020b1a |
| after | the last commit of this branch that changes `src/` |

```
E=experiments/24-spawn-what-it-reaches
python3 $E/measure.py before after time 7 $E/small.kp $E/send_struct.kp
python3 $E/measure.py before after memory 7 $E/parked.kp $E/queued.kp
python3 $E/measure.py before after time 7 $E/range.kp $E/range_loop.kp
python3 $E/serve.py before after /hello 7
TASKS=20000 /usr/bin/time -l before $E/parked.kp
LINKS=4000 /usr/bin/time -l before $E/chain.kp
/usr/bin/time -l before $E/steady.kp
```

`before` and `after` are release builds of `khipu`. The two run in turn, seven times each after one run that is not counted. Tables give the median and the range. `outputs equal` in the script's answer compares what both printed. Other heavy work was kept off the machine by a lock.

## The numbers

The three lines that decide:

| | Before | After | |
|---|---|---|---|
| `small.kp`, whole process | 3,237 ms (3,122–3,846) | 292 ms (252–329) | 11.1× |
| `queued.kp`, a task waiting to start | 56.0 KB (52.3–57.9) | 7.84 KB (3.73–9.59) | 7.1× |
| `parked.kp`, a task waiting on a channel | 54.1 KB (52.5–56.2) | 14.0 KB (13.1–14.4) | **3.9×** |

`queued.kp` spreads widely after the change because the whole difference is only some 30 MB, and what the 64 tasks that hold the workers use differs from run to run by a few.

Peak memory of `parked.kp` by number of tasks, one run each. This is the footprint `time -l` reports, since the resident size of the largest runs came out too small when the system compressed some of it:

| Tasks | Before | After |
|---|---|---|
| 0 | 6.1 MB | 6.1 MB |
| 100 | 49.0 MB | 41.5 MB |
| 4,000 | 216 MB | 58.0 MB |
| 12,000 | 544 MB | 104 MB |
| 20,000 | 922 MB | 151 MB |
| 50,000 | not run | 305 MB |

Experiment 15 gave 190 KB a task where this one finds 45. Its number is from a program in which tasks spawn tasks, and there most of the memory was the code copied at every step.

What was not part of the hypothesis:

| | Before | After | |
|---|---|---|---|
| `send_struct.kp`: 20,000 structs with a method sent and received | 890 ms (876–931) | 25.0 ms (24.6–26.8) | 35.6× |
| `range.kp`: `range(3000000)` given to one task | 38.1 ms (37.6–39.9) | 9.32 ms (9.10–9.60) | 4.1× |
| the same, peak memory | 169 MB | 31.2 MB | 5.4× |
| `range_loop.kp`: a range of 10,000 read 200 times by each of 16 tasks | 17.2 ms (16.8–18.0) | 16.4 ms (16.1–17.6) | no difference |
| `chain.kp`: 4,000 tasks, each spawning the next, peak memory | 2,237 MB | 21.2 MB | 105× |
| `steady.kp`: 200,000 tasks, one at a time, two runs | 10.9 s both, 27 and 28 MB | 1.44 and 1.41 s, 13 and 11 MB | 7.6× |

A struct carries its methods, a method is a function, and a function carried every global of its module. So `send` paid what `spawn` paid whenever the value held a struct with a method.

The HTTP server copies its handler once for each of its workers when it starts and never again, so no gain was expected there and the question was whether anything is lost. `wrk -t2 -c50 -d3s`, requests a second:

| | Before | After |
|---|---|---|
| `/hello` | 129,658 (120,804–133,393) | 131,850 (127,621–134,631) |
| `/json` | 128,509 (126,826–130,211) | 127,070 (125,687–128,485) |
| peak memory, `/hello` | 77.0 MB | 73.9 MB |

The ranges overlap on both paths, so nothing is lost and nothing gained.

## Does every program still print the same

- The library's own tests, with eleven new ones. Without the change to the HTTP server nine of the tests that were there fail. Without `range`, `len` and `push` the new test that counts compilations fails.
- 2,000 generated programs, run by both binaries, comparing what they print, their errors and their exit status. Each has 6 to 22 globals drawn from numbers, lists that share a list or hold themselves, records with functions, structs with methods, enums, closures over a variable, functions that call each other, contracts, functions that change a global, names defined only later, and two imported modules with state. Between 2 and 6 tasks start in nine ways: by name, as a literal, with a function, a struct or a record as an argument, from another task, or sending a function back. After each `spawn` the program changes some of what the task has a copy of. 1,974 print the same. In the other 26 several tasks fail.
- 499 programs of a second kind, which rebind functions between spawns, pass functions from task to task and call each 1,500 times. They are compared with `main` plus the check on compiled functions, since `main` alone is wrong on some. All print the same. The same generator finds 2 different among 59 on this branch without the check.
- 300 recordings of programs of the first kind, half made by each binary, replayed by the new one: every replay prints what the recording did.

Where several tasks of a program fail, the first to fail ends it, and which is first is a race in both binaries. Tasks start sooner now, so another can win. For those programs each task was run alone, and its error is the same. The two generators are not in the repository.

## What this does not show

- A task that names a part of the library gets all of that part. `Json.parse` reads the global `Json`, and with it come its functions and what they use. For `Http` that is a good deal more than for `Json`.
- A list of numbers that is not a range is still copied one value at a time, 32 bytes each on the way.
- The 35 MB for the first ten workers are the standard library compiled once in each. That is Experiment 25.
- Only this machine, and only macOS.

## What would come next

1. Of the 5.6 KB of a waiting task, about 3 are places for globals it does not have: a function finds a global by its number, and the numbers count the whole library. Numbering a module's own globals apart from the library's would remove most of it.
2. Kernels that take a range, so that a range can stay one in a task and in a variable of the main program.
3. Lists of numbers copied as one block.
4. Experiment 15 said its item should be measured again after this. Against its trial the GPU was 4.4× faster, under the line it had set.
