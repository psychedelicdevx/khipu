# Experiment 47 — a program is saved to a file and continues later

## Context

From "Cheap and worth having alone" in [Experiment 39](39-cannot-be-killed.md):

> **Save a program to a file and continue it later.** It is the part with one process: the packing (`src/vm/save.rs`, 730 lines), a stop of all workers, and a way to refuse what cannot be saved.

There, three processes held the state of a program for each other, and that was a no, because everything that waited in a channel was held three times. One process that wrote its state to a file and was started again from it gave the right answer after 185 kills, at 1.00 to 1.32× the time and 1.70× for one program. The file was not forced to the disk, a damaged one crashed the process, and `--keep` was an environment variable of a prototype.

The question is whether that part alone is worth having.

**Who would use it.** Someone with a computation of hours on a laptop that is closed, a machine that restarts for updates, or a rented one that can be taken away at any time. Today such a program is written with its own checkpoints: what to save, when, how to find the place again. A program that only computes, reads, prints and adds to files needs none of that if the language can do it. A server is not such a program, and neither is one that talks to a database: those have their state elsewhere already.

## Hypothesis and threshold

Written before anything was measured.

**It is worth having** if all of these hold. Any one that fails makes it a no, with the design and the numbers kept.

| | What | Limit |
|---|---|---|
| 1 | Time of each program below, about a minute long and saved every five seconds, against the same file under the unchanged `khipu` | at most 1.05× |
| 2 | Time between two saves in those programs | never more than 10 s, so a kill never costs more than that |
| 3 | Kills with SIGKILL at random moments, during the saving included, over all programs together | 1,000, with no wrong output, no line twice or missing, and no wrong exit code |
| 4 | How long a save stops a program that holds 50 MB: numbers, structs, lists | at most 50 ms at the median, each |
| 5 | A file from another version of Khipu, another program, or a damaged one | refused with a message that says which |
| 6 | 10,000 changed files with a wrong checksum, and 10,000 where the checksum was put right again | none crashes the process |
| 7 | Rust added to `src/`, without tests | about 1,000 lines |
| 8 | Programs that run without it | no benchmark slower by more than 3% |

| Program | What it is | What it tries |
|---|---|---|
| `primes.kp` | counts primes in blocks of a million | functions that are native code from end to end and change lists |
| `steps.kp` | ten seeds with 1.5 billion steps each | one turn of the outer loop is longer than the time between two saves |
| `words.kp` | makes pages of words and counts them | strings, structs, closures and lists, all in bytecode |
| `tree.kp` | `fib(48)`, then trees of 131,071 structs built and added up | one call that takes most of the minute in native code; deep calls |
| `tasks.kp` | eight tasks that get work through a channel | several threads that have to stop at one moment |
| `live.kp` | holds 50 MB and changes a little of it | row 4 only |

The counts may be changed once, so that the ordinary `khipu` takes about a minute, and nothing else of the programs.

Small programs made by a generator, with tasks, channels, closures, structs, cycles, lists held under two names and errors on the way, are killed after every single save, with a save at every point where one is possible, and compared with an undisturbed run.

**Expected.** Rows 3, 5 and 6 are work and not a question. Row 1 is the open one: a function in native code cannot be left in the middle, and the prototype ran the top level as a task, whose functions are not native code at all, so `tree` and `primes` could be many times slower. Row 4 is near its border for structs: 100,000 of them took 3 ms to save, and 50 MB is several times that.

## What is promised about the outside

Decided before building, since this is where it breaks.

After a kill the program goes back to its last save and does the work since then again. For each kind of touch the question is what the world has seen in between.

| Touch | What happens |
|---|---|
| **`print`** | Everything printed is kept in the file. A program that continues prints it all again from the first line, and then goes on. So the output of the run that reaches the end is the whole output, once, whether it goes to a terminal, a pipe or a file with `>`. |
| **`File.append`** | What is added is held back until the state that added it is on the disk, together with the length the file had. A program that continues looks at the file, and adds what is still missing. If something else is there than what it was about to write, it stops and says so. Nothing is ever cut off or overwritten. |
| **reading a file, a folder, the environment, the arguments** | Read as usual, and read again if that part is done again. A file the program added to is read after what was held back has been written. |
| **the clock, random numbers** | Asked again, and the answer may be another one. Nothing that depended on the first has left the program, except lines on a screen, and those are printed anew. |
| **the log** | Goes to standard error as it happens, and is not repeated. |
| **everything else**: the network, databases, servers, input from the keyboard, writing and deleting whole files, limits and counters | Refused before the first line runs, with the name and the line. |

Output that is printed again looks odd in a terminal, and is the only rule that holds for all three places. The other candidate was to print only what is missing. A file can be asked how long it is, but after `>` the shell has emptied it, and a pipe or a terminal cannot be asked at all, so a line could be lost or shown twice.

