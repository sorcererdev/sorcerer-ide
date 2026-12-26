# What a key costs, 2026-12-26

The first measurements of typing in the core (`benches/type_in_blocks.rs`), and of what is behind a
key: the first one in a file, one after many, settling, a push, undo and memory.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1, a release build. It was not idle: the load was 3 to
  5 on 18 cores, from other programs. The worst times below are partly theirs.
- **Files:** `fixed_clock.rs` at version A (1,046 bytes, 38 lines, typed in at the end of line 36);
  the file with the most lines in `src/`, which is `src/kernel/kept.rs` (47,021 bytes, 1,238 lines,
  typed in at the end of line 643, a comment); and, for the second half, the kernel benchmark's
  generated file (131,178 bytes, 5,000 lines, typed in at the end of line 2,502).
- **The core:** the built program, serving a repository of its own in a temporary folder.

## One key

`cargo bench -p sorcerer-ide --bench type_in_blocks`

| Row | What is timed |
|---|---|
| `type_in_blocks` | One letter typed in the block of the whole file: from the request written on a watching connection to its reply read, through the socket and both processes. The next key is sent at once, so the core is still telling of the one before and parsing the file. |
| `edit_text` | The workspace's command alone, in one process, on files on the disk. |
| `edit_text`, files in memory | The same with no disk. The difference is the system's work on the files. |
| a look at the disk | The query `file_text` of the open file: find the file's own path, read it, hash what was read. It also copies the text, which a key does not do. |

Each row: 30 warm-up keys, then 2,000 timed, each letter after the one before. Three runs, each as
p50 / p99 / worst:

| Row | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `type_in_blocks`, `fixed_clock.rs` | 61.4 / 105.6 / 127.2 µs | 57.7 / 96.3 / 100.7 µs | 60.0 / 107.1 / 372.5 µs |
| `edit_text`, `fixed_clock.rs` | 31.0 / 36.3 / 56.4 µs | 31.1 / 36.8 / 86.3 µs | 31.7 / 66.3 / 88.2 µs |
| `edit_text`, in memory, `fixed_clock.rs` | 8.9 / 12.7 / 30.5 µs | 9.0 / 13.0 / 19.5 µs | 9.0 / 13.0 / 30.4 µs |
| a look at the disk, `fixed_clock.rs` | 22.3 / 25.3 / 73.6 µs | 22.6 / 26.4 / 159.0 µs | 24.8 / 85.0 / 279.9 µs |
| `type_in_blocks`, `kept.rs` | 156.2 / 179.5 / 204.5 µs | 155.2 / 177.6 / 265.9 µs | 160.5 / 279.1 µs / 2.24 ms |
| `edit_text`, `kept.rs` | 133.5 / 148.0 / 159.4 µs | 133.1 / 156.9 / 185.5 µs | 141.8 / 416.9 µs / 3.66 ms |
| `edit_text`, in memory, `kept.rs` | 109.4 / 119.4 / 132.9 µs | 110.2 / 123.5 / 133.6 µs | 110.2 / 123.9 / 136.0 µs |
| a look at the disk, `kept.rs` | 73.3 / 83.1 / 141.2 µs | 74.0 / 141.1 / 416.5 µs | 75.2 / 148.5 / 582.5 µs |

So a key is answered in about 0.06 ms in a short file and 0.16 ms in the longest of `src/`. The
time grows with the file mostly because the whole text is hashed for its version, twice: once for
the new text and once for what the disk holds.

**The look at the disk is far more than a tenth of a key, and it is the first thing to take off the
path.** The system's work alone (the second row less the third) is 22 to 23 µs of 58 to 61 in the
short file, more than a third, and 23 to 32 µs of 155 to 161 in the long one, a sixth to a fifth.
With the hash of what was read, the look is up to 73 to 75 µs in the long file, nearly half of the
key.

### Budgets

As for the kernel: the worst p99 of the three runs times three, rounded up to two significant
figures. The benchmark fails over them, unless `SORCERER_BENCH_REPORT_ONLY` is set.

| Row | Worst p99 | Budget, `fixed_clock.rs` | Worst p99 | Budget, `kept.rs` |
|---|---|---|---|---|
| `type_in_blocks` | 107.1 µs | 330 µs | 279.1 µs | 840 µs |
| `edit_text` | 66.3 µs | 200 µs | 416.9 µs | 1.3 ms |
| `edit_text`, files in memory | 13.0 µs | 39 µs | 123.9 µs | 380 µs |
| a look at the disk | 85.0 µs | 260 µs | 148.5 µs | 450 µs |

