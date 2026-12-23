# Experiment 41 — a string is one block of memory, and a finished list gives back its unused room

**Verdict: no, for both.**

- **Strings.** Built and measured. The six programs that keep strings take 9% less memory as the median where 15% was asked for, and none of nine programs is 1.1× faster; the best is 1.08×. The `strings` benchmark is 4% slower. The change is kept as a patch and not in `src/`.
- **Lists.** Not built. The unused room that takes real memory is 9% of the heap as the median of four programs, and 17% at most.
- **Found on the way.** A template asks for 24 bytes for each part it computes, and most parts are shorter. With 8 the same six programs take 11% less memory, more than one block saves, for one number changed. But a program that keeps strings with parts of 21 characters is then 1.29× slower and takes 12% more. Not kept either.

Nothing in `src/` is changed.

## Context

Experiment 33 counted what the heap of a program is made of and found two kinds of waste it did not follow up:

- **A string is two blocks.** `Value::Str` is an `Rc<String>`: a block with two counts, a pointer, a length and a capacity, and a second block with the text. One block instead of two would save about a fifth of the bytes of the values in three of four servers.
- **A list keeps the room it grew into.** A buffer doubles when it is full, so up to half of it is empty. In `lists`, `matrix`, `sieve` and `orders` that was 24 to 43% of the heap.

Experiment 5 weighed `Rc<str>` for speed and did not build it: it cannot grow, so `s = s + x` would copy the whole string each time, 155 times slower at 80,000 appends. It also makes a pointer of two words, which does not fit in a `Value` of 16 bytes beside its tag.

The question: what do programs with many strings gain in memory and time from one block, and what does a list gain from giving back its room?

Records and structs are left alone.

## Hypothesis and thresholds, written before anything was measured

One block saves an allocation and at least 16 bytes for every string, and a string being appended to can keep room at its end in the same block. A list can give back its room when a collection finds it.

The programs are in `experiments/41-string-in-one-block`, written for this, but for `words` and `json`, which come from experiment 28.

| Group | Programs |
|---|---|
| keep strings | `lines`, `readings`, `orders`, `people`, `names`, and `examples/web/server.kp` with 20,000 notes posted |
| make strings and drop them | `words`, `json`, `slugs`, `append` |
| keep lists | `groups`, `tags`, `filtered`, `one_list` |

**Strings are kept in one block** if all of these hold:

1. The peak memory of the six programs that keep strings, less that of an empty program, falls by at least **15%** as the median.
2. At least **two** of the nine string programs that run to an end take at least **1.1×** less time.
3. No program of the suite in `benchmarks/`, no string program here and neither page of `benchmarks/http/server.kp` is slower beyond its spread: the two ranges do not overlap, or the median is more than 3% worse in two runs of the comparison.
4. `append`, a string built from 1,000,000 appends, stays linear: twice the appends take at most 2.5 times as long.

**Lists give back their room** if all of these hold:

1. The peak memory of the four programs that keep lists, less that of an empty program, falls by at least **15%** as the median.
2. The third line above, with the list programs in place of the string programs.

The two are judged separately. Before either is built, its ceiling is taken: the bytes by the sizes the allocator really gives, and for strings the time of a model outside Khipu. What cannot pass by its ceiling is not built.

