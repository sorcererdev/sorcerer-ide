# What finding a line costs, 2026-12-30

The list of the repository keeps the text of every file now, and a search goes through all of them. This is what that
search takes, and what the texts add to the memory and to the readings (`benches/find.rs`).

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0, a release build. The load was 2 to 3 on 18 cores, from other programs.
- **Repository:** 10,000 Rust files of 10,000 bytes each, so 95 MiB of text, with 200,000 definitions. They are those of
  [the measurements of finding a definition](2026-12-30-find.md), with lines of comments behind the code. One line is in
  the last file only: `the page is blank`. The files were written just before, so the system has them in its memory.
- **The core:** the built program, which searches on half of the machine's threads.

`cargo bench -p sorcerer-ide --bench find`.

## One search

From the request written on a watching connection to its reply read, through the socket and both processes: 30 searches
that are not timed, then 300 that are. Three runs, each as p50 / p99 / greatest, in milliseconds:

| What is typed | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `e` (200 rows, and there are more) | 0.9 / 1.1 / 1.2 | 0.9 / 1.1 / 1.2 | 0.9 / 1.1 / 1.2 |
| `the page is blank` (in the last file only) | 4.4 / 4.9 / 5.0 | 4.4 / 4.9 / 5.0 | 4.4 / 4.7 / 4.8 |
| `zzqx` (nothing has it) | 2.4 / 2.6 / 2.7 | 2.5 / 2.6 / 2.7 | 2.5 / 2.7 / 2.8 |

The budget is 50 ms at p99, the time between two letters of a person who types 20 in a second. A search takes a tenth of
it, so there is no index. A text that nothing has is searched for to the end, and a `t` stands in the way more often than a
`z`. A common letter is found at once, as no file behind the first 200 rows is searched.

## The readings and the memory

"Before" is the core before the list had texts, on the same files.

| What | Before | With the texts |
|---|---|---|
| All is read after, from the start of the program | 790 ms (one run) | 640 to 670 ms |
| A reading with one file changed | 34 to 42 ms | 32 to 41 ms |
| A reading with 1,000 files changed | 112 ms | 114 ms |
| Memory of the program after the first reading | 67 MiB | 173 MiB |

The memory with no files is 12 MiB. The texts add 106 MiB for 95 MiB of text. The files of 3 KB of the older benchmark
add 26 MiB (67 to 93 MiB), and finding a definition or a file among them takes as long as before.

The texts are kept with no room to spare. Before that was seen to, they added 158 MiB: a string that grows as it is written
ends with more room than it needs.
