# Where the time of a key goes in a long file, 2026-12-28

A key typed in `view/tests/neovim/cases.toml` (5,839 lines, 111,268 bytes) takes about 8.3 ms: about 7.7 ms of
colouring, 0.3 ms of other work in the window and 0.3 ms of waiting for the core. This is a sample of the
window's own thread while the keys are typed.

**Colouring the block is 96 % of the work on that thread.** By the code, the block is parsed and highlighted
whole, once for each key. So the colouring is well over half of a key, and the work to colour on a thread goes
ahead.

- **Machine:** Apple M5 Pro, 18 cores, macOS 27.0.1. The load was 1 to 2.
- **Build:** release (`cargo build --release --workspace`), of commit `743d7d9`. No setting was changed.
- **The window was not visible:** the display was asleep and the screen locked. As on
  [2026-12-27](2026-12-27-window-typing.md), each key was painted at once, for no frame, so the numbers are the
  work alone. All 3,000 keys below were "not active, NOT visible".

## How

The command of [2026-12-27](2026-12-27-window-typing.md) for `cases.toml`, alone: 500 timed keys a run, on new
lines below line 2,920. Three runs were timed with no sampler, and three more were sampled with macOS's
`sample`, one sample each millisecond of run time. For the sampled runs these lines went into `measure.sh`,
before `wait $window`, with the window's output going to the file `keys`:

```sh
until grep -q ' paints ' "$scratch/keys" || ! kill -0 $window 2>/dev/null; do sleep 0.05; done
/usr/bin/sample $window 30 1 -mayDie -file "$out/sample.txt"
```

The sampler starts at the first timed key and ends with the window. `$out` is a folder for the samples, set in
`measure.sh` first. It must be outside `$scratch`, which the script removes.

Only the window's main thread is counted. A sample is **waiting** when the thread sleeps: in the run loop for the
next event or timer, or on a semaphore or condition variable, which is where it waits for the core's reply.
Every other sample is **work**. A sample is **colouring** when `GrammarColours::colour` is on its stack.
`spans_of` is built into that function, so it has no frame of its own. The parser and the query are tree-sitter's
C functions, which show by name.

## The keys

In milliseconds, as p50 / p90 / p99 / greatest.

| Run | Timed, no sampler | With the sampler |
|---|---|---|
| 1 | 8.33 / 8.57 / 9.02 / 9.20 | 9.50 / 9.93 / 10.19 / 14.16 |
| 2 | 8.31 / 8.52 / 8.87 / 9.03 | 9.67 / 9.94 / 10.18 / 11.38 |
| 3 | 8.31 / 8.49 / 8.88 / 9.13 | 9.70 / 9.98 / 10.25 / 13.64 |

The window's thread was held by the key for all but 0.1 ms of that, the wait for the core's reply included.
Every key was in the first paint. The sampler makes a key about 15 % slower, so only the shares are taken from
the sampled runs.

## The gate

| Samples of the window's thread | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| All | 4,684 | 6,845 | 6,857 |
| Waiting | 2,508 | 3,550 | 3,572 |
| Work | 2,176 | 3,295 | 3,285 |
| Colouring | 2,081 | 3,169 | 3,156 |
| **Colouring, of the work** | **95.6 %** | **96.2 %** | **96.1 %** |

The runs differ in how many samples the sampler took, not in their shares.

## Shares of the work

| Part | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| Colouring: the parse of the whole block | 52.2 % | 52.2 % | 52.5 % |
| Colouring: the highlight query | 34.6 % | 33.2 % | 33.0 % |
| Colouring: freeing the tree | 3.7 % | 5.6 % | 5.0 % |
| Colouring: the highlighter around them, and the spans | 5.2 % | 5.2 % | 5.5 % |
| Paint | 1.8 % | 1.6 % | 1.4 % |
| `LineStarts::of` | 0.9 % | 1.1 % | 1.0 % |
| Clones of `DocumentCopy`, and other work on it | 0.1 % | 0.2 % | 0.2 % |
| The compare of equal blocks | 0.0 % | 0.1 % | 0.0 % |
| All else | 1.5 % | 0.9 % | 1.3 % |

- **The parse is over half, and the query a third.** A colourer that only kept the tree would still run the query
  over the whole block.
- **Nothing outside the colouring is above 2 %.** The clones, the line starts and the compare are about 1 %
  together. Making them cheaper would not be seen in this file.
- **All the colouring came from the reply to the key.** None was under a told change or a save. It is done while
  the window's thread waits for that reply: the reply is taken in within the wait, so the limit of 4 ms on the
  wait does not cut it short.

The work and the wait for the reply make up the time the key holds the thread. Of the two together, in the
sampled runs, the colouring is 92 to 93 %, other work 4 % and the wait 4 %. Applied to the timed key of 8.3 ms,
that is about 7.7 ms of colouring, 0.3 ms of other work in the window and 0.3 ms of waiting for the core: about
0.6 ms outside the colouring. These are worked out from the shares, not timed by themselves.

## Not measured

- A visible window.
- Other files and languages. The shares of the parse and the query are those of this TOML file.
- An agent changing the same file.

## Measured again, after the work

The three files of [2026-12-27](2026-12-27-window-typing.md), run again on 2026-12-28 at commit `2c3a3ec`, with
its command: release build, three runs of 500 timed keys, alone and with the agent. Its `measure.sh` was changed
in two places: the temporary folder was moved, and the file of keys was copied out. All 9,000 keys were "not
active, NOT visible", as the old ones were, so the numbers are the work alone. The load was 1.4 to 2.2 at the
start of each round.