What I expect: strings pass on memory, and on time in programs that make many strings through built-ins. Lists do not pass, since the unused end of a large buffer was never touched and so takes no memory, and small lists have little of it.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 904897e |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/41-string-in-one-block
rustc --edition 2024 -O -C codegen-units=1 -C panic=abort -o model $E/model.rs && ./model
rustc --edition 2024 -O -C codegen-units=1 -o shrink $E/shrink.rs && ./shrink
python3 $E/ceiling.py counting $E/lines.kp ... $E/one_list.kp
python3 $E/generated.py main one 300
python3 $E/measure.py programs 9 main,two8,one,one8 $E/*.kp
python3 $E/measure.py suite 9 main,two8,one,one8
python3 $E/measure.py pages 5 main,two8,one,one8
python3 $E/measure.py notes 4 main,two8,one,one8
python3 $E/measure.py appends 5 main,two8,one,one8
python3 $E/measure.py programs 9 main,two8 $E/room/*.kp
```

| Build | What it is |
|---|---|
| `main` | the base |
| `one` | the base with `one-block.patch` |
| `two8` | the base with 8 bytes in place of 24 for each computed part of a template |
| `one8` | both |
| `counting` | the base with `counting.patch`, an allocator that keeps the sizes of what is alive |

The builds take turns, each round starts with another one, and one round before the first is not counted. Tables give the median and the range. Memory is the peak of the process less that of an empty program, 3.4 MB. Other work was kept off the machine by a lock while these ran, but not while the ceilings were taken, which are counts, nor for `shrink`.

## Strings: the ceiling

**Bytes.** On this machine the allocator gives blocks in steps of 16 bytes up to 128, and in four steps for each doubling after that. A string is a block of 40 bytes that takes 48, and a second one for the text. In one block it is 16 bytes, a count, the room and the length, and then the text. So one block saves 32 bytes for a short string, whatever its length.

Three layouts were counted at the largest heap of each program, by the room each string has now. `inline` keeps text of up to 30 bytes inside the block of the counts and the rest as today. It needs no `unsafe`, which is why it was tried.

| | Heap, KB | Strings | Room for text, median | Strings are | `inline` saves | One block saves |
|---|---|---|---|---|---|---|
| `lines` | 45,890 | 120,021 | 47 | 38.8% | 0% | 10.2% |
| `readings` | 35,498 | 238,672 | 13 | 45.5% | 13.9% | 21.0% |
| `orders` | 41,637 | 199,486 | 33 | 63.5% | 0% | 11.2% |
| `people` | 41,394 | 21 | | 0% | 0% | 0% |
| `names` | 39,259 | 395,545 | 29 | 78.7% | 31.5% | 31.5% |

`people` is at its largest while the JSON is still a tree of the parser's, before any string of Khipu's exists. The heap of `words`, `json`, `slugs` and `append` holds few strings, and saves at most 5%.

By this count the median of the five is 11%, under the 15%, and the rule above says not to build then. It was built all the same, against that rule, because the change was small, because the count leaves out what the allocator does with freed blocks, and because the time could only be known in part from a model.

**Time.** `model.rs` makes, joins, compares, cuts, shares and drops 40,000 strings in each layout. Nanoseconds for one, median of 21 rounds, `two` being the layout of today:

| | 16 bytes: `two` | `inline` | `one` | 96 bytes: `two` | `inline` | `one` |
|---|---|---|---|---|---|---|
| make and keep | 14.2 | 9.8 | 8.8 | 14.4 | 16.3 | 8.8 |
| make and drop | 23.5 | 14.6 | 14.6 | 24.4 | 26.1 | 15.2 |
| take over a finished `String` | 14.0 | 23.5 | 22.0 | 13.6 | 14.2 | 23.4 |
| join two halves | 17.5 | 11.5 | 10.5 | 20.2 | 20.8 | 13.6 |
| cut half out | 14.2 | 14.6 | 8.6 | 15.7 | 17.7 | 10.8 |
| compare two | 1.3 | 12.6 | 1.2 | 3.0 | 2.9 | 2.8 |
| share | 0.8 | 0.8 | 0.8 | 0.8 | 0.8 | 0.8 |
| drop | 9.3 | 5.2 | 4.7 | 10.5 | 10.6 | 5.7 |
| append this much, once of 40,000 | 2.9 | 3.1 | 2.6 | 7.3 | 7.1 | 4.3 |

- **One block saves about 5 ns when a string is made and 5 when it goes.** It loses only where Rust hands over a finished `String`, which today is taken as it is and would be copied.
- **`inline` is worse.** Safe Rust has to check short text again as UTF-8 on every read, and long strings gain nothing. It was dropped here.
- **Appending** is the same in both. The room is in the block and doubles when it is full, so the block moves about 17 times for a million appends. `Rc<str>`, which has no room, stays quadratic as experiment 5 measured, and takes two words, which would make a `Value` 24 bytes.

## What was built

`src/text.rs` in `one-block.patch`: a type `Text`, one pointer to a block with a count of owners, the room in steps of 16 bytes, the length and the text. It has what the VM used of `Rc<String>`: it reads as a `str`, a clone adds an owner, and an append copies first if there is another owner. The rest of the change adds 43 lines and takes away 51. `split`, `lines` and `chars` build each string from the text it is cut from, where they built a `String` first.

It takes seven `unsafe` blocks, each with its invariant above it. There is no way around them: the standard library has no counted text behind a pointer of one word.

- **Tests.** Its own four tests also ran under the address sanitizer. 300 generated programs, and 400 more with `one8`, gave the output of `main`, 33 MB in all. They share, append, cut, compare and print strings, some empty and many not ASCII, use them as keys, keep them in lists, records, structs and closures, and send them to a task and back. None of them ends in an error, so messages were not compared this way, and the test suite of the repository was not run on the patch.
- **Appends stay linear**, the fourth line of the threshold: 1, 2 and 4 million take 14.0, 24.9 and 47.7 ms, start-up included.

## Strings: measured

Memory of the programs that keep strings, MB above an empty program:

| | `main` | `one` | | `two8` | | `one8` | |
|---|---|---|---|---|---|---|---|
| `lines` | 50.3 | 46.6 | −7% | 46.6 (38.1–46.6) | −7% | 39.3 | −22% |
| `readings` | 49.3 (46.8–53.1) | 43.1 (40.7–43.1) | −13% | 40.8 (40.7–44.5) | −17% | 38.3 (33.3–38.4) | −22% |
| `orders` | 43.2 | 38.5 | −11% | 37.1 | −14% | 30.9 | −28% |
| `people` | 70.9 (70.1–72.0) | 68.9 (66.5–68.9) | −3% | 69.5 | −2% | 67.1 (65.8–67.2) | −5% |
| `names` | 39.6 | 27.2 | −31% | 33.4 | −16% | 21.1 | −47% |
| web server, 20,000 notes, less one idle | 13.8 (13.1–14.7) | 13.7 (10.2–14.0) | −1% | 14.5 (14.4–15.5) | +4% | 14.5 (8.3–15.8) | +5% |
| **median** | | | **−9%** | | **−11%** | | **−22%** |

Ranges are given where they are wider than 0.2 MB.

Time of the nine string programs that run to an end, ms:

| | `main` | `one` | | `two8` | `one8` |
|---|---|---|---|---|---|
| `lines` | 47.7 (47.1–50.3) | 45.8 (44.9–46.7) | 1.04× | 47.8 | 43.9 |
| `readings` | 76.0 (73.9–80.3) | 70.8 (69.7–73.5) | 1.07× | 76.8 | 71.5 |
| `orders` | 38.4 (37.2–40.6) | 36.6 (35.6–37.4) | 1.05× | 37.3 | 36.9 |
| `people` | 34.8 (32.6–36.8) | 32.2 (30.8–34.2) | 1.08× | 34.8 | 32.8 |
| `names` | 67.8 (66.5–70.0) | 64.9 (63.5–67.4) | 1.04× | 68.2 | 64.7 |
| `words` | 192.8 (189.3–196.5) | 187.2 (186.4–191.6) | 1.03× | 194.6 | 188.6 |
| `json` | 227.5 (219.0–234.4) | 216.7 (210.6–228.2) | 1.05× | 223.6 | 220.7 |
| `slugs` | 126.4 (122.4–133.7) | 117.5 (115.3–123.7) | 1.08× | 124.6 | 119.9 |
| `append` | 24.1 (22.8–25.3) | 23.6 (22.5–24.4) | 1.02× | 24.1 | 23.5 |

Every one is faster and none by enough. Ten nanoseconds for a string is little beside what a program does with it.

The rest of the threshold:

- **The suite.** Eighteen of nineteen benchmarks are within their spread. `strings` is not: 25.4 (24.8–26.0) → 26.5 ms (26.2–28.0) with `one`, and the same with `one8`. A second run of `main` and `one` gave 25.2 (24.9–25.9) → 26.3 (26.1–26.7). Its loop runs in native code with a buffer of its own and never touches the changed type, so this is most likely the compiler arranging `write_number` differently. That was not followed up, since the line on time had already failed.
- **The HTTP server.** `/hello` 5.97 → 5.95 µs a request, `/json` 6.15 → 6.16.
- **The web server with notes** is where one block helps most, and no line of the threshold asked about it: 11.2 s (11.2–12.2) → 8.9 (8.4–9.0) for 20,000 notes, 1.26×. Each note is sent through a channel with all the notes before it, so the server makes the same strings again 20,000 times.

## The room a template asks for

The count above gave the median room of `names` as 29 bytes, for names of 11. When a template starts, the VM asks for the length of its literals and 24 bytes for each part to be computed, a number chosen in experiment 5. A string that is dropped lends its buffer to the next one, so there it costs nothing. A string that is kept keeps the room.

`two8` asks for 8, enough for most numbers, and a longer part makes the buffer grow. The tables above have it: 11% less memory as the median, none of the string programs slower, and the suite and both pages within their spread.

What it could cost was asked after those numbers were known, with three programs in `room/` written to be bad for it: parts of 5 or 21 characters, dropped and kept, and parts of 150.

| | `main` | `two8` | | Memory |
|---|---|---|---|---|
| `dropped` | 71.9 ms (70.5–73.4) | 72.2 (71.1–73.7) | 1.00× | the same |
| `kept` | 56.0 ms (55.1–56.4) | 72.3 (70.7–73.6) | **1.29× slower** | 39.5 → 44.3 MB, +12% |
| `long` | 91.5 ms (89.2–94.7) | 89.2 (83.3–92.3) | 1.03× | the same |

`kept` makes 300,000 strings of 31 or 47 characters. At 24 bytes a part they fit. At 8 the buffer grows on the way and doubles, which costs an allocation and leaves more room than before. So any one number helps some programs and hurts others, and this one was not changed.

What would help both is to know the length. The VM could build every template in the spare buffer and copy it to a block of the right size when it is stored, but there is no instruction that says a template is stored, and a string that is dropped would pay for the copy. It was not built.

## Lists: the ceiling

**What is unused.** A list doubles its buffer. At the end of each program, by the blocks of the allocator:

| | Heap, KB | Lists | Unused room | of that, in blocks under 32 KB |
|---|---|---|---|---|
| `groups` | 12,319 | 60,001 | 12.5% | 11.8% |
| `tags` | 22,720 | 60,001 | 5.9% | 5.5% |
| `filtered` | 20,454 | 60,001 | 17.3% | 17.0% |
| `one_list` | 65,674 | 1 | 49.8% | 0% |

The unused half of a large buffer is not memory. The system gives a page when it is first written to, and nobody wrote there: `one_list` holds 4.2 million numbers, 33.6 MB, in a buffer of 64 MB, and the process takes 34.7 MB above an empty one. The 43% that experiment 33 counted in `lists` is of this kind. What is left is the last column, **8.7% as the median**, against 15%, if every list gave back all its room at no cost.

**When is a list finished?** Nothing in the language says so.

- A list that a built-in returns, such as `split`, is finished unless the program pushes to it. Most of these die soon.
- `map` and `filter` are written in Khipu and push to a list they return. That the function returned says no more than that.
- A collection could shrink what did not grow since the last one. But only making objects starts a collection. `groups` makes its 60,000 lists first and then pushes numbers, so none would run after its lists have grown.

**What giving back costs.** `shrink.rs`, for lists of numbers filled by pushing:

| Items | Block | After `shrink_to_fit` | Copied to a new block | Copying | Next push, with room | Next push, without |
|---|---|---|---|---|---|---|
| 5 | 64 | 64 | 48 | 15 ns | 0.9 ns | 31 ns |
| 10 | 128 | 128 | 80 | 15 ns | 1.1 ns | 30 ns |
| 20 | 256 | 256 | 160 | 14 ns | 2.1 ns | 24 ns |
| 100 | 1,024 | 1,024 | 896 | 36 ns | 2.2 ns | 52 ns |
| 1,000 | 8,192 | 8,192 | 8,192 | 287 ns | 6.3 ns | 437 ns |

`shrink_to_fit` gives nothing back here: the allocator of macOS leaves a block where it is unless less than half of it is still needed, and a list that grew by doubling always needs at least half. The items have to be copied to a new block. A list that then grows pays for that copy and for a second one.

So lists stop at the ceiling, and nothing was built.

## What this does not show

- One machine and one allocator. Another allocator may round differently and shrink in place.
- The programs were written for this and hold more strings than most would. On the benchmarks the difference in memory is within 0.2 MB.
- `people` and the web server show where memory goes when it is not strings: into the tree that the JSON parser builds before Khipu's values are made, and into copies sent through a channel.
- Built-ins such as `split`, `lower` and `replace` copy each argument to a `String` before they look at it. Reading it in place would save an allocation and a copy for each call, in either layout. That was seen and not measured.
