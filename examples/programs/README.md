# Programs

Whole programs, each with its tests, to read, run and change. Most fit in one file; the others are a folder with a `main.kp`.

```bash
khipu examples/programs/life.kp gun 200
khipu test examples/programs/life.kp
```

Without arguments each one shows what it does on something small of its own and ends, unless the table says that it serves a page.

| Program | What it does | Look at it for | Start it with |
|---|---|---|---|
| [sudoku.kp](sudoku.kp) | Solves Sudoku puzzles | recursion that takes a step back, an `ensures` that checks the whole answer | `sudoku.kp 4.....8.5.3..........7......2.....6.....8.4......1.......6.3.7.5..2.....1.4......` |
