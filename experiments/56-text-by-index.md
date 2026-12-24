# Experiment 56 — a text read by index in linear time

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
