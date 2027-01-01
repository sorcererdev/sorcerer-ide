# Live progress

2027-01-01. Status: **a draft, to be approved**. The look was chosen from a moving picture of three: the header that glows.
It is built after `2027-01-01-flat-notes-design.md`.

## 1. Why

An agent at work is a small star and a start time, and its answer comes all at once at the end. That is too little to see and
too long to wait for. It is to be obvious that work is going on, and the answer is to be read as it is written, with no clutter.

## 2. What it is to be

```
─ ✦ question ─────────────────────  0:04     the header glows, a light passes over it
Why does `since` return zero?
reading src/clock.rs                         one line, which replaces itself
```

and then

```
─ ✦ question ─────────────────────  0:12
Why does `since` return zero?
─ answer ────────────────────────────────
A clock can be set back while a task ru      it is written here
```

- **The header** of what an agent works on has a band and letters in the accent color of the theme. A soft light passes over it
  from left to right in 2.6 s. At its right end a clock counts up: `0:04`, `12:30`, `1:02:30`.
- **One line** below the question says what the agent does now: `thinking`, `looking for since`, `reading src/clock.rs`,
  `changing src/clock.rs`. The next one pushes it up and out, in 220 ms. No list of steps, and no count.
- **The answer** is written where that line was, and has its header from the first word.
- **The status row** of the code says `✦ 1 at work 0:04`, with the clock of the one that began first.
- **At the end** the glow fades in half a second, and the header says `● question  answered 18:04`.

**It has failed if** something that arrives moves the row of the cursor or what is being read, if a key waits for it, or if
the window paints while nothing is at work.

## 3. Approaches

1. **What is said lives in the task, and the block comes at the end** (chosen). The window draws the line and the words from
   the news of the tasks. The answer becomes a block when the agent has ended, as now. No store, history or file hears of half
   an answer.
2. **The answer is a block from the first word.** Its text would be edited many times in a second, and each edit is a change of
   a file that the history, the review and the store follow.
3. **The window reads the program itself.** The least delay, but then the window does what the core does.

## 4. How

- The program is started with `--include-partial-messages`. Tried on 2027-01-01 with version 2.1.358: the words come a few at a
  time, and a tool is named as soon as it is called. A program that sends no parts gives its answer whole, as now.
- What the agent does is told from the name of the tool and the file or the name that it was called with. The name of the tool
  comes first, so the line says `reading` at once, and the file when the whole call has come. Those go into no log and no store.
  A tool that the core does not know is told by its name.
- News of a task goes to the windows at most 10 times in a second, and sends what was added to the words and not all of them
  again. The last news goes at once. A window that opens meanwhile, or that missed news, gets all the words so far with the list
  of the tasks.
- **Words before the answer.** An agent can write a few words and then go on reading. Where it calls a tool after them, the
  words give way to the line again. What stays is what the agent said last.
- **The place of the reader** is kept by the rule for a list that is taken: the row of the cursor stays where it is, and with
  the cursor elsewhere the first row that is seen. So rows come in below it, or push what is above it up. Nothing slides.
- The words that are not a block yet have no cursor, and can be read and not copied. When the block takes their place no row
  moves, and nothing flickers.
- The glow, the light and the clock take one timer, which runs while any agent is at work and the window is the active one. The
  window hands the time to the view, which has no clock. The light is painted only where its header is on the screen; else the
  timer paints once in a second, for the status row. With reduced motion the header has its color and the clock counts, with no
  light and no push.
- An agent that fails or is stopped: the header says so, as now, and the words that it had written go.
- The block can be closed while its agent works. Then the header alone glows.

The three timings are in `window/src/timings.rs`, to be judged by eye.

## 5. Tests

With a program that is played from a script, as the tests of `tasks` have it: the order of lines and words, words that give
way, news that is held to its rate with a fixed clock, and the row of the cursor through all of it. In the window: no frame is
asked for when nothing is at work.

## 6. Left to the builder

The words for each tool, the shape of the messages, and how the light is painted.
