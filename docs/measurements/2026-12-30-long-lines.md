# What a key costs with lines that wrap, 2026-12-30

A long line is drawn on several rows now, and each key works out again where the rows of its whole block begin. This is
what that takes alone, and what a key takes in the window.

- **Machine:** Apple M5 Pro, 64 GB, macOS 27.0.1, a display of 60 Hz. The load was 1 to 3 on 18 cores.
- **Build:** release, at the commit that adds this file.

## The rows of a block

`cargo bench -p sorcerer-ide-view`: 1,000 runs for each text, in a window of 120 columns. Three runs of it, each as
p50 / p99 / greatest, in milliseconds.

| Text | Run 1 | Run 2 | Run 3 | Budget at p99 |
|---|---|---|---|---|
| `cases.toml`, 5,852 lines | 0.07 / 0.11 / 0.12 | 0.07 / 0.08 / 0.10 | 0.07 / 0.08 / 0.10 | 0.5 |
| 1 MB of words on one line | 0.28 / 0.31 / 0.35 | 0.28 / 0.31 / 0.32 | 0.28 / 0.31 / 0.34 | 2 |
| 1 MB of words and tabs on one line | 1.09 / 1.14 / 1.17 | 1.07 / 1.14 / 1.20 | 0.90 / 1.13 / 1.20 | 3 |

So nothing is kept from one key to the next.

## A key in the window

The command of [2026-12-27](2026-12-27-window-typing.md), alone, with no agent: 500 timed keys a run, over the socket, to
a core that serves a scratch repository. One file is new: `long.txt`, 1 MB of words on one line. The keys go to the end
of that line, so each is typed on its last row. The file is made in the folder that the command runs in, and is not kept:

```sh
perl -e 'print "a long line of words, with a (bracket) here and there; " x int(1048576/55), "\n"' > long.txt
sh "$(dirname "$agent")/measure.sh" long.txt '' '' '' 'shift-g shift-a space' 'space' alone
```

**The window was visible and the active one**, for each of the 4,500 keys. The runs of 2026-12-27 and 2026-12-28 had a
hidden window. In all nine runs the count of the frames before the first key found none (`no frame came`), so the moments
of the keys go by a gap of 16.7 ms, that of 60 frames in a second. Why was not looked into.

How long the window's own thread was held by a key, the wait for the core's reply included, as p50 / p90 / p99 / greatest,
in milliseconds:

| File | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `fixed_clock.rs` | 1.16 / 1.31 / 1.46 / 1.53 | 1.12 / 1.24 / 1.37 / 1.52 | 1.09 / 1.20 / 1.31 / 1.33 |
| `cases.toml` | 0.73 / 0.78 / 0.85 / 0.89 | 0.74 / 0.79 / 0.85 / 0.91 | 0.73 / 0.79 / 0.85 / 0.87 |
| `long.txt` | 3.63 / 3.75 / 3.80 / 5.26 | 3.42 / 3.72 / 3.80 / 5.28 | 3.51 / 3.76 / 3.84 / 5.31 |

From the key to the end of the paint in the next frame of the display:

| File | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| `fixed_clock.rs` | 8.6 / 15.9 / 16.6 / 16.7 | 8.6 / 15.5 / 16.6 / 16.9 | 9.1 / 15.4 / 16.6 / 16.7 |
| `cases.toml` | 8.9 / 15.0 / 16.6 / 16.7 | 8.8 / 14.8 / 16.7 / 16.7 | 8.6 / 15.2 / 16.5 / 16.6 |
| `long.txt` | 9.2 / 16.1 / 16.3 / 16.4 | 9.3 / 16.1 / 16.4 / 16.4 | 10.2 / 16.2 / 16.4 / 16.5 |

- **All 4,500 keys were in the first paint after them.** What a person waits for is the next frame, and nothing else.
- **A key in `cases.toml` is under 1 ms of the thread.** It was 0.50 ms at p50 in a hidden window on
  [2026-12-28](2026-12-28-key-profile.md). The rows take 0.07 ms of the difference; the rest was not looked into.
- **A key in 1 MB on one line holds the thread for 3.5 ms.** It was not measured in the window before the lines wrapped.

## Not measured

- The same with an agent that changes the file, and what the older build takes in a visible window.
- A new width while the edge of the window is dragged: it works out the rows of every block again.
