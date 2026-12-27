# Window, part 3: edits

Status: approved, 2026-12-26.

This is the design of part 3 of [the window design](2026-12-25-window-design.md) (section 8,
third row). It builds on [part 2](2026-12-25-window-2-keys-design.md) and on what
[part 2's report](../reports/2026-12-26-window-2.md) left open. The window design already settles
the core's half (its sections 5.2 to 5.5); this document repeats none of it and settles the
view's half: how an operator waits, what one change is, and how a row of actions lives with an
edit that is not yet answered. Where this and the window design disagree, the window design wins.

## 1. Why

Part 2 gave a cursor, selections and keys. Nothing changes text yet. Part 3 makes the window
edit: typing, `d` and `c`, paste, undo, repeat, save, and an agent's change appearing while a
person watches.

Part 2 is judged by whether the Vim rows are only rows. Part 3 is held to the same measure, and
part 2's report found two places where that cannot yet be done:

- **`c` cannot be a row.** With nothing selected, `["operator delete", "set mode insert"]` gives
  the operator up at its second step, because `set` is not a motion.
- **`d y` would delete a line.** The context `waiting` says that an operator waits and not which,
  so one layer binds the doubled key of every operator.

Neovim solves both inside its code: `c` is an operator that enters insert mode itself, and `cw`,
`cc` and `dd` are special cases written there. This editor does not know a mode, so the same
things must be said in the mapping.

## 2. The example

`src/platform/adapters/fixed_clock.rs`, version A, as one whole-file block. Line 36 is
`        self.time` and `time` is bytes 1033 to 1037. The cursor is on the `t`, byte 1033, in
normal mode.

| Keys | Actions the mapping names | What happens |
|---|---|---|
| `c` | `operator change`, `set mode insert` | Nothing is selected, so `change` waits and `set mode insert` waits with it. `waiting` is `change` |
| `w` | `move next_word_end` (the layer of `waiting == change`) | The operator takes bytes 1033 to 1037. Edit 1 is sent, in group 1. The rest of the row waits for the reply |
| (the reply) | | The copy now reads `self.`, the register holds `time`, the cursor is at byte 1033. Then `set mode insert` runs. Typing is in force, so the change stays open |
| `n` `o` `w` | `insert_text`, three times | Edits 2, 3 and 4, in group 1 |
| `escape` | `set mode normal`, `move left` | Typing is no longer in force: the change closes. The cursor is on the `w` |
| `u` | `undo` | Group 1 is taken back: four edits, and the text is version A again |
| `ctrl-r` | `redo` | The line reads `self.now` again |
| `j` `.` | `move down`, `repeat` | The recorded change runs again from the cursor: its actions and the text `now` |
| `d` `y` | `operator delete`, then `operator copy` | `y` is not bound while `delete` waits, so the base layer's `y` is found: an operator, which gives the waiting one up. Nothing is deleted |

The first design's own example (`36G`, `A`, `(`, `)`, `Esc`, its section 2) holds as written
there, and is the run at the end.

## 3. Goals, non-goals, anti-goals

Goals

- The core's half, as the window design has it: `edit_text`, `settle`, `take_back`, the
  announcing port, `type_in_blocks`, `undo`, `redo`, `save_document`, `follow_changes`, and the
  push on a watching connection.
- The view's copy is kept in step by replies and pushes, and the selections follow the edits.
- Typing into the text, the operators `delete` and `change`, paste, undo, redo, repeat and save,
  as actions; and the rows of the built-in mapping for section 5.8 of the window design:
  `d c y` doubled, `D C x`, `p P`, `i a I A o O`, `.`, `u`, `ctrl-r`, `:w`.
- A composition sends one edit when it ends.
- The wait for the echo, and the measurements of the window design's section 7.
- The Neovim files grow to cover every key above.

Non-goals (not blocked)

- `r`, `s`, `J`, `~`, `>`, `<`, search, marks, macros, named registers other than `"+`.
- A count on an insert (`3 i`): the count is dropped.
- Repeating a change that was made on a selection in a visual mode (5.6).
- Blocks from several files, the add list and the store of blocks: part 4. A selection that
  crosses two blocks is still edited rightly (one edit for each block).
- Carrying node ids over an undo that does not return to a known version (the window design's
  known limit).

Anti-goals

- Those of the window design and of part 2. No key is handled outside the mapping, and no mode
  is named in the editor's code.
- A rule in the editor that exists for one Vim key. Where Vim needs a special case, it is a
  target, an object or an action named for what it does, bound in a layer.
- Text painted that the core has not confirmed. The view shows the core's text and never a guess.

## 4. Approaches

### 4.1 How an operator that waits is followed by more steps

1. **The operator carries the rest of its row (chosen).** The actions after a waiting operator in
   the same binding wait with it, run once it has acted, and are dropped when it is given up.
   `waiting` holds the operator's name, and `change` is an operator of its own. One row means the
   same with a selection (the operator acts at once and the row goes on) and without. Repeat gets
   one unit to record.
2. **An argument on the operator**, such as `operator delete then insert`. The same machine with
   a second way to say "what comes next", and a row for a selection would still be a list.
3. **No waiting operator.** `d` sets a context of the mapping's, and each motion in that layer is
   bound to a list that selects, deletes and sets the mode. It is all rows, but every motion is
   written once for each operator, a count between the operator and the motion needs a new rule,
   and the key list loses its filter.

The maintainer chose the first.

### 4.2 What one change is

`u` takes back one group and `.` repeats one thing. The editor has no mode to say where either
begins and ends.

1. **A row, and the typing that follows it (chosen).** The edits of one row are one change. If
   typing into the text is in force when the row ends, the change stays open until it is not. The
   same unit is the undo group and what repeat records. No row of the mapping says so.
2. **The mapping marks it**, with actions such as `begin_change` and `end_change`. More freedom,
   but every editing row carries them, and a person's mapping can get them wrong and break undo.
3. **Each key is its own change.** `u` after a typed word would take back one letter, and `.`
   could not repeat `c w` and its text.

The maintainer chose the first, and that a move while typing closes the change.

### 4.3 The order of building

Two plans and two pull requests, in this order: the core's half, then the view's half. The core's
half can be tested whole through its commands and the socket before the view uses it. The author's
call.

## 5. Design

### 5.1 The core's half

Built as the window design says in sections 5.2 to 5.5, with nothing changed here:

- `kernel`: the function that follows a range, which may be empty, through kept bytes and says
  whether it was touched.
- `workspace`: `edit_text`, `settle`, `take_back`; changes numbered, `file_changed` carrying its
  edits; the port `Announcements`.
- `documents`: `type_in_blocks`, `undo`, `redo`, `save_document`, `follow_changes`; blocks follow
  their text; the events `block_changed` and `file_saved`.
- `protocol`: the new requests, and pushes between replies on a watching connection.
- `src/main.rs`: the thread that passes events on and calls `settle`.
- `tool_server`: the refusal text for `not_parsing`.

`blocks_changed`, `block_lost`, `remove_block`, `DocumentStore` and `files` stay in part 4.

One addition the view needs: **the reply to `undo` and `redo` carries the edits that were made**,
as the reply to `type_in_blocks` does, so the view brings its copy up to date and places the
cursor from the reply alone.

One change to the window design, which had the window choose the number of a group: **the core
gives out the group numbers.** The core outlives a window, and the groups belong to the document,
so a window that counted for itself would use a number a second time when it is opened again, or
beside another window. `type_in_blocks` takes either "a new group" or the number of a group
already given, and its reply says which group the edits are in. One edit is in flight at a time
(5.3), so the view always has the number before it sends the next edit of the change.

### 5.2 An operator that waits

This replaces the first point of part 2's section 5.6. The rest of that section holds.

- `operator <name>` with a selection that covers something acts at once, and the row goes on to
  its next action.
- With every selection empty it **waits**. What happens to the rest of its row:
  - If the next action in the row is a motion or an object (`move`, `extend`, `select`), the
    operator takes it at once, and the row goes on after it.
  - Otherwise the rest of the row waits with the operator. These are its **carried steps**.
- When a later key gives the motion or object, the operator acts, and then the carried steps run
  in order, as if the row had gone on.
- When the operator is given up (part 2's rule says by what: `cancel`, an action that is no
  motion, an unbound character, a target that is not found), the carried steps are dropped and
  not run.
- An empty object counts as acted on: after `c i (` on `()` the carried steps run and the cursor
  is between the brackets.
- A carried step that is itself an operator, with nothing selected by then, waits in its turn with
  what is left. Nothing special is written for it.

The context `waiting` is `nothing`, or the name of the operator that waits: `copy`, `delete` or
`change`. A layer for every operator tests `waiting != nothing`.

```toml
keys."d" = "operator delete"
keys."c" = ["operator change", "set mode insert"]
keys."x" = ["operator delete", "move right"]
keys."D" = ["operator delete", "move line_end"]
keys."C" = ["operator change", "move line_end", "set mode insert"]

# What every operator takes.
[[layer]]
when = "waiting != nothing and prompt == closed"
keys."i w" = "select inside_word_or_whole_lines"
# ... the objects, and `w` and `b`, as in part 2

[[layer]]
when = "waiting == copy and prompt == closed"
keys."y" = "select line"

[[layer]]
when = "waiting == delete and prompt == closed"
keys."d" = "select line"

[[layer]]
when = "waiting == change and prompt == closed"
keys."c" = "select line"
keys."w" = "move next_word_end"
```

The three operators:

| Operator | What it does to what it takes |
|---|---|
| `copy` | Puts it in the register. As in part 2 |
| `delete` | Puts it in the register and removes it. Whole lines go with their line ends; when they are the last lines of a block, the line end before them goes instead |
| `change` | As `delete`, but whole lines keep a place to type: the text from the first line's first non-blank to the last line's last character is removed, so one line is left with the first line's indent |

`change` knows nothing of a mode. That a person then types is the mapping's `set mode insert`.

Where the cursor is after `delete` and `change` is Neovim's, recorded in the Neovim files. The
rules expected: at the start of what was removed; after whole lines are deleted, on the first
non-blank of the line that took their place, or of the last line left; after `change` of whole
lines, at the end of the indent.

### 5.3 A row that edits waits for the core

The window design says: one edit is in flight at a time, input that arrives before its reply
waits, and the frame shows the core's text. For the view this means running a row can stop and go
on.

- An action that edits works out its edits from the copy and the selections, hands the view a
  request (`type_in_blocks`, `undo`, `redo` or `save_document`), and the row **pauses**. The
  actions left in the row, with any carried steps, are kept.
- While a request is in flight, every key, click and drag joins a queue. The wheel and a resize
  are taken at once: they change no text and no selection.
- When the reply comes:
  1. the copy is brought up to date from it;
  2. every selection is followed through the edits (5.4);
  3. the cursor is placed where the action says (after typed text; 5.2 for the operators);
  4. the rest of the row runs, and may pause again;
  5. the queue is taken, one input at a time, until it is empty or a row pauses.
- A refusal shows its text in the status row. The rest of the row and its carried steps are
  dropped, what waits is dropped, and the queue is still taken: the keys were typed.
- An action that reads the clipboard pauses in the same way, for the window's answer (5.7).
- With the in-process link of the tests the reply is there at once, so a test presses keys and
  reads the frame as in part 2.

One request holds all the edits of one action: a `delete` with three selections is one
`type_in_blocks` with three edits, all applied or none.

### 5.4 The copy and the selections follow edits

- A reply, and a push, give for each block the edits made, the new version and the change's
  number. The view applies them to its copy. A push whose number the view has had in a reply is
  skipped.
- An anchor or a head is a byte in a block. It is followed through each edit as the kernel
  follows a point: before the edit it stays, after it it moves by the difference, and inside
  removed text it lands where that text was. Text put exactly at a head by someone else leaves
  the head before it; the view's own typed text leaves the head after it.
- This replaces part 2's rule that a head "keeps its byte or goes to the nearest place before
  it". After following, the heads rest as the settings in force let them.
- A push while a request is in flight is applied when it comes. The edit in flight was measured
  in an older version, and the core follows it forward (the window design, 5.2); its reply brings
  the changes in order.
- A push does not close an open change, drop what waits, or move the window. If the head was in
  view it stays in view.

### 5.5 Typing

A fifth setting on a layer, beside `cursor`, `rests`, `selection` and `move`: **`typed`**, which
is `nowhere` (the start) or `into_the_text`.

- With `into_the_text` in force and the prompt closed, a typed character that no layer binds is
  `insert_text` into the document. With `nowhere` it is `cancel`, as in part 2. With the prompt
  open it goes to the prompt, whatever the setting.
- `insert_text <text>` in the document: with a selection that covers something, the text takes
  its place; with an empty one, the text goes in at the head. The head is left after the text.
  It needs a cursor in a block, and not the setting: the setting only says what
  an unbound character does. So `insert_text` may be bound, or asked for in the prompt, in any
  layer. No edit is made in a block that is lost, behind or unreadable: it is refused with the reason
  (changed on 2026-12-27; the edits needed "a block that is not lost").

```toml
[[layer]]
when = "mode == insert"
cursor = "bar"
rests = "anywhere"
typed = "into_the_text"

[[layer]]
when = "mode == insert and prompt == closed"
keys."escape" = ["set mode normal", "move left"]
keys."backspace" = "delete_back"
keys."enter" = "break_line"
```

The rows into typing are lists: `i` is `set mode insert`; `a` is `move right` and then the mode,
in a form that may pass the last character; `I` and `A` go to `first_non_blank` and `line_end`
first; `o` and `O` are `open_line below` and `open_line above`, then the mode. A count before any
of them is dropped.

A composition (a dead key, an input method) is held in the view and drawn by the window. When it
ends, its text is one `insert_text`. While it lasts no key reaches the mapping.

### 5.6 A change: one undo, one repeat

- **A change begins** with a row that makes an edit, or that leaves `typed = into_the_text` in
  force where it was not before.
- **It stays open** while `into_the_text` is in force. Every edit made meanwhile belongs to it.
- **It closes** when a row ends and `into_the_text` is not in force. It also closes, while still
  typing, after a row that makes no edit and moves a head (`move`, `extend`, `select`,
  `collapse`, `place_cursor`, `drag_selection`): a click in the middle of typing starts another
  change at the next edit.
- A change that made no edit is forgotten (`i` and then `escape`).

A change is two things at once:

- **The undo group.** The first `type_in_blocks` of a change asks for a new group, and its reply
  gives the group's number (5.1). Every later edit of the change names that number. `undo` and
  `redo` are the core's (`documents`); the view keeps no history of text. After either, the cursor
  goes to the start of the first edit in the reply, as Neovim's does. `undo` and `redo` close an
  open change first.
- **What repeat records.** The actions that ran in the change, in order, each with its arguments,
  the count and register it used, and the text typed: for the example, `operator change`,
  `move next_word_end`, `set mode insert`, `insert_text "now"`, `set mode normal`, `move left`.
  Runs of typed text are joined, and a `delete_back` takes from the run before it where it can.
  Never keys.

`repeat` runs the last recorded change as one row, from where the cursor is now. A count typed
before it takes the place of the recorded count. What it does is a new change with its own group,
and the record is kept as it was. With nothing recorded it cannot run.

A change whose first edit acted on a selection that was not empty when its row began (a visual
`d`) is an undo group but is not recorded: `.` after it repeats the change before. Neovim repeats
it over text of the same size; that is left for later, and the Neovim file marks it.

A change that began while typing was already in force (after a click in the middle of typing) has
a record that starts at its first edit, with no row that turned typing on. A change that a move
closed has a record that ends at its last edit. Either is repeated as it stands: its text goes in
at the cursor and the mode is left alone. `insert_text` can run for it because the action needs
only a cursor (5.7). Where Neovim leaves the cursor differently, the Neovim file marks it.

### 5.7 The new actions

| Action | What it does | Needs |
|---|---|---|
| `operator delete`, `operator change` | 5.2 | a cursor |
| `delete`, `change` | Act on the selections; never wait, as `copy` does not | a selection that covers something |
| `insert_text <text>` | Also types into the document (5.5) | the prompt open; or a cursor in a block |
| `delete_back` | Removes the character before each head; at a line's start, the line end before it; at a block's start, nothing | a cursor in a block |
| `break_line` | Ends the line at each head and begins one with the same indent | a cursor in a block |
| `open_line below`, `above` | Makes an empty line below or above each head's line, with that line's indent, and puts the head on it | a cursor |
| `paste after`, `before` | Puts the register's text in. Characters go after or before the head; whole lines go below or above its line. With a selection that covers something, the text takes its place and the register then holds what was there. A count pastes that many times | a register that holds text |
| `undo`, `redo` | The newest group of the document, taken back or made again | |
| `save` | `save_document`. The status row says what happened to each file. Short name `w` in the built-in mapping | |
| `repeat` | 5.6 | a recorded change |

- `delete` and `change` fill the unnamed register as `copy` does, with characters or whole lines.
  With the register `+` waiting, the text goes to the clipboard too.
- `paste` with the register `+` reads the clipboard: the view asks the window with an effect, the
  row pauses (5.3), and the window answers with an input that carries the text.
- A new line gets the line end of the line it is made from, and `\n` in a block with no line.
- The indent of a new line is the blanks at the start of the line it is made from, as Neovim's
  `autoindent` gives. **An indent nobody typed after is taken out again.** When `break_line` or
  `open_line` gave a line its indent and the line still holds nothing else, the indent is removed
  when the head leaves the line or the change closes. It is one more edit of the same change, made
  by the editor and not by a row, so it is not in the record: a repeat makes it again by the same
  rule.
- Every action above is in the registry with its sentence, so the key list and the prompt have
  them.

### 5.8 The frame and the window

- The frame gains nothing but a bar cursor in use, the composition's text at the cursor, and the
  header row's "unsaved" mark, which now changes.
- The window gains: the input handler for compositions (UTF-16 ranges to bytes); the effect that
  reads the clipboard; reading pushes from the link between keys; and the wait for the echo: after
  an input that put a request in flight, it waits up to 4 ms for the reply before it paints.

### 5.9 Before the features

Two things part 2's report asked for come first in the view's plan, with no change in behaviour:

- **The state of the keys leaves `view.rs`**: the mapping, the contexts, what waits, the keys so
  far and the prompt become one value, which keeps `waiting` and `prompt` in step with the
  context by itself. The paused row and the queue of 5.3 then have a home.
- **"The whole lines from here to there" gets one home.** It is worked out in four places today,
  and `delete` leans on it. With it, a range that ends after a line end under `with_its_ends` is
  looked at again: `v $ d` must take the line end.

## 6. Tests

- **Core**: those the window design lists in its section 7 for these commands. The example of its
  section 2 is a test: the two edits, `not_parsing` in B, the agent's two ids in C, `u` back to A.
- **View**, through keys and the built-in mapping against an in-process core:
  - the example of section 2 above, row by row;
  - `c f x` with no `x` leaves the mode and the text; `d y` deletes nothing;
  - keys typed while a request is in flight are run after its reply, in order (the test holds
    the reply back by hand; no sleeping);
  - a push from another author moves a head, does not close an open change, and is skipped when
    its number came in a reply;
  - a refusal drops the rest of a row and shows its text;
  - a composition sends one edit.
- **The base is not Vim-shaped**: "delete a word" as Helix orders it (`select`, then `delete`)
  and as VS Code binds it (`extend`, then `delete`) give the same text and the same register as
  `d w`'s row, and a typing layer with no mode of Vim's types text.
- **Vim against Neovim**: the recording script and the files grow to cover `d c x D C p P`,
  `i a I A o O`, `backspace` and `enter` while typing, `.`, `u` and `ctrl-r`, with the text
  expected as well as the cursor, mode and register. A difference is marked with its reason, as
  in part 2.
- **Window**, on macOS: a composition reaches the view as one text; the clipboard is read for
  `"+p`.
- **Measurements**, as the window design's section 7: a key to the end of paint, alone and with
  an agent editing; `type_in_blocks` through the socket.

## 7. Calls made by the author, open to overrule

Decided by the maintainer: an operator carries the rest of its row, `waiting` names the operator
and `change` is an operator of its own (4.1); a change is a row and the typing that follows it,
and a move while typing closes it (4.2); an operator takes the next motion in its own row.

The rest are the author's.

1. Two plans and two pull requests: the core's half, then the view's (4.3).
2. Typing is a setting on a layer, `typed` (5.5).
3. No text is painted before the core confirms it; a row pauses at an edit, and keys wait in a
   queue (5.3). The window design said so for typing; this extends it to every action.
4. Selections follow edits as points; someone else's text at a head leaves the head before it
   (5.4).
5. A push does not close a change or drop what waits (5.4).
6. A refusal drops the rest of the row but not the keys in the queue (5.3).
7. A change that made no edit is forgotten; a change on a visual selection is not recorded for
   repeat (5.6).
8. `repeat` with a count replaces the recorded count (5.6), as in Neovim.
9. `change` on whole lines keeps the first line's indent; a new line copies its indent (5.2,
   5.7). Neovim's defaults are the measure.
