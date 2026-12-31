# Notes with cards, and one sign for waiting

2026-12-31. Status: **proposed.** Decided: questions and tasks are cards, their answers are read-only, and the cursor goes
through an answer character by character. The rest waits for a yes. An earlier version hid the marks in the text and is
dropped: no text is to be hidden.

## 1. Why, and what it is to be

The first real use of the notes showed `- [?x1] where is the code for the home screen?`, and below it an answer as raw
Markdown. The person who uses the editor asked for better loading indicators, and for "custom parts of the editor
rendering", polished and simple, and "not a bunch of jumbled and special text".

The notes are free writing, and a question or a task is a card in it:

```
Ideas for the start page. The stars could react to typing.

 ● where is the home screen?                          answered
 │ The code calls it the "start page". It is in three files:
 │  • view/src/start_page.rs     what is on the page
 │  • window/src/start_page.rs   the color of each part

 ✦ make the stars slower                     working since 15:31

More of my own notes go on here.
```

**Goals**

- No text is hidden. Wherever the cursor can be, each cell is a character of the text it is in.
- A key changes only words that the person typed. The sign and the status are drawn around them, and an answer is only read.
- A card stays with its words, whoever changes the text around it.
- Whatever is at work looks the same everywhere, and is seen without reading.

**Not goals:** a preview of Markdown, cards in other files, a progress bar, and the task view of #54. What a person writes
in Markdown is drawn as it is, with its backticks and asterisks. Only answers are formatted.

**It has failed if** a card is away from its words or loses its answer, a key at the edge of a card needs explaining, old
notes are damaged, or the window paints while nothing is at work.

## 2. Approaches

| | The model | For | Against |
|---|---|---|---|
| A | one store with text items and cards in a list; `notes.md` is written from it | the place of a card is its place in the list | typing, undo and saving are made for files, so all of it is built a second time |
| B | each card, and each stretch of text between two, is a block | the list of blocks is there | a block is a part of a file, so each stretch needs one of its own; `o` makes a file and `dd` joins two |
| **C** | **`notes.md` has all the words, and a card is data on one of its lines** | editing is that of any file; the file stays readable; an older window shows plain notes | the answer is not in the file, so it has to be a second text among its lines |

C is the pick. The words of a card are a plain line of `notes.md`, with nothing in it that marks it. What the card is stands
beside the file, in `.sorcerer-ide/cards.json`.

## 3. How a card stays with its line

A change comes to the core's features with its exact edits, a person's as well as an agent's and the disk's. `review`
follows the lines that agents wrote through them (`LineEdit`). The cards follow by the same steps:

1. A card moves with its line.
2. Where its line is changed, it stays with the first line that comes in its place.
3. Where no line comes in its place, it is gone. The core keeps it until it ends.
4. Where a whole new line comes with exactly the words of a card that is gone, it is that card again.

By rule 4 `dd` and then `p` moves a card with its answer, and `u` brings back what `dd` took. Two cards are never on one line.

When the core starts and `notes.md` is another than the one it knew, each card goes to the nearest line that has its words.
One that finds none is put at the end, with its words. Nothing is lost.

## 4. A card

It has its kind (question or task), its line, its state, the time it was given, its answer or why it failed, its place in the
code where it was asked there, and whether it is folded. Its number is never drawn.

| State | Question | Task | At the right | Below |
|---|---|---|---|---|
| Open | `○` | `□` | | |
| At work | `✦` | `✦` | `working since 15:31` | |
| Done | `●` | `■` | `answered`, `done` | the answer, or what the agent said at the end |
| Failed | `✕` | `✕` | `failed` | why |

- The card says the state by itself, so the star stays until the end is written into it.
- A card that was at work when the core ended is open again, as today. So is one whose task was stopped.
- A card that was asked in the code shows its place at the right, `src/clock.rs:35`.
- What does not fit at the right is left out, and the words are never cut for it.
- The answer is made from the agent's Markdown once, into plain characters (`•` for a bullet) and what is bold or code, which
  has a soft tint. The cursor moves in those characters, so there too no text is hidden.

## 5. The keys

The words are one text, so most keys do what they do in any file.

| Key | What it does |
|---|---|
| `space q`, `space t` | makes a card of a blank line, or on a new line below; one `u` takes it back |
| `enter` | gives the card at the cursor, and gives a failed one again. On a task that is done it goes to its code |
| `dd` | takes the card out. `p` puts it in again, and `u` too |
| `yy`, `p` | copies the words, as a plain line |
| `x`, `cc`, typing | change the words, and the card stays |
| `v`, `V` over a card | select its words, and pass over its answer |
| `o` | a plain line below the card, drawn below its answer |
| `tab` | folds the answer, or shows it |
| `/` | finds in the words and in open answers |

While typing, at the edges of a card:

- **`enter` at the start of the words** puts a blank line above, and the card stays with its words. Rule 2 alone would leave
  it with the blank line. Elsewhere in the words it breaks the line, and the card stays with the first part.
- **`backspace` at the start of the words** makes the card a plain line, and a second one joins that to the line above. One
  `u` brings the card back with its answer. While an agent is at work on it, it stays, and the status row says so.

