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
| [life.kp](life.kp) | Conway's Life in the terminal | a struct with methods, drawing over the same screen | `life.kp gun 500`, `life.kp acorn 1000` |
| [bank.kp](bank.kp) | Accounts, transfers, interest and shares, in whole cents | contracts that `khipu test` tries to break with random calls | `bank.kp` |
| [chess.kp](chess.kp) | Lists the legal moves of a chess position and counts all games of a few moves | one task for each first move, so every core counts | `chess.kp 4`, `chess.kp 5 "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1"` |
| [rays.kp](rays.kp) | A ray tracer with light, shadow and mirrors, drawn in letters or to a picture file | small structs with methods, a picture drawn on every core | `rays.kp scene.ppm 1280` |
| [lisp](lisp/main.kp) | A small Lisp: functions that keep their names, lists, loops written as calls | an enum for values, `match`, a program in four files | `lisp/main.kp program.lisp`, or `lisp/main.kp -` to type into it |
| [sheet.kp](sheet.kp) | A spreadsheet: formulas, blocks of cells, and cells that need each other | a formula as an enum, a parser written as methods | `sheet.kp costs.txt`, with `;` between the cells |
| [diff.kp](diff.kp) | Shows what changed between two files, as `diff -u` does | an `ensures` that rebuilds both files from the answer | `diff.kp old.txt new.txt` |
| [pattern.kp](pattern.kp) | A regular-expression engine that no pattern can make slow | a pattern compiled into steps, enums inside enums | `pattern.kp "[0-9]+ passed" results.txt` |
| [huffman.kp](huffman.kp) | Packs a file with Huffman's codes and unpacks it | a tree as an enum, an `ensures` that unpacks what was packed | `huffman.kp pack notes.txt notes.packed` |
| [site](site/main.kp) | Turns a folder of Markdown into a web site, and finds links that lead nowhere | text from a page that cannot become markup, one task for each page | `site/main.kp notes public` |
| [links.kp](links.kp) | A link shortener with a page, serves on port 8080 | SQLite inside the program, a server tested without a network | `LINKS_DB=links.db khipu examples/programs/links.kp` |
| [chat.kp](chat.kp) | A chat room in the browser, serves on port 8080 | tasks and channels instead of locks, websockets | `chat.kp`, then open <http://localhost:8080> in two windows |
| [jobs.kp](jobs.kp) | A queue of jobs that survives a restart, tries again and gives up in the end | one SQL statement that takes a job, workers on channels | `JOBS_DB=jobs.db khipu examples/programs/jobs.kp primes 100000`, then again with `run`, or with `watch` to wait for more |
| [todo](todo/main.kp) | A todo server with JSON, passwords and sessions, serves on port 8080 | functions that wrap handlers, SQL that cannot show one person another's rows | `todo/main.kp`, then `curl -c jar -H 'content-type: application/json' -d '{"name": "ada", "password": "a good password"}' localhost:8080/people` |
| [tiny](tiny/main.kp) | A compiler from a small language to WebAssembly, as text and as a module that browsers run | enums for a program's tree, contracts on how numbers are written in bytes | `tiny/main.kp sums.tiny sums.wasm` |
| [digits.kp](digits.kp) | A neural network that learns to read digits it draws itself | loops over numbers that run as native code, chance that can be repeated | `digits.kp 60000` |
| [query.kp](query.kp) | Asks questions of a JSON file: paths, conditions, sums | values whose type is not known before, `match` in `match` | `query.kp '.users[] \| where .age >= 18 \| .name' people.json` |
| [crossword.kp](crossword.kp) | Fills a crossword grid with words, none twice | a search that goes back, an answer that may be `none` | `crossword.kp grid.txt words.txt`, with `#` for black and `.` for empty cells |
| [adventure.kp](adventure.kp) | A short text adventure, with one way to win | tests that walk through the whole game, commands as an enum | `adventure.kp play` |
| [make.kp](make.kp) | Orders tasks that need each other, finds the chain that decides how long it takes, runs them side by side a hundred times as fast | an `ensures` that checks any order, workers on channels, `Time.measure` | `make.kp plan.txt`, with lines such as `cook: 20 wash cut` |
| [load.kp](load.kp) | Asks a server from many clients at once and shows how long the answers took | hundreds of tasks that wait without holding a core, a function handed to them | `load.kp http://localhost:8080 200` |
