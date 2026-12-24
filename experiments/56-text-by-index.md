# Experiment 56 — a text read by index in linear time

**Verdict: yes, on all four lines. The change is in `src/`.** A loop over the positions of a text of 80,000 letters is 34× faster, 25× with accents, and takes time in proportion to the length. A scanner over 200 KB of source is 30× faster. Each thread remembers where the characters of the last four texts it read begin.

## Context

This loop is quadratic:

```
let i = 0
while i < len(text) {
    if text[i] == "a" {
        found = found + 1
    }
    i = i + 1
}
```

A string is kept as UTF-8, where a character takes one to four bytes, and a position in Khipu counts characters. So `len(text)` counts all of them each time it is asked, and `text[i]` walks to the one it is asked for from the start. 10,000 letters take 12 ms, 80,000 take 390 ms, and 602 ms if some have accents. `for c in text` is linear, but a scanner or a parser looks ahead and back, and is written by index. On a server that reads what it is sent, one long request is then enough to keep a worker busy.

Experiment 43 made `text[i]` stop at the character instead of making a list of all, and noted that it still grows with the index.

Three places turn a character position into a byte: `len`, the index and `slice`. `index_of` goes the other way, and only over what it has just searched. Native code has no index into a string, and keeps the count of a string it builds itself.

## Hypothesis and thresholds, written before anything was measured

A thread can remember, for the few texts it used last, how many characters each has and where some of them begin, and answer the next question from there. If the answer is held by a weak reference to the text, it cannot outlive it: a text that has one is moved to a new block before it is changed, and the block of a freed text is not used again while the reference is there.

It is **kept** if all of these hold:

1. **The loop.** The loop above, with 80,000 letters, is at least **20×** faster, for letters alone and with accents, and its time grows linearly up to 1,000,000: ten times the letters take at most 12 times as long, less an empty program.
2. **A scanner.** `scanner.kp`, which cuts 200 KB of Khipu source into names, numbers, texts and signs, is at least **5×** faster.
3. **Nothing slower.** No program of the suite in `benchmarks/`, and none of `page` and `slugs` of experiment 43 and `words` and `json` of experiment 28, takes more than **1.02×** as long. A program over that line is measured again beside a copy of `main`, and counts if it is over it both times by more than the copy is.
4. **Nothing different.** 2,000 generated programs that mix characters of one to four bytes, and grow, cut and index texts, give the same output as `main`, errors included.