**Yes, `cases.toml` alone is under 2 ms at p50: 0.56 ms, 0.56 ms and 0.56 ms in the three runs.** It was 9.1 to
9.2 ms.

**A key no longer waits for the colours of a long block** (16 KiB or more: `kept.rs` and `cases.toml` here).
The letter is in the first paint in the colours the block had, and the right colours follow. **How long they take
to follow was not measured.**

### What got slower

- **`fixed_clock.rs` is higher at p50 than on 2026-12-27, but not by this work.** It was 0.73 to 0.94 ms and is
  1.15 to 1.21 ms. The commit of the old numbers, built and run again the same day, gave 1.21, 1.23 and 1.23 ms
  alone, against 1.15, 1.15 and 1.16 ms for `2c3a3ec` run in turn with it. So the difference is in the machine,
  its state or how it was run, which was not looked into. That old build gave 8.33 ms at p50 for `cases.toml`
  alone that day, against 9.1 to 9.2 ms on 2026-12-27: it is the "before" of the same day for the gain.
- **With the agent, the slowest keys in `kept.rs` are slower than the old ones in some runs:** greatest 12.1 ms
  against 9.6 ms, p99 9.5 ms against 8.6 ms, and 20 of 1,500 keys not in the first paint against 7. The commit
  before this work (`743d7d9`), run the same day in turn with `2c3a3ec`, had a p99 of 9.5 to 13.2 ms and a
  greatest of 12.9 to 15.6 ms there. So this does not come from this work either.


### To the end of the paint

In milliseconds, as p50 / p90 / p99 / greatest. **Before** is 2026-12-27, the worst of its three runs for each of
the four numbers.

| Row | Before | Run 1 | Run 2 | Run 3 |
|---|---|---|---|---|
| `fixed_clock.rs`, alone | 0.94 / 1.13 / 1.71 / 2.26 | 1.15 / 1.27 / 1.46 / 1.84 | 1.16 / 1.26 / 1.38 / 1.53 | 1.16 / 1.25 / 1.37 / 1.49 |
| `fixed_clock.rs`, with the agent | 0.94 / 1.16 / 2.54 / 7.90 | 1.19 / 1.31 / 1.79 / 2.04 | 1.21 / 1.34 / 1.74 / 2.40 | 1.16 / 1.29 / 1.72 / 1.93 |
| `kept.rs`, alone | 4.19 / 4.84 / 5.31 / 5.70 | 0.65 / 0.76 / 1.03 / 1.21 | 0.64 / 0.74 / 0.92 / 1.07 | 0.65 / 0.76 / 0.96 / 1.26 |
| `kept.rs`, with the agent | 4.24 / 4.71 / 8.59 / 9.59 | 0.58 / 0.81 / 9.54 / 12.05 | 0.56 / 0.70 / 7.50 / 9.68 | 0.57 / 0.85 / 7.53 / 11.86 |
| `cases.toml`, alone | 9.23 / 9.73 / 10.25 / 12.57 | 0.56 / 0.62 / 1.11 / 1.37 | 0.56 / 0.63 / 1.17 / 1.38 | 0.56 / 0.63 / 1.20 / 1.44 |
| `cases.toml`, with the agent | 9.07 / 15.88 / 23.40 / 27.73 | 0.58 / 1.27 / 17.82 / 19.98 | 0.58 / 1.38 / 19.07 / 20.04 | 0.58 / 1.39 / 17.81 / 20.02 |

**GPUI paints a window that has changed before it passes a key on,** so the paint for colours that come late can
fall inside the time of a key. That can only make a number too high.

### How long the window's thread was held

p50 / p99 / greatest, in milliseconds, the worst of the three runs for each. This is the number to compare a
visible window with, whose time to the paint has the wait for a frame in it. The old document gives it for the
runs alone only.

| File | Before, alone | Now, alone | Now, with the agent |
|---|---|---|---|
| `fixed_clock.rs` | 0.73 / 1.39 / 1.98 | 0.84 / 1.08 / 1.39 | 0.88 / 1.40 / 1.88 |
| `kept.rs` | 4.06 / 5.16 / 5.52 | 0.51 / 0.88 / 1.10 | 0.45 / 5.16 / 5.21 |
| `cases.toml` | 9.14 / 10.16 / 12.44 | 0.50 / 1.14 / 1.36 | 0.51 / 5.12 / 5.19 |

### Keys whose text was in the first paint

| File | Alone, before | Alone, now | With the agent, before | With the agent, now |
|---|---|---|---|---|
| `fixed_clock.rs` | 1,500 | 1,500 | 1,498 | 1,500 |
| `kept.rs` | 1,500 | 1,500 | 1,493 | 1,480 |
| `cases.toml` | 1,500 | 1,500 | 1,333 | 1,363 |

Each is out of 1,500.

**With the agent, the slowest keys are still the ones the core answers late.** In `cases.toml` about one key in
eleven was not in the first paint, and the slowest took 20 ms. The window's thread was held for about 5 ms at
most: the 4 ms it waits for the reply, and the work. Why the core is late was looked into afterwards:
[the report](../reports/2026-12-28-key-cost.md#to-know-or-decide) has what was found.
