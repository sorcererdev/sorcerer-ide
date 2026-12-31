# Notes that are drawn, and one sign for waiting

2026-12-31. Status: **proposed.** The way to draw the notes (C in section 2) is chosen. The rest waits for a yes.

## 1. Why, and what it is to be

The first real use of the notes showed `- [?x1] where is the code for the home screen?`, and below it an answer as raw
Markdown. The person who uses the editor asked for better loading indicators, and for marks that are "custom parts of the
editor rendering", polished and simple, and "not a bunch of jumbled and special text".

**Goals**

- A question or a task in the notes reads as a designed thing and not as syntax.
- Whatever is at work looks the same everywhere, and is seen without reading.
- `notes.md` stays plain text, and `src/kernel/note_line.rs` stays the only reader of a mark.
- The cursor never goes where text is hidden, and sees what it can delete. There is no new mode of editing.

**Not goals:** a preview of Markdown (tables, links, images), folding of answers, another file format, a progress bar, and
the task view of #54.

**It has failed if** the text jumps when the cursor comes to a line, a key changes something unseen by surprise, the
window paints while nothing is at work, or a person still cannot tell what is at work from what is not.

## 2. Approaches

### The notes

| | What is drawn | For | Against |
|---|---|---|---|
| A | a glyph over the mark, cell for cell | changes nothing in the model | texts begin at ragged columns, and the cursor walks through six to ten blank cells |
| B | the raw mark on the cursor's line, a glyph elsewhere | known from other editors | rows move under `j`, and every line has two states |
| **C** | **the mark is before the line's edge, with a sign of two cells in its place** | the model is there already: a block hides its indentation so | wrapping and a few keys learn of it |

C is chosen. A `Line` has a start, where it begins in the file, and an edge, where it is drawn from. The mark becomes hidden
bytes before the edge, as shared indentation is. A mark is at byte 0 of its line, so a block that has one hides no
indentation, and the two are never on one line.

### Waiting

| | What is seen | For | Against |
|---|---|---|---|
| A | the words of today, after a delay | cheap | nothing says that it is alive |
| B | a spinner that turns with each frame | smooth | asks for frames for as long as an agent works, which can be minutes |
| **C** | **a star that twinkles on the timer of the start page's stars** | one mechanism, there and tested; one paint in 700 ms | it is calm: no smooth turning |

C is the pick.

## 3. The sign of a line

```
○ a question that is not given yet
✦ a question at work
● where is the home screen?
  • The start page is in view/src/start_page.rs
□ a task that is not given yet
■ a task that is done
✕ a task that failed
  failed: why
```

The shape says what it is, and the fill how far it is.

| State | Question | Task | When |
|---|---|---|---|
| Open | `○` | `□` | the mark is open, or says `Given` for a task that the core does not know, as after a restart: `enter` gives it again |
| At work | `✦` | `✦` | the mark says `Given`, and the core knows that task; also in the moment after its end, until the mark says how it ended |
| Done | `●` | `■` | the mark says `Done` |
| Failed | `✕` | `✕` | the mark says `Failed`; in the color of a fault |

- The window paints the signs as shapes, so they do not depend on the font. The glyphs here are for reading.
- The number of the task is not drawn. The panel of `space r` still has it.
- The status row says `task 3 answered: space p` today. It is to have the first words of what was asked in place of the
  number, and still the key that leads there: `answered: where is the home…  space p`. So for one that failed.
- Only `.sorcerer-ide/notes.md` has signs. In another Markdown file the same text is an item of a list (section 5).

## 4. The keys at a hidden mark

One rule: **a cursor goes by the edge, and whole lines go by the start.** What follows from it:

| What is done | What happens |
|---|---|
| `0`, `^`, `I`, `h`, a click on the sign | the cursor is at the edge |
| `x`, `d w`, `c w`, a selection of characters in the line | the mark is not reached |
| `c c` | the text goes and the mark stays |
| `d d`, `y y`, `p` | the whole line, with its mark |
| a selection of characters over several lines | the marks of the lines that begin in it are in it, so a paste gives the same notes |
| `/` | a match is what is drawn; nothing is found in a mark |
| `u` | the sign follows the text |
| a `- [ ] ` typed by hand | at its last blank it is a mark: it hides, the sign is there, and the cursor is at the edge |
| a mark that is off by a byte | is text, as today |

Three keys need a rule of their own, all at the edge while typing:

- **`backspace`** takes the mark off, and the line is a note. A second one joins it to the line above.
- **`enter`** puts a blank line above, and the marked line stays whole. It would else leave a mark with no text above, and
  its text as a note below. Anywhere else in the line it breaks that as today, and what goes below is a note.
- **`space q` and `space t`** on a marked line with no text make it a question or a task, in place of what it was. On a
  line with text they begin a new one below, as today.

While an agent is at work on the line, `backspace` at the edge, `space q` and `space t` leave its mark alone, and the
status row says `the agent is at work on this line`: by that mark the core finds where the answer goes. `d d` takes the line
out as today, and the answer is then in `space r` alone.