`enter` on a card with no words says `write what you ask first`.

**In an answer the cursor goes character by character**, as in any text, and only reads:

- Every motion works there: `h j k l`, `w b e`, `f`, `0 $`, `gg G`, a count, a click. `j` and `w` go from the words into an
  open answer, and on out of it at the end.
- `v` and `V` select, and `y` copies, with every object (`yiw`, `yip`). `Y` copies the whole answer. What is copied is what is
  seen, without the Markdown it was made from.
- A selection stays in the text it began in. One that began in an answer stops at its ends. One that began in the notes
  passes over answers, and so does an operator: `3dd` takes three lines of the notes.
- `enter` opens the code that is named at the cursor. Where none is, it opens the one that the row names, or the list to
  choose from where it names several.
- What would change the text does nothing, and the status row says `an answer can be read and copied, not changed`. `space q`
  and `space t` make a card below this one.
- `tab` folds the answer, and the cursor goes to the words of the card. It goes there too when the answer goes away, as when
  the card is given again.

## 6. Waiting

**An agent at work** takes seconds to minutes. Its star is there as soon as the core says that it started.

| Place | Today | Then |
|---|---|---|
| its card | `[?~1]` | the star as its sign, and since when |
| the status row | `1 task working` | `✦ 1 at work` |
| the header of its task | `working since 14:05: replace_node` | `✦`, then the time and the last tool |

**A request to the core** mostly takes milliseconds. For the first 250 ms nothing is shown, and then a star: in the
history in place of `reading…`, in the search before `reading the repository`, and else at the left of the status row.

- The star is bright and faint by turns, one step in 700 ms (`STAR_STEP`), on one timer for the whole window.
- With nothing at work in sight, or in a window that is not the active one, there is no timer and no paint. With reduced
  motion the star stands still.
- Each wait has its 250 ms from its own beginning, on a timer of its own, as the menu of the keys has (`KEYS_WAIT`).
  `A_MOMENT` does not serve: it runs on for another wait, and its end has things read.
- The status row says `answered: where is the home…  space p`, with the words and not the number of the task.

## 7. The core and the window

- **Requests:** `make_card`, `unmake_card`, `give_card` in place of `give_line`, and `fold_card`. `make_card` and
  `unmake_card` are groups of the history of the notes, so `u` turns them in order with what was typed.
- **The end of a task** is written into its card and changes no text. So `u` after `enter`, and a key behind an answer that
  arrives, do no harm any more (two faults of #69).
- **The cards are told** only to a window that asks for them (`watch_cards`). An older window could not read a message that it
  does not know. A newer window with an older core has the request refused, says that the core is to be started again, and
  shows plain notes.
- **The view** carries the cards through what it has typed and the core has not answered, by the rules of section 3, as it
  does with the lines to review.
- **An answer in the view** is a text with a number of its own, so a place in it is a block and a byte, as any place is. The
  motions, the rows of a long line and the copying are those of all texts. It is read and copied and never changed, as a
  block is that is out of date. `DocumentText` puts it between two lines of the notes, and that part is new: today a block
  is one stretch. The number is the window's own, and the core is never asked about it.
- **What an agent is told** is as today: the text above the card and the answers there, 8 KiB at most. No tool of an agent
  reads the cards or the notes.
- **Another program** sees the questions in `notes.md` as plain lines, and no answers.

**Old notes** are converted once, when there is no `cards.json`. Each marked line becomes a card: the mark and its place leave
the text, and what stands below a done or failed line becomes its answer. The old file is kept as `notes.md.before-cards`.

**The rules in CLAUDE.md** that change: the notes ("a line is given by its mark" becomes "a card is data on a line, and giving
it changes no text"), the view ("the view shows the core's text": the sign is two cells before a line, as a hang is, and an
answer is a text of its own that is only read), and what moves in the window (the star). `.sorcerer/scry.toml` and
`docs/architecture.md` go along.

## 8. Tests

- The core: the rules of section 3 for every kind of change, by hand and by chance; the start with a file that was changed
  meanwhile; undo and redo; the conversion of old notes of every state.
- The view: a table of the keys of section 5, a frame of each state, and any keys by chance: each card is on a line that is
  there, no line has two, no key changes an answer, and no selection has a part of both an answer and the notes.
- The window: no timer at rest or with reduced motion, no star before 250 ms, and no frame asked for by a star.

## 9. The order

The notes work after each step, and each can be merged by itself.

1. **Large.** The cards in the core: the store, the rules of section 3, undo, the messages. The window still shows the marks.
2. **Large.** The switch: the conversion, and the window draws the sign, the status and the answer, which the cursor passes
   over. The text of a block is cut into stretches with the answers between them. This has the most risk: today the rows of a
   block follow each other with nothing between.
3. **Large.** The cursor in answers: every motion, selecting, copying, `/`, the mouse, folding, and the edits refused.
4. **Medium.** Formatted answers, and `enter` on a path.
5. **Medium.** The star, in the card, the status row and the header of a task; signs painted as shapes.
6. **Medium.** Nothing for 250 ms, then the star, in the history, the search and the status row.
