# Experiment 56 — a text read by index in linear time

**Verdict: yes, on all four lines. The change is in `src/`.** A loop over the positions of a text of 80,000 letters is 36× faster, 25× with accents, and takes time in proportion to the length. A scanner over 200 KB of source is 32× faster. Each thread remembers where the characters of the last four texts it read begin.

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
| base | `main` at 96758c2, which has experiment 55 |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/56-text-by-index
python3 $E/generated.py main new 2000 30001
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
- *A dead string lends its buffer to the next.* Its entry is dropped first.
- *Tasks.* The entries belong to a thread, and an `Rc` never leaves its thread.

There is no `unsafe` in it.

**Contracts.** What a call charges is what it walks. `len(text)` and `text[i]` used to charge the whole text each time, which was true, and so a scanner by index could not keep `costs len(text)`. Now it does. `khipu test` forgets all texts before each call it counts, so `return len(text)` and `return text[len(text) - 1]` still cost the length and still fail `costs 1`. One promise that was kept and was not true now fails: `text.slice(-2, -1)` counts all characters, and only charged for the one it gave back. Turns are counted as before: a jump or a call is a turn, whatever it reads.

`index_of` was left alone. It turns a byte back into a position by counting what it has just searched, which at most doubles its work.

## Nothing different

- 2,000 generated programs gave the same output as `main` with the final build: 9 MB, and 761 of them end with an error, which is compared as well. 8,000 others did with the four builds before it, the first of them from before experiment 55.
- To see that they would notice, two builds were made wrong on purpose. One counted the bytes of an append in place of its characters, and differed at the third program. The other kept the bare address of a text in place of a `Weak`, and differed at the second.
- The tests of `src/places` ask for every place of texts of one to four bytes a character in a scrambled order, across the borders of 64, and hold texts that grow, that are shared while they grow, and that die.

## Measured

Milliseconds for the whole process, of which an empty program takes 2.7.

**The loop** and **the scanner**:

| | `main` | now | |
|---|---|---|---|
| 80,000 letters | 238.7 (238.2–239.2) | 6.7 (6.3–6.9) | **36×** |
| 80,000, one in ten with an accent | 262.2 (261.9–263.2) | 10.3 (9.9–10.6) | **25×** |
| 80,000, one to four bytes each | 592.1 (590.6–600.5) | 12.1 (11.5–13.0) | **49×** |
| scanner, 200 KB of source | 1,853.8 (1,850.6–1,857.7) | 58.6 (57.4–60.8) | **32×** |
| scanner, the same with an accent in it | 1,851.8 (1,851.1–1,853.1) | 68.2 (67.5–70.3) | **27×** |

**Growing**, ten times the letters, less an empty program:

| | 100,000 | 1,000,000 | |
|---|---|---|---|
| letters | 7.5 (7.3–8.0) | 51.4 (48.4–52.9) | 10.2× |
| with accents | 12.0 (11.8–12.0) | 94.1 (92.6–94.7) | 9.9× |
| one to four bytes | 13.5 (13.4–13.9) | 107.8 (107.4–110.0) | 9.8× |

**Other ways through a text** of 40,000 letters, which decide nothing:

| | letters, `main` | now | accents, `main` | now |
|---|---|---|---|---|
| `backwards`, `len` asked once | 16.3 | 4.7 | 17.6 | 6.5 |
| `jumps`, 7 ahead and 3 on | 27.4 | 4.0 | 29.8 | 5.6 |
| `both_ends` at once | 15.9 | 4.5 | 17.4 | 6.1 |
| `two_texts` side by side | 124.0 | 7.6 | 135.9 | 10.2 |
| `slices` of two characters | 64.4 | 5.6 | 70.7 | 7.9 |
| `grows`, asking its `len` each time | 50.6 | 3.9 | 50.5 | 4.0 |

**Programs that could get slower**, 15 rounds:

| | `main` | a copy of it | now | |
|---|---|---|---|---|
| `words` | 174.6 (172.8–181.3) | 173.9 | 173.2 (171.4–177.1) | 0.992 |
| `json` | 77.6 (75.6–80.2) | 80.0 | 77.9 (76.0–81.5) | 1.003 |
| `page` | 106.9 (104.0–116.6) | 111.1 | 109.5 (107.1–120.4) | 1.024, the copy 1.039 |
| `slugs` | 75.6 (71.4–81.8) | 75.9 | 76.8 (73.8–84.4) | 1.016 |
| `lines`, 2,000 texts of 90 characters | 28.9 (26.4–31.4) | 27.2 | 24.8 (23.8–27.7) | 0.857 |
| `short`, words of 3 to 5 letters | 47.7 (44.7–55.0) | 47.3 | 47.4 (44.7–51.6) | 0.994 |
| `six_texts`, 4 of 10,000 letters in turn | 8.9 (8.7–9.2) | 8.9 | 6.5 (6.4–6.9) | 0.730 |
| `six_texts`, 6 of them | 11.7 (11.5–11.9) | 11.8 | 12.2 (11.8–12.7) | 1.043 |

**The suite**, 7 rounds. SUITE

## What lost

- **The byte of every character.** The first build found each character through the byte it begins at. `short` took 1.030 times as long and 2.7% more instructions. The first 64 characters are now read as `main` reads them, and texts of up to 64 bytes no longer pass the code for longer ones; with only the first of these two steps it was at 0.977 in one build and 1.034 in the next.
- **Keeping places at the first question.** The second build passed all four lines of the threshold, and was wrong all the same. With six texts read in turn nothing that is kept is used again, and keeping it costs much more than a walk: `six_texts` took 1,003 million instructions where `main` takes 257. No line asked about it. `six_texts.kp` was written to check a sentence of this page that said such a loop is as slow as before. Now the first question only walks.

## Verdict

| | Asked for | Found |
|---|---|---|
| the loop, 80,000 letters, and with accents | at least 20× faster | **36×** and **25×** |
| ten times the letters, up to 1,000,000 | at most 12× as long | 9.8 to 10.2× as long |
| the scanner, 200 KB | at least 5× faster | **32×** |
| slower than 1.02× | none | none; one was at 1.023 and at 1.009 when repeated |
| programs that differ | none of 2,000 | none of 2,000 |

It is kept.

## What this does not show

- **More than four texts at once** in one loop start over each time, and take as long as before, or 4% longer. More than four tasks on one worker that each scan a text of their own start over once for each turn they get, not for each character.
- **Memory.** A thread holds on to the block of 40 bytes of four texts that are gone, and to the places in them: one eighth of the size of the text at most, and nothing for a text whose `len` was asked and is all ASCII. For 100 MB of other text that is up to 12 MB until four other texts were read. It was worked out and not measured.
- **Loops that copy** are still quadratic: `rest = rest.slice(1, rest.len())` makes a new text each time.
- **One machine.** Servers and the build for the browser were not timed.
