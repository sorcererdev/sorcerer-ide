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