The other ways through a text, `backwards`, `jumps`, `both_ends`, `two_texts`, `slices` and `grows` in `walk.kp`, are reported and decide nothing. So are `lines` and `short`, which read many texts of about 100 and of 3 to 5 letters and can only lose.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | `main` at d50bb40, which has experiments 48, 55 and 58 |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/56-text-by-index
python3 $E/generated.py main new 2000 40001
python3 $E/measure.py 5 main,new "$E/walk.kp 80000 ascii forwards" "$E/walk.kp 80000 accents forwards"
python3 $E/measure.py 7 new "$E/walk.kp 100000 ascii forwards" "$E/walk.kp 1000000 ascii forwards"
python3 $E/measure.py 3 main,new "$E/scanner.kp 200000 ascii" "$E/scanner.kp 200000 accents"
python3 $E/measure.py 15 main,again,new "$E/six_texts.kp 10000 6" $E/lines.kp $E/short.kp <words, json, page, slugs>
python3 experiments/43-builtins-read-in-place/measure.py suite 7 main,again,new
```

`again` is a copy of `main`. The builds take turns, one round before the first is not counted, and a lock kept other work off the machine. Times are whole processes, medians with the range.

## What was built

`src/places.rs`, 152 lines, and about 20 changed in five other files. Each thread keeps what it knows of the last four texts of more than 64 bytes that were asked about:

- **How many characters it has**, once `len` or a position from the end has counted them. If that equals the bytes, every character is one byte and a position is the byte.
- **At which byte every 64th character begins**, as far as someone has asked, from the second question on. A question walks at most 63 characters from there, so it does not matter in which order the places are asked for. The first question walks from the start and keeps nothing, since many texts are asked only once.

`len`, the index and `slice` ask it. Texts of up to 64 bytes, and the first 64 characters of any text, are walked as before.

**Why an answer cannot be wrong.** An entry points to its text with a `Weak`.

- *The text is freed and its address used again.* The block of an `Rc` is not freed while a `Weak` points to it, so no other text can have the address. The characters are freed, only the block of 40 bytes stays.
- *The text grows in place.* `Rc::make_mut` is the only way a string that is a value changes, and it moves the text to a new block if there is a `Weak`. That would cost an allocation for each append, so `append_text` takes the entry out first, appends in place, counts the new characters and puts it back. The build of a text that asks for its own `len` is linear too.
- *A dead string lends its buffer to the next, or a finished one is taken over to grow, as experiment 58 does for `x = x + a + b`.* Its entry is dropped first.
- *Tasks.* The entries belong to a thread, and an `Rc` never leaves its thread.

There is no `unsafe` in it.

**Contracts.** What a call charges is what it walks. `len(text)` and `text[i]` used to charge the whole text each time, which was true, and so a scanner by index could not keep `costs len(text)`. Now it does. `khipu test` forgets all texts before each call it counts, so `return len(text)` and `return text[len(text) - 1]` still cost the length and still fail `costs 1`. One promise that was kept and was not true now fails: `text.slice(-2, -1)` counts all characters, and only charged for the one it gave back. Turns are counted as before: a jump or a call is a turn, whatever it reads.

`index_of` was left alone. It turns a byte back into a position by counting what it has just searched, which at most doubles its work.

## Nothing different

- 2,000 generated programs gave the same output as `main` with the final build: 18 MB, and 773 of them end with an error, which is compared as well. 10,000 others did with the five builds before it, on older versions of `main`.
- To see that they would notice, two builds were made wrong on purpose. One counted the bytes of an append in place of its characters, and differed at the first program. The other kept the bare address of a text in place of a `Weak`, and differed at the second. The tests in `src/places` fail with either.
- The tests of `src/places` ask for every place of texts of one to four bytes a character in a scrambled order, across the borders of 64, and hold texts that grow, that are shared while they grow, and that die. One reads a text by index, appends to it in place with one, two and three parts, as a variable of a function and of the program, and with `trim`, `replace` and `Html.escape` sharing it, and reads all of it again each time.

## Measured

Milliseconds for the whole process, of which an empty program takes 2.7.

**The loop** and **the scanner**:

| | `main` | now | |
|---|---|---|---|
| 80,000 letters | 239.0 (237.8–263.6) | 7.0 (6.7–7.8) | **34×** |
| 80,000, one in ten with an accent | 262.2 (261.6–263.0) | 10.5 (10.0–10.9) | **25×** |
| 80,000, one to four bytes each | 591.6 (590.5–592.2) | 12.0 (11.9–12.1) | **49×** |
| scanner, 200 KB of source | 1,854.1 (1,851.0–1,856.5) | 61.5 (57.5–61.6) | **30×** |
| scanner, the same with an accent in it | 1,851.8 (1,849.6–1,865.5) | 70.0 (69.8–70.6) | **26×** |

**Growing**, ten times the letters, less an empty program:

| | 100,000 | 1,000,000 | |
|---|---|---|---|
| letters | 7.6 (7.2–8.0) | 50.3 (49.4–51.1) | 9.5× |
| with accents | 12.2 (11.9–12.4) | 96.0 (94.8–98.0) | 9.8× |
| one to four bytes | 14.1 (13.6–14.3) | 112.8 (110.5–116.1) | 9.6× |

**Other ways through a text** of 40,000 letters, which decide nothing:

| | letters, `main` | now | accents, `main` | now |
|---|---|---|---|---|
| `backwards`, `len` asked once | 16.4 | 4.5 | 17.4 | 6.4 |
| `jumps`, 7 ahead and 3 on | 27.2 | 4.1 | 29.9 | 5.2 |
| `both_ends` at once | 16.0 | 4.7 | 17.5 | 6.5 |
| `two_texts` side by side | 123.8 | 6.8 | 136.0 | 10.1 |
| `slices` of two characters | 64.1 | 5.4 | 70.5 | 8.0 |
| `grows`, asking its `len` each time | 50.5 | 3.9 | 50.4 | 4.0 |

**Programs that could get slower**, 15 rounds:

| | `main` | a copy of it | now | |
|---|---|---|---|---|
| `words` | 177.5 (175.0–183.8) | 178.0 | 177.2 (172.9–179.7) | 0.998 |
| `json` | 79.0 (76.1–82.2) | 79.1 | 79.4 (77.1–82.9) | 1.005 |
| `page` | 39.8 (36.1–41.7) | 39.8 | 39.5 (38.4–40.4) | 0.992 |
| `slugs` | 69.7 (67.7–72.8) | 71.2 | 69.9 (67.2–74.6) | 1.002 |
| `lines`, 2,000 texts of 90 characters | 29.9 (27.3–39.0) | 32.9 | 24.3 (23.7–26.5) | 0.814 |
| `short`, words of 3 to 5 letters | 47.8 (45.4–51.2) | 48.5 | 48.2 (46.3–52.1) | 1.008 |
| `six_texts`, 4 of 10,000 letters in turn | 8.8 (8.5–10.6) | 8.9 | 6.7 (6.3–8.6) | 0.755 |
| `six_texts`, 6 of them | 11.7 (11.4–11.9) | 11.8 | 12.1 (11.8–12.5) | 1.034 |

**The suite**, 7 rounds. Eighteen of the twenty programs took 0.943 to 1.018 times as long as `main`. Two were over the line by more than the copy was, and were measured again with 31 rounds, as the third line of the threshold asks:

| | 7 rounds | a copy of `main` | 31 rounds | a copy of `main` |
|---|---|---|---|---|
| `parallel` | 42.8 → 44.4, 1.038 | 1.010 | 44.3 → 44.5, 1.004 | 0.995 |
| the empty program | 2.5 → 2.7, 1.076 | 1.064 | 2.7 → 2.7, 1.004 | 1.009 |

Earlier builds had `mandelbrot`, `calls`, `globals` and `parallel` over the line, none of them twice in the same build. Two equal builds lie up to 8% apart in the shortest programs, so a line at 2% says little about one run.

## What lost

- **The byte of every character.** The first build found each character through the byte it begins at. `short` took 1.030 times as long and 2.7% more instructions. The first 64 characters are now read as `main` reads them, and texts of up to 64 bytes no longer pass the code for longer ones; with only the first of these two steps it was at 0.977 in one build and 1.034 in the next.
- **Keeping places at the first question.** The second build passed all four lines of the threshold, and was wrong all the same. With six texts read in turn nothing that is kept is used again, and keeping it costs much more than a walk: `six_texts` took 1,003 million instructions where `main` takes 257. No line asked about it. `six_texts.kp` was written to check a sentence of this page that said such a loop is as slow as before. Now the first question only walks.

## Verdict

| | Asked for | Found |
|---|---|---|
| the loop, 80,000 letters, and with accents | at least 20× faster | **34×** and **25×** |
| ten times the letters, up to 1,000,000 | at most 12× as long | 9.5 to 9.8× as long |
| the scanner, 200 KB | at least 5× faster | **30×** |
| slower than 1.02× | none | none; two were over it once, and at 1.004 when repeated |
| programs that differ | none of 2,000 | none of 2,000 |

It is kept.

## What this does not show

- **More than four texts at once** in one loop start over each time, and take as long as before, or 3% longer. More than four tasks on one worker that each scan a text of their own start over once for each turn they get, not for each character.
- **Memory.** A thread holds on to the block of 40 bytes of four texts that are gone, and to the places in them: one eighth of the size of the text at most, and nothing for a text whose `len` was asked and is all ASCII. For 100 MB of other text that is up to 12 MB until four other texts were read. It was worked out and not measured.
- **Loops that copy** are still quadratic: `rest = rest.slice(1, rest.len())` makes a new text each time.
- **One machine.** Servers and the build for the browser were not timed.