10. A count before a key that begins typing is dropped (5.5).
11. `paste` over a selection leaves what was replaced in the register (5.7), as in Neovim.
12. The reply to `undo` and `redo` carries the edits (5.1).
13. `blocks_changed`, `block_lost` and the store stay in part 4 (5.1).
14. The clipboard is read by an effect and an input, not sent with every key (5.7).
15. **The core gives out the group numbers** (5.1). The window design had the window choose
    them; two windows, or one opened again, would then use a number twice. This is the one place
    where this document changes the window design.
16. `insert_text`, `delete_back` and `break_line` need a cursor and not the setting `typed`, which
    only says what an unbound character does (5.5). So a record that begins with typed text can be
    repeated from anywhere, and a mapping with no modes can bind them.
17. An indent the editor made and nobody typed after is taken out again (5.7), as Neovim does, so
    that no line of blanks is saved.

## 8. Left to the builder

- The wire form of the new requests, replies and pushes.
- The spelling of the setting `typed` and its values, and of the new actions and targets.
- How the view holds a paused row, the queue and the record of a change.
- Which further targets and objects Neovim's edges need for `d` and `c`, found from the Neovim
  files as in part 2, each named for what it does.
- The rows of `vim.toml`, within section 5.
- How the window reads pushes without a thread of the view's own.
- Budgets for the measurements, set from the first run.
- What `spellbook` can check of the new rules; gaps are noted, not scripted around.

## 9. Run at the end

By the maintainer, with a core serving and `fixed_clock.rs` in the window.

1. The first design's example: `36G`, `A`, `(`, `)`, `escape`. The line reads `self.time()`.
2. `u`: both characters go. `ctrl-r`: both come back. `u` again.
3. The example of section 2 above: `c w`, `now`, `escape`, `u`, `ctrl-r`, `j .`.
4. `d d`, then `p`: the line is below where it was. `u` twice.
5. `d y`: nothing is deleted.
6. `"+ y i w` on a word, then `"+ p`; then paste text copied in another program.
7. Type a letter with an accent by a dead key: one character arrives, never the accent alone.
8. `:w`: the header row loses its unsaved mark, and `git diff` shows the change.
9. From a terminal, an agent's `replace_node` on `now`: the window shows it while you watch, and
   the cursor stays on its text.