`Line::first_non_blank` reads the whole line today, and so gives the `-` of the mark. It is to look from the edge on. `^`,
`I`, `has_text` and the third rule above follow from that, and every place that asks it is to be looked at. One of them
would else delete a mark: `GivenIndent` (`view/src/changes.rs`) has the blanks from the line's start on, and takes them out
when nobody typed behind them. It is to have them from the edge on.

**Wrapping.** Only `row_starts.rs` breaks a line. A marked line has two cells less, and its other rows begin two cells in,
under its text.

## 5. Markdown

A character may be drawn as another one or as a blank, in its own cell. So no column changes, and neither does the cursor.

| In the file | Drawn |
|---|---|
| `- ` or `* ` that begins an item | `•` |
| code in backticks | a soft tint behind it; the backticks are blank and are the edge of the tint |
| `**bold**` | bold, the asterisks blank |
| a fenced block | tinted; the lines of the fence are faint |
| the other rows of an item that wraps | begin under its text |

**On the lines that a cursor or a selection is on, the backticks and asterisks are drawn faint and not blank.** They are
text that a key can delete, so whoever is there sees them. They have their cells in either case, so nothing moves.
`/` finds them, as any other text that has a cell.

Headings keep their color. Links, tables, italics, numbered lists, quotes and HTML stay as they are. This holds for
every Markdown file and not only the notes. In another file `- [ ] x` is an item, so it has the `•`, and its `[ ]` stays.
The inline grammar is in the `tree-sitter-md` that the view uses already.

## 6. Waiting

**An agent at work** takes seconds to minutes. Its star is there as soon as the core says that it started.

| Place | Today | Then |
|---|---|---|
| its line in the notes | `[?~1]` | the star as its sign |
| the status row | `1 task working` | `✦ 1 at work` |
| the header of its task | `working since 14:05: replace_node` | `✦`, then the time it began and the last tool |

**A request to the core** mostly takes milliseconds. For the first 250 ms nothing is shown, and then a star.

| Place | After 250 ms |
|---|---|
| the history | `✦ history`, in place of `reading…` |
| the search | `✦ reading the repository` |
| a key that waits, rows of the tree, the first connection | `✦` at the left of the status row |

- The star is bright and faint by turns, one step in 700 ms (`STAR_STEP`), on one timer for the whole window.
- With nothing at work in sight, or in a window that is not the active one, there is no timer and no paint. With reduced
  motion the star stands still, and is there all the same.
- Each wait has its 250 ms from its own beginning, on a timer of its own, as the menu of the keys has (`KEYS_WAIT`). The
  moment that is there (`A_MOMENT`) does not serve: it runs on for another wait, and its end has things read. A wait that
  ends before shows nothing.
- It says when the work began and not how long ago, as the view reads no clock.
- What an agent does now is said in its header and not on the line in the notes. That can be added once use asks for it.

## 7. Where it goes

- **The core:** nothing changes, and neither do the messages.
- **The view:** the hidden length of a line, the two cells in `row_starts.rs`, the sign as a value in the frame (its kind, its
  state and whether it is bright), the three keys, the runs of Markdown, the step of the stars, and the moment. What a block
  hides of its indentation (`HiddenIndent`) stays apart from the marks: a line with only hidden blanks is empty in the file,
  and one with only a mark is not.
- **The window:** paints the signs, the tint and the bold, and has the one timer.

**CLAUDE.md**, at "The view shows the core's text and no other":

> A line of the notes is drawn without its mark, as a block is without its indentation: the mark is before the line's edge,
> and no cursor goes into it. A sign of two cells that is no text stands in its place. In Markdown a character may be drawn as
> another or as a blank, in its own cell.

And at "What moves in the window":

> What is at work is a star. All stars go on by one step at a time on one timer (`STAR_STEP`), which asks for a paint and for
> no frame, and stand still with reduced motion. A wait for the core shows nothing for a moment.

`.sorcerer/scry.toml` and `docs/architecture.md` get the same rules.

## 8. Tests

- The frame of each state of a line, and a table of the keys of section 4, also on a marked line with no text and on the
  first line of the notes.
- Any keys by chance: no cursor is ever in a mark, and a mark is whole or gone.
- Wrapping at three widths, also with one too narrow for the sign and a word.
- No star before the moment, and none after a wait that was shorter.
- In the window: each sign as it is painted, no timer at rest or with reduced motion, and no frame asked for by a star.

## 9. The order

Each step can be merged by itself.

1. **Large.** The mark behind the edge, plain signs, wrapping and the keys. This one has the risk.
2. **Small.** Signs painted as shapes, and an open sign for work that nobody does any more.
3. **Medium.** The star: in the sign, the status row and the task's header.
4. **Medium.** The moment before a wait is shown, in the history, the search and the status row.
5. **Medium.** Bullets and code.
6. **Small.** Bold, fences and the rows of an item.