The third run was disturbed, and the budgets come from it, so they are loose: `edit_text` alone has a
higher one than the whole key in the long file. Three further runs with these budgets had every row
`ok`, but not by much: `type_in_blocks` in `kept.rs` once had a p99 of 598.5 µs, and the look at the
disk 414.1 µs. A run on a busy machine may fail at random.

## Behind a key

`SORCERER_BENCH_MORE=1 cargo bench -p sorcerer-ide --bench type_in_blocks`

These rows have no budget. Two runs were made. The table has the second, as p50 / worst, since the
benchmark was changed between them: the reverse and the rows on changes kept are now timed without
the text growing. The other rows agreed within a tenth in the two longer files, but for a few
worst times.

| What | Runs | `fixed_clock.rs` | `kept.rs` | 5,000 lines |
|---|---|---|---|---|
| The first `edit_text` in a file that is not open | 20 | 80.9 / 138.8 µs | 3.05 / 3.22 ms | 13.98 / 14.71 ms |
| Working out the reverse of a key | 200 | 83 / 166 ns | 83 / 250 ns | 83 / 584 ns |
| `edit_text` with up to 1,000 changes kept | 1,000 | 28.9 / 175.2 µs | 131.0 / 198.5 µs | 349.6 / 508.5 µs |
| `edit_text` with 10,000 changes kept | 1,000 | 56.2 / 207.9 µs | 162.0 / 510.1 µs | 385.2 / 884.1 µs |
| `settle` after one key, start to end | 200 | 70.5 / 112.0 µs | 3.36 / 4.12 ms | 15.41 / 18.28 ms |
| The longest wait of another command meanwhile | 200 | 14.6 / 44.3 µs | 349.1 / 442.6 µs | 1.76 / 2.65 ms |
| A push after its reply, typing on | 200 | 12.4 / 36.9 µs | 2.73 / 3.11 ms | 12.91 / 17.29 ms |
| `undo` of a group of 10 keys | 5 | 54.0 / 85.4 µs | 495.9 / 509.4 µs | 1.34 / 1.38 ms |
| `undo` of a group of 300 keys | 5 | 808 / 966 µs | 11.85 / 11.97 ms | 32.08 / 32.40 ms |
| `undo` of a group of 2,000 keys | 5 | 6.69 / 7.98 ms | 79.66 / 80.63 ms | 212.6 / 214.5 ms |

- **The first key in a file costs a parse.** A window does not pay it: adding a block opens the file.
- **Keeping a reverse costs a key next to nothing.** What it costs is memory (below).
- **A key costs about 30 µs more once 10,000 changes are kept.** The likely reason, from the code, is
  that the row of kept changes, 10,000 pointers, is copied for each new one.
- **`settle` holds the command lock for only a part of its time.** It parses with no lock held. The
  row "the longest wait" is a command with nothing to do, asked for again and again on another
  thread: its longest call while one `settle` ran. With no `settle` that is 0.1 to 8 µs at the median.
  So a key that comes at the wrong moment waits about 0.35 ms more in `kept.rs` and 1.8 ms in 5,000
  lines.
- **A push waits for the parse before it.** Each key here was typed as soon as the push of the one
  before was read, just as the core starts to parse. A window that shows what another one types is
  then about 3 ms behind in `kept.rs`, and 13 ms in 5,000 lines (17 at worst). The window that types
  has its reply.
- **An undo.** In every group an agent had replaced a function further up after half of the keys.
  The time is for the whole command, and other commands wait for nearly all of it. Almost all of it is
  the hash of one version for each key taken back.

Memory: how much the core's process grew by 10,000 keys, each a change that is kept (its resident
size, from `ps`). The two runs differ much, as the system decides when memory is given back.

| File | After one key | After 10,000 more, run 1 | Run 2 |
|---|---|---|---|
| `fixed_clock.rs` | 5.3 MB | 41.5 MB | 41.6 MB |
| `kept.rs` | 9.0 and 9.2 MB | 48.2 MB | 41.9 MB |
| 5,000 lines | 20.8 and 20.9 MB | 70.8 MB | 55.6 MB |

So 10,000 changes cost 33 to 50 MB for each open file that has so many: 3 to 5 KB for one key.

## Not measured here

From the reviews of the tasks that built this part, on the same machine and not run again: one edit
of 16,000 ranges took 1.3 s to take back, and a group of 9,900 keys, each on a line of its own, about
2 s. Other commands wait meanwhile.
