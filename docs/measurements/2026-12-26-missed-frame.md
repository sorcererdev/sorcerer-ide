# The missed frame: what the experiment found

**Finding C: it is GPUI, and there is a way round that works.** GPUI 0.3.0 draws a window that is
not the active one at most once every 33.3 ms, which at 60 Hz is every other refresh. Two windows
that measure at once cannot both be active, so one of them is slowed. The limit is an option of the
window, `WindowOptions::inactive_frame_interval`; with it set to `None` the inactive window is as
fast as the active one. Part of the old measurement was wrong as well (finding A, below).

Measured on 25 December 2026: Apple M5 Pro, macOS 27.0.1, three displays at 60 Hz, `gpui` 0.3.0,
500 inserts a window at a random moment. Times are milliseconds from the insert to the end of
paint, as p50 / p90 / p99 / max. "Late" means more than one refresh and 1.5 ms after the insert.

## What part 3 builds to

1. **Open every window that shows a document with `inactive_frame_interval: None`.** Without it, a
   window someone watches while they type in another one shows an agent's changes up to one frame
   later. The cost in power was not measured.
2. **Nothing special is needed to take in a push.** Redraws asked for 60 or 200 times a second made
   no window late, and neither did waiting up to 4 ms for the core's reply.
3. **A window that is fully covered gets no frames.** Nothing may wait for a frame to go on: the copy
   of the document takes in changes whether or not a frame comes. On the first frame after, the
   window draws the copy as it is then.
4. **A measurement records, for each insert, whether the window was active and visible**, and picks
   its random moment from the real gap between frames, not from the display's refresh interval.

## The old row, run again

The second prototype's row "3 agents + second window, random phase", its program unchanged. `other`
is started first, `ann` at once after it.

| Run | `other` | `ann` |
|---|---|---|
| December 21 | 9.0 / 15.5 / 17.1 / 17.3 | **17.5 / 29.6 / 32.1 / 33.9** |
| 1 | **17.4 / 29.8 / 32.1 / 33.8** | 9.3 / 16.5 / 17.2 / 21.9 |
| 2 | **17.6 / 29.6 / 32.2 / 36.5** | 9.4 / 16.4 / 17.2 / 17.4 |
| 3 | 9.3 / 16.6 / 17.3 / 17.7 | 9.4 / 17.1 / 29.7 / 9174.6 |

The late window appears in runs 1 and 2 with the numbers of 21 December. This time it was the one
started first, so the order of starting is not the cause. Run 3 is the covered window (below).

## One change at a time

Each row has three agents unless it says otherwise. "Slowed window" is the one that was not active.

| Row | Change | Slowed window | Late while not active | Late while active |
|---|---|---|---|---|
| base | none, with the raw log on | 17.4 / 29.8 / 32.2 / 33.3 | 84 % | 0 % |
| a | `ann` started first | covered, see below | | 0 % |
| b | no agents | 17.6 / 29.6 / 32.1 / 33.2 | 85 % | 0 % |
| c | one window | none: 9.3 / 16.9 / 17.3 / 17.6 | | 0 % |
| d | the other window on another document and file | 17.4 / 29.5 / 32.0 / 34.0 | 85 % | 0 % |
| e | the other window open and still | 23.4 / 30.5 / 32.2 / 33.3 | 82 % | |
| f | side by side, nothing covered | 17.6 / 29.7 / 32.4 / 35.6 | 85 % | 0 % |
| f, covered | one window exactly over the other | 17.6 / 29.7 / 32.4 / 35.5 | 85 % | 0 % |
| g | d, and no wait for the reply | 17.3 / 29.6 / 32.2 / 33.2 | 84 % | 0 % |
| h | base, with the limit off | **9.2 / 16.3 / 17.1 / 17.2** | **0 %** | 0 % |

Agents, the same block, covering and the wait make no difference. Being inactive does. In base, b,
d, f and g the slowed window was inactive for about 57 % of its inserts: when the other window
finished and closed, it became active and ran at full speed. That is why its p50 is near 17 and not
near 23, the p50 of row e, where it was inactive throughout.

## GPUI and nothing else

A program of one window and 40 rows of text, with a thread that asks for N redraws a second.

| | N = 0 | N = 60 | N = 200 |
|---|---|---|---|
| alone, in front | 9.7 / 16.8 / 17.0 / 17.1 | 8.9 / 16.0 / 16.6 / 17.0 | 8.9 / 15.8 / 16.6 / 16.6 |
| behind a still window | 22.6 / 30.4 / 32.1 / 32.5 | 23.3 / 30.4 / 31.9 / 32.2 | 22.9 / 29.9 / 31.8 / 32.1 |
| two at once: in front | 10.1 / 16.8 / 17.0 / 17.0 | 9.0 / 16.4 / 16.6 / 17.0 | 8.9 / 16.4 / 16.6 / 16.6 |
| two at once: behind | 23.1 / 30.2 / 32.2 / 33.0 | 23.2 / 30.6 / 32.0 / 32.6 | 23.2 / 30.4 / 32.2 / 32.9 |
| two at once, limit off: behind | 9.2 / 16.8 / 17.0 / 17.1 | 9.1 / 16.4 / 16.6 / 16.9 | 9.4 / 16.4 / 16.6 / 16.6 |

The window behind was late for 77 to 82 % of its inserts with the limit, and for none without it.

## The covered window

In row a, one insert took 9,244 ms. The raw log shows macOS calling that window not visible from
0.56 s to 9.80 s after it opened, and no frame came in that time. It was drawn as soon as it was
visible again. Run 3 of the old row has one insert of 9,175 ms; that program keeps no raw log, so the
same cause is likely but not shown. No option tried here changes this.

## What was wrong with the old measurement

It never stamped another window's edit: the log gives no sign of it in any row. But it took its
random moment from the display's refresh (16.7 ms) and counted from the last frame. In a slowed
window every insert therefore fell in the first half of a 33.3 ms gap, and the wait looked longer
than a person's would be. It did not record which window was active, so the cause could not be seen.

## Not shown

- That this was the cause on 21 December: the numbers match, but that run did not record which
  window was active.
- Real key presses. The harness calls the input handler directly. A person types into the active
  window, which was never late here except when covered.
- Displays faster than 60 Hz, Low Power Mode (GPUI has a second limit for it), other machines.
- A tiling window manager was running and moved the large windows. The rows f and the GPUI-only rows
  use small windows, which it left alone.