Writing a whole file could be held back like `File.append`, and deleting one too. They are left out because the program would go on without knowing whether it worked. A result can be printed or appended.

**A power cut.** The new state is written beside the old one, forced to the disk, and then renamed over it, and the folder is forced too. What was appended is forced before the state that no longer holds it takes the old one's place. So after a power cut there is one whole state, the last or the one before.

## What was built

`khipu --keep state.khs main.kp`. If `state.khs` does not exist, the program starts and is saved to it, at the start and every five seconds. If it exists, the program continues. One command for both, because the person who starts it again after a crash, or the script that does, does not know how far it came. A second word such as `khipu continue` would have to be used in the right one of two cases, and the wrong one would lose the work or fail. The rules for a program are in [the reference](../reference/09-errors.md#keeping-a-program), the design in [Keeping a program](../internals/keep.md).

Two things differ from the plan above:

- **A program that has ended stays in the file.** The first build deleted the file at the end. A process killed after that, and before it was gone itself, looked like one that had never run, and the next one did everything again: the kills at every save found it. Now the same command prints the output again, ends with the same status, and says how to run the program anew.
- **`Log` can write a line twice**, as said above, and a warning about tasks still running is not repeated for a program that has ended.

## Results

Apple M5, 24 December 2026, against `main` at 7bcb470 unless a table says otherwise.

| | What | Limit | Result | |
|---|---|---|---|---|
| 1 | time of a kept program | 1.05× | 0.87 to 1.01× | holds |
| 2 | time between two saves | 10 s | 5.0 s | holds |
| 3 | 1,000 kills at random moments | none wrong | 2,185, none wrong | holds |
| 4 | a program with 50 MB stands still | 50 ms | 3.8 ms numbers, 6.6 ms structs, 4.9 ms lists | holds |
| 5 | a file that does not fit | refused, saying why | it does | holds |
| 6 | 10,000 + 10,000 changed files | no crash | 15,600 + 15,600, no crash | holds |
| 7 | lines in `src/` | about 1,000 | 2,415 | **fails** |
| 8 | programs without `--keep` | 1.03× | 0.991 to 1.008× | holds |

| Program | `khipu` | `--keep` | | Between saves, at most | Stands still, median |
|---|---|---|---|---|---|
| `primes` | 53.86 s (53.67 to 54.58) | 53.74 s (53.64 to 54.18) | 0.998× | 5.0 s | 0.15 ms |
| `steps` | 53.66 s | 53.47 s | 0.996× | 5.0 s | 0.19 ms |
| `words` | 54.78 s (53.98 to 56.12) | 54.69 s (54.34 to 54.98) | 0.998× | 5.0 s | 0.22 ms |
| `tree` | 41.67 s (41.65 to 41.83) | 42.20 s (42.14 to 42.34) | 1.013× | 5.0 s | 0.05 ms |
| `tasks` | 63.35 s (56.65 to 63.58) | 55.08 s (54.48 to 55.62) | 0.869× | 5.0 s | 0.26 ms |

The two runs of a pair followed each other. `steps` is one pair with the last build. The times of the other four are three pairs each, made with a build from before the late saves were mended (see below) and against `main` at 6164290; the last build ran `primes` once more in 53.53 s and `tree` in 42.20 s, and their last two columns are from those runs. `words` and `tasks` were not timed again, so theirs are from the older build. That `tasks` is faster with `--keep` is not a gain: the range of the plain runs is 12% wide.

| `live`, saved every 0.3 s | `khipu` | `--keep` | | Stands still, median | Whole save, median |
|---|---|---|---|---|---|
| numbers | 0.68 s | 0.69 s | 1.01× | 3.8 ms (0.1 to 7.5) | 33 ms |
| structs | 4.72 s | 4.90 s | 1.04× | 6.6 ms (0.1 to 6.8) | 22 ms |
| lists | 4.78 s | 4.88 s | 1.02× | 4.9 ms (0.1 to 5.2) | 20 ms |

One pair each; three pairs with the earlier build gave 4.1, 6.7 and 5.1 ms. `numbers` ends after two saves, one of them before the 50 MB are there, so its longest, 7.5 ms, is the honest number.

Without `--keep`, the 20 programs in `benchmarks/`, the servers left out, take between 0.991 and 1.008× the time, medians of 2,235 pairs in turn. The instructions that the processor counts say the same, between 0.993 and 1.008× for 19 of them. `parallel` depends on how its eight tasks meet, and one build alone goes from 60 to 97 million; over 60 runs each the medians are 86.5 and 85.6 million for `main` twice and 82.7 for this build. Its time is 1.008×.

### Kills

| Test | Programs | Kills | Wrong |
|---|---|---|---|
| `random_kills.py`: the five programs of the threshold, killed after 0.02 to 2 s, saved up to fifty times a second | 5 | 2,185, of them 175 during a save | 0 |
| `points.py`: generated programs, saved at every point where it is possible and killed at every second or third save: before the new file takes the old one's place, before the text for `File.append` is written, and after | 400 | 90,348 | 0 |
| `loops.py`: generated loops, one in another, in functions, tasks and at the top | 77 | 329 | 0 |
| `woven.py`: the generated programs of [Experiment 31](31-weave-copies.md), whose tasks run one loop together | 300 | 2,187 | 0 |

Compared are the output, the errors, the exit code and the file the program adds to. These counts are for the last build. The builds before it had gone through 400 other programs of `points.py`, with nothing wrong after the faults below were mended. 23 more programs of `loops.py` took over 6 s and were left out. `tree` did not end within nine minutes of kills, 514 of them without a wrong line; the machine was busy with other work. In a second run, less busy but not idle, it ended after 68 with the right output. That the load made the difference is likely and was not tested.

### Changed files

Six rounds of 60 states of generated programs, each changed 2,600 times without the checksum and 2,600 times with it computed again.

| | Checksum wrong | Checksum right |
|---|---|---|
| damaged | 15,167 | 11,540 |
| does not hold a kept program | 354 | |
| kept by another build | 79 | 19 |
| belongs to another program | | 1,025 |
| started in another folder | | 70 |
| went on | 0 | 2,945 |
| crashed | **0** | **0** |

One more ran for over 3 s and was stopped; a program whose variables were changed may well do that. A changed file whose checksum fits can make a program compute something else. It cannot make it do what its code does not say.

## What went wrong on the way

- **A save that came too late.** In the first timing, `primes` and `tree` went 27.5 and 28.7 s between two saves, where 10 was the limit. A turn ends after 1,024 steps, and one step can be a call into native code that takes 3 ms, so a program came to rest seconds after it was asked. On top of that the waiting counted as time lost, and the pause before the next save is twenty times that. Now a call that returns from native code or from a built-in ends the turn when a save is wanted, and only the time a program stands still counts.
- **A program that ran for ever.** One that reads a file it has just added to asks for a save and has to stop for it. The loop of the main program went round without stopping, at a full core. At least 12 of 120 generated programs hung. The test that found it had no time limit and held up everything else on the machine for 15 minutes; every run has one now.
- **Two at once.** A new state file was locked only with the first save, so two processes started in the same moment both ran.
- **A crash from a changed file.** The built-ins that only the library calls do not count their arguments, since the library is right. In one of about 20,000 files with a corrected checksum such a built-in stood in the place of another and was called with one argument too few. The built-ins are no longer read from the file at all, except where a program has replaced one.
- **Tests that were wrong.** `primes.kp` named a parameter `from`, which is a keyword. Loops whose tasks fail at the same moment report whichever came first, under the unchanged `khipu` too: 4 to 13 different outputs in 40 runs, so there only the output and the exit code are compared. Three programs were first reported as endless because each of their thousands of steps was saved on a machine with a load of 40; after 15 s of kills a program is now left to finish and compared then.
- **Runs that do not count.** One set of kills was cut off when work stopped for the night, and four quick timings were made while other work ran on the machine. Neither is used here. The first timing of row 8 is void as well: the script gave both builds paths that did not exist, and compared how fast they said so. It showed because `fib` took as long as an empty program.

## What could be cut

2,415 lines were added to `src/`, more than twice the limit of row 7. Each part can go alone. The counts are from the functions that would disappear and are good to about a tenth.

| Without | Lines saved | What it no longer does |
|---|---|---|
| tasks and channels | 280 | a program with `spawn` is refused |
| leaving a loop or a function in native code | 250 | a save waits until a loop is over, so one long loop is never saved in the middle; or programs run as bytecode under `--keep`, and `primes`, `steps` and `tree` are many times slower |
| the check of frames against the code (`stands`) | 140 | a file changed on purpose can crash the process; damage is still found by the checksum |
| `File.append` | 120 | only `print` brings results out |
| the refusal before the first line | 60 | a program with `Http` in its last line is stopped there, after hours |
| modules | 40 | a program in several files is refused |

All of them together leave about 1,525. **There is no version under 1,000 lines that still continues ordinary programs rightly.** What stays is the core: every kind of value and frame to bytes and back (about 740), the state file with its checks, the lock and the atomic exchange, and the parts of the virtual machine that let the main program stop. That core would refuse tasks and hang on to its last save through every long loop, and it is still half as large again as the limit.

Something else would be small: a function that writes one value to a file and exchanges it in one step, and one that reads it back, perhaps 150 lines. It continues nothing by itself. It makes the checkpoints that people write by hand today safe and short.

## Decision

By the rule written before measuring, a **no**: row 7 fails, 2,415 lines where about 1,000 were asked. What was asked of the behaviour holds, at a cost in time that does not show, and it is built and tested to the end on its branch. The price is the size, and that every new instruction, kind of value and built-in from now on has to say what it means for a save.
