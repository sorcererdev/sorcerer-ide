# The window edits code: documents, typing, keys and a first window

Status: approved by the maintainer, 2026-12-25.

This is piece 1 of four. Piece 2 shows agent changes inline as batches, piece 3 dispatches a task
from the editor, piece 4 puts a response on a change. Each has its own design. This document
names them only where piece 1 must leave room.

## 1. Why

Agents change every file of this repository through the core, and a person can only watch from a
terminal. The next step is a window: a person sees the code, moves through it, types, undoes and
saves, all through the same core, and sees an agent's edit the moment it lands.

The experience on top is expected to be redesigned with a UX designer. So the lasting value of
this piece is underneath, and the design is judged by three things:

- **The core gains what any window needs**: typed edits, undo, a channel that pushes changes, and
  `documents`.
- **Every behaviour is an action**, separate from the key, click or gesture that asks for it.
  Vim-like keys are one mapping file over the actions. The same base must carry an Emacs, VS Code,
  JetBrains or Helix style of mapping, and a person's own, without the editor changing.
- **Every dependency sits behind a wall**, the toolkit first, so that it can be replaced.

## 2. The example

Every example uses `src/platform/adapters/fixed_clock.rs`: 38 lines, 1,046 bytes, 116 nodes.
This is **version A**; its version starts `5613ed51`.

```
34  impl Clock for FixedClock {
35      fn now(&self) -> SystemTime {
36          self.time
37      }
38  }
```

Line 36 is bytes 1020 to 1037. The function `now` is node 106, bytes 990 to 1043, hash
`76887934`.

A person has this file in the window and makes `self.time` into `self.time()`. With the Vim
mapping they press `36G`, `A`, `(`, `)`, `Esc`:

| Key | Action the mapping names | What happens |
|---|---|---|
| `3` `6` | `count_digit 3`, `count_digit 6` | The waiting count is 36 |
| `G` | `move line` | The count is used: the cursor goes to line 36 |
| `A` | `move line_end`, then `set mode insert` | The cursor is at byte 1037; the context `mode` is `insert` |
| `(` | `insert_text "("` | Edit 1: an exact edit, `(` at byte 1037 of version A |
| `)` | `insert_text ")"` | Edit 2: an exact edit, `)` at byte 1038 of version B |
| `Esc` | `set mode normal` | The two edits are one undo group |

The versions:

| Version | Starts | Bytes | Parses | Nodes | `now` |
|---|---|---|---|---|---|
| A | `5613ed51` | 1,046 | clean | 116 | node 106, hash `76887934`, bytes 990–1043 |
| B (after `(`) | `769010e9` | 1,047 | no | none | not known |
| C (after `)`) | `f7dc094e` | 1,048 | clean | 118 | node 106, hash `a425fcd3`, bytes 990–1045 |

In C the two new nodes are a `call_expression` at position 113 and its `arguments` at 117. The
`field_expression` `self.time` moved from position 113 to 114 and kept its hash (`053f0dc7`).

Three things in this small example shape the design:

- **B does not parse.** Typing passes through broken text all the time. `replace_node` refuses a
  text that breaks the parse; a typed edit cannot.
- **An agent that read `now` in version A** holds `106@5613ed51.76887934`. After the person's two
  keys its node has changed, and its next `replace_node` must be refused as `node_changed`, as
  today. An agent that read `at` (node 88, untouched) must still be let through.
- **`u` takes back both characters at once** and gives version A again: the same text is the same
  version.

## 3. Goals, non-goals, anti-goals

Goals

- A window, started in a repository with a core serving, shows a document, and a person moves,
  types, undoes, redoes and saves with Vim basics.
- A change made by anyone else (an agent's tool call, the command line, a second window) appears
  in the window without being asked for.
- A document is an ordered list of blocks, each a stretch of one file. One block that is a whole
  file, and several blocks from several files, are the same thing.
- The keys base of section 5.7 is built whole, and one mapping ships on it: Vim basics.
- The parts of the window that do not draw can run on Linux, macOS and Windows, and are tested with
  no window.
- Key to paint stays inside one frame at 60 Hz, measured at a random moment in the frame, with an
  agent editing at the same time.

Non-goals (not now, and not blocked)

- Showing what an agent changed, batches, tasks, responses (pieces 2 to 4).
- Search in the text or across files, go to definition, completion, diagnostics.
- Splits, tabs, several documents on screen, terminal panes.
- Mappings other than Vim basics; the long tail of Vim; scripting of new behaviour.
- A window on Linux or Windows. The core's tests on those systems are unchanged.
- Settings for fonts and colours beyond one built-in light and one dark theme.

Anti-goals (these would make it a failure even if it works)

- A behaviour that can only be reached by a key, or a key handled anywhere but the mapping.
- The word "Vim", or a mode's name, in the editor's code outside the mapping file and its tests.
- Text that the window holds and the core does not. The only exception is a composition in
  progress (section 5.6).
- Toolkit types in the code that decides what an action does or what is on screen.

## 4. Approaches

### 4.1 The toolkit

No toolkit offers a code editor that can be used here: each one means building the text view or
adopting a browser.

- **GPUI 0.3.0 behind a wall (chosen by the maintainer).** Apache-2.0. Two prototypes measured 3
  to 4 ms from an insert to the end of paint and ran whole trials through the window's own keys in
  tests. Against it: no promise of stability, rare releases, no real documentation, and one missed
  frame under load that was never explained.
- **Our own stack** (winit, wgpu, Parley). The most control; we would own input methods, glyph
  caching and redraw. It is the fallback, and the wall is what makes it one.
- **A web view with CodeMirror 6.** Text and a Vim mode for nothing, but a JavaScript editor
  would hold the text, against the core owning it.

Slint's licence is not permissive; Floem's last release was in November 2024; Xilem is still
called experimental; egui and iced are built for forms and offer no gain for an editor.

### 4.2 Where the document lives

- **In the core, as the feature `documents` (chosen; `docs/architecture.md` already says so).**
  Every window, the command line and later an agent see the same document, and a test needs no
  window.
- In the window. Less to build now, but pieces 2 to 4 need the core to put blocks in a document,
  so it would move anyway.

### 4.3 What a block follows

- **A stretch of bytes, followed by the kept bytes of each change (chosen).** It works while the
  text does not parse, and text typed inside a block stays in it whatever it turns out to be.
- A node id. It cannot say where the block is in version B, and a function typed below the one a
  block shows would fall out of the block at the next parse.

A block is opened from a node and remembers which, as a label.

### 4.4 How the keys are modelled

- **Small actions over selections, a context, and layers of key trees in a file (chosen, section
  5.7).** It is what Vim, Emacs, VS Code, JetBrains and Helix have in common.
- An action per key combination (`delete_two_words`). It cannot be finished.
- A Vim engine with other styles translated into it. JetBrains shows the cost of the reverse:
  IdeaVim must take keys before the keymap sees them, and a settings page decides who owns each.

### 4.5 How it is built

- **Four parts, the window and the core growing together (chosen, section 8).**
- The core first and the window last: nothing to look at for three parts, and commands designed
  without their real user.
- One build: too large for the maintainer to follow and decide along the way.

## 5. Design

### 5.1 The pieces

```
  sorcerer-ide-window      GPUI: one element, input, paint. macOS for now.
          |                takes plain input, draws a plain frame
  sorcerer-ide-view        no toolkit: the copy of the document, selections, context, actions,
          |                mappings, layout, colour, and the link to the core
       socket
          |
  sorcerer-ide (the core)  protocol -> documents -> workspace -> kernel
```

The repository becomes a Cargo workspace of three crates. The core crate keeps its name, its
layout and its lowest Rust version (1.90). The two new crates need Rust 1.100, which GPUI 0.3.0
asks for.

| Where | What is new |
|---|---|
| `kernel` | One new function: follow a range, which may be empty, through kept bytes, and say whether it was touched (section 5.2). `Kept::move_range` cannot: it gives nothing for an empty range and does not report a touch. It gets a row in `cargo bench`. Exact edits, `Kept::then` and `Change::reverse` exist. |
| `workspace` | The command `edit_text`; taking edits back; `settle`; changes numbered, and `file_changed` carrying its edits; a port that announces events; the query `files`. |
| `documents` | New feature, made with the generator. |
| `protocol` | A connection that stays open, pushes, and the new messages. |
| `src/main.rs` | Passes events on (section 5.5). |
| `cli` | `document` (print it), `add` (add a block): the window's requests by hand. |
| `tool_server` | One new refusal text (`not_parsing`). No new tool. |
| `view/`, `window/` | New crates. |

### 5.2 `workspace`: a typed edit

`edit_text(edits, author)` applies a list of exact edits, each a file, a version, a range and a
text. All are applied or none is. One key is a list of one; a selection deleted across two blocks
is a list of two.

- **It does not ask for a clean parse.** In the example, edit 1 gives version B and is accepted.
- **Every change to an open file has a number**, counting up from when the file was opened. The
  version says what the text is; the number says which change came first. `file_changed` carries
  the number and the change's edits, and the workspace keeps the last 256 changes of a file.
- **The version is the one the range was measured in.** When it is the file's version now, the
  edit is applied as sent. When the file has changed since, the range is followed forward through
  the kept bytes of each change, and the edit is applied where it lands.
  - A range of bytes is **touched** when a change since removed one of its bytes or put text
    strictly inside it. A touched edit is refused as `text_changed`.
  - A point (an insert) is never touched. When the bytes around it are gone it lands where they
    were. When someone put text at the same point, the later edit lands after that text. So two
    authors typing at one place are put in order, not refused.
  - Whether the kept bytes are exact or guessed does not matter here. A person's edit lands by
    the same diff that every later reader of the file sees, and the window shows the result at
    once. (A node id is different: it is a claim about a whole node, and section 5.4 of the thin
    path design still refuses one followed through a guess.)
- **The reply** gives, for each file, the new version, the edit's number, and every change to the
  file after the version that was sent, in order. So the caller is brought from what it had to
  what is there now by the reply alone.

**`edit_text` does not parse.** Today every change parses the file before it answers. A parse of
the largest file here costs milliseconds, and the window waits for the answer to every key
(section 5.6). An open file holds its text, the tree of the last version that parsed clean, and
the kept bytes of the typed edits since then, joined (`Kept::then`).

**`settle(file)` is the command that parses.** It parses the text as it is, outside the lock, then
takes the lock and records the result if the text is still that version.

- **The text parses clean**: one step is recorded from the last clean version to this one, with
  the joined kept bytes, and ids are carried over it as over any step. In the example the step is
  A to C; B is never recorded. The agent's id for `now` lands on node 106 with another hash, so
  `node_changed`; its id for `at` lands on node 88 with the same hash, so it is let through.
- **The text does not parse**: nothing is recorded.

Who settles:

- `src/main.rs` calls `settle` after each typed edit it passes on (section 5.5), so a file is
  usually settled a moment after a key, off the path of the reply.
- Every other command that changes a file (`replace_node`, taking in an outside change, and the
  rest) settles first. So only typed edits are ever joined, a joined step has one author, and
  `Step.by` stays true.
- A query never settles: a query changes nothing. One that finds typed edits not yet settled
  parses its own copy and carries ids over the joined kept bytes for its answer. An id it gives
  is good once `settle` has recorded that version, which is the usual case; if the person typed
  again first, the id is answered with `read_again`.
- A file typed broken is one node: `nodes`, `read_node`, `replace_node` on that node and
  `delete_file` work. `replace_node` and `delete_file` refuse an id of it from before the last key
  as changed; `read_node` answers with the node as it is now. What needs a node inside is refused
  as `not_parsing`, also when given the file's own node, with who last changed the file. The tool's
  text says that somebody may still be typing, to try again shortly, and if the file stays broken
  to read it as one node and replace it whole. The tool `nodes` says above the one line that the
  file does not parse, who changed it last and that somebody may still be typing.
  ([Disk, keys and broken files](2026-12-27-disk-keys-broken-files-design.md), section 5.)
- A file that has never parsed since it was opened is one node, as today.

A burst of typing is then a few steps and not one for each key, so the 256 kept steps last
longer.

### 5.3 `workspace`: taking an edit back

Undo is the reverse of real edits, and it reverses typed edits only.

- Each open file keeps, for its last 256 typed edits, the reverse of the edit (`Change::reverse`,
  which brings removed bytes back as moved edits naming the version they were in).
- `take_back(edits, author)` takes a list of typed edits, in one file or several, and applies
  their reverses, newest first, each followed forward to where its bytes are now. All are taken
  back or none is; the one lock of `workspace` makes that cheap.
- It is refused as `changed_since`, naming the author of the change in the way, when a change that
  is not in the list touched the bytes an edit put in, or put text where it took bytes out. The
  test is on bytes, as in section 5.2, and not on who the author was.
- Taking back is itself a typed edit with a number. Redo is taking back the taking back.
- In the example, `u` takes back edits 2 and 1. The text is version A's again, so the version is
  A, and every id read in A counts again.

**A known limit.** Ids come back with an undo only when the text returns to a version the core
has a tree for, as in the example. Otherwise the nodes that an undo brings back are new nodes: an
id read before the delete answers `read_again`. The kernel already says which bytes were brought
back (`Applied.brought_back`), and `workspace` does not yet carry ids over them. Doing so is
kernel and workspace work of its own and is left out of this piece. Blocks are not affected: they
follow bytes.

Which edits make one undo and in what order they are undone is not `workspace`'s to know: see
`documents`.

### 5.4 `documents`

What a block is, its states and the store are now as in [the design of part 4](2026-12-28-window-4-pieces-design.md).

A document is a named, ordered list of blocks. For now there is one, named `main`.

A **block** is a file, a range of whole lines in it, the version that range is measured in, and
the label of the node it was opened from (kind and first line). The whole of `fixed_clock.rs` is
one block: bytes 0 to 1,046 of version A, label `file`. The function `now` alone would be bytes
986 to 1,044 (lines 35 to 37), label `function_item fn now(&self) -> SystemTime {`.

Commands

- `open_document(name)`: the document, made empty when it does not exist.
- `add_block(document, file, node, place)` and `remove_block(document, block)`. The node is
  checked as `replace_node` checks one. The block is the node's whole lines, with its lead.
- `type_in_blocks(document, edits, group)`: each edit is a block, the version of its file, a range
  inside the block's text, and a text. It is one call of `edit_text`, so all or nothing. Text
  typed at a block's first or last byte belongs to the block. `group` is a number the window
  chooses: edits with one number are one undo. The reply passes on what `edit_text` gave, so the
  window's copy is brought up to date by it.
- `undo(document)` and `redo(document)`: the newest group of typed edits not yet taken back,
  across every file of the document, as one call of `take_back`. A refusal leaves the whole group
  in place and gives the reason.
  - The groups belong to the document, not to a window. With two windows on `main`, `u` in either
    takes back the newest group, whichever window typed it, as two Vim windows on one buffer do.
    When people are told apart (later), a group gets an owner.
- `save_document(document)`: `save_file` for each file of a block that has unsaved edits. The
  reply says what happened to each file; one refusal does not stop the others.
- `follow_changes(events)`: see section 5.5.

Query

- `document_text(document)`: each block with its number, file, label, lines, text, the file's
  version, and whether the file is unsaved.

How a block follows its text

- After each change to its file, the block's range is followed through that change's kept bytes,
  with the kernel function of section 5.2. After edits 1 and 2 the whole-file block is bytes 0 to
  1,048 of version C.
- An edit that someone else makes exactly at a block's edge is outside the block. So a function an
  agent inserts below `now` is not in a block that shows only `now`. Piece 2 shows such changes.
- A block whose text is all deleted (`dd` on a block of one line) is an empty block: it keeps its
  place and its label, can be typed into, and `u` fills it again.
- A block is **lost** only when its file is deleted. It keeps its label and can be removed. The core
  gives no text of it, nor of one that is behind or unreadable. A window keeps the last text it showed of
  each, with the cursor in it: that can be read and copied, and not changed until the core gives a text
  again. (Changed by the maintainer on 2026-12-27; it was "holds no text".)
- A block holds the number of the last change it has followed, and skips any it has already
  passed.
- Two blocks may not overlap. `add_block` refuses a node inside a block already there, and names
  that block.

`documents` has its own lock. `type_in_blocks` holds it across its call of `edit_text`, and
`follow_changes` takes it too, so the two never move a block at once. The order is always
`documents` then `workspace`; the announcing adapter only puts events on a queue, so nothing
takes them the other way round.

Events: `block_changed` (the edits inside the block, the old and new version, the change's
number, the author), `blocks_changed` (the list), `block_lost`, and `file_saved` for a file of
the document.

Port: `DocumentStore` keeps the list of blocks between runs of the core (a JSON file under the
Git folder, beside the sockets' folder; an in-memory double). Text is never stored there.

### 5.5 Passing events on, and the push

This settles the open question "where events are passed on".

- `workspace` gets a port, `Announcements`, and calls it with the events of each command before
  the lock is released, so events are announced in the order the changes were made. The real
  adapter puts them on a queue and returns; it calls nobody.
- `src/main.rs` runs one thread that takes events off the queue and calls
  `documents::follow_changes`, then hands what that returns to `protocol` to push, then calls
  `workspace::settle` for a file that a typed edit changed. `workspace` still knows no feature
  above it, and only `main.rs` joins them.
- `follow_changes` skips a change a block has already passed, because `type_in_blocks` followed
  it when it made the edit. A window does the same with a push whose number it has already had
  in a reply.

In `protocol`, a connection that sends `watch {document}` stays open.

- Requests on it are answered in order, one reply each, as now.
- Between replies the core writes pushes: the events of section 5.4, each one JSON line marked as
  a push.
- The reply to a window's own edit is written before any push that the edit caused. Each open
  connection has its own queue of lines to write, so a slow window holds up nobody.
- A connection that does not send `watch` is closed after one reply, as now.

The window is recorded as `person`, as the command line is.

### 5.6 The view and the window

**`sorcerer-ide-view`** has no toolkit and no thread of its own. It is a value that takes input
and gives a frame:

- Input, as plain data: a key with its modifiers, typed text, a composition (started, changed,
  ended), a click or drag at a row and column, a scroll, a new size, a line from the core.
- Output, as plain data: a **frame** (the visible rows as coloured runs of text, the selections,
  the cursor's shape, the status row, the list of keys when asked for) and the requests to send.

Inside it:

- **The copy.** The text of every block of the document, kept in step by replies and pushes. The
  view never asks the core for text in the middle of an action.
- **Selections, context, actions, mappings**: section 5.7.
- **Layout.** Rows from blocks. A block starts with a header row (file, lines, unsaved or lost)
  that the cursor skips. Only visible rows are laid out. Lines are not wrapped.
- **Colour.** Syntax colour worked out in the view from its copy, with the grammars' own
  highlight queries, behind a trait so the source of colour can change.
- **The link.** A trait with two implementations: the socket, and an in-process link to a core
  built `in_memory()`.

Typing, as the second prototype settled it:

- One edit is in flight at a time. Input that arrives before its reply waits in a queue, so a fast
  Backspace cannot delete the wrong character.
- The window waits up to 4 ms for the reply before it paints, so the frame after a key already
  shows the core's text. Past 4 ms it paints without, and shows the edit when it arrives.
- A composition (a dead key, an input method) is drawn by the window and held in the view. The
  core gets one edit when it ends: `café` typed with Option-e then e sends `é`, never the accent
  alone.

**`sorcerer-ide-window`** is the only code that names GPUI: one element that paints a frame, the
input handler (UTF-16 ranges to bytes), the font and the system's light or dark setting, and the
wait for the echo. It is started in a repository, finds the core's socket as the command line
does, and opens `main`. With no core serving it says so and stops; it does not start one. Its
title names the repository it belongs to.

A refusal is always shown with its text, in the status row.

### 5.7 Keys: the base

**Actions.** Every behaviour is an action in one registry: a name, arguments, a sentence saying
what it does, and what it needs to run (a selection that is not empty, a cursor in a block). An edit
in a block that is lost, behind or unreadable can be asked for, and is refused with the reason (changed
on 2026-12-27; it was "a block that is not lost").
Typed text is the action `insert_text`. The registry feeds the keys, the line that runs an action
by name, and the list of what can be pressed. Three kinds matter to the keys:

- a **motion** changes selections: `move`, `extend` or `select`, each with a target such as
  `next_word_start`, `line_end`, `inside ( )`;
- an **operator** acts on the selections: `delete`, `change`, `copy`;
- the rest: `paste`, `undo`, `save`, `set`, `count_digit`, `show_keys`, and so on.

**Selections.** The view holds a set of selections, each an anchor and a head. A cursor is an
empty one. Every action works on the whole set, though Vim basics only ever makes one.

**Context.** Named values, set by actions and tested by bindings. A mapping declares its own;
the Vim mapping declares `mode`. The editor adds a few of its own, such as `waiting`.

**Waiting.** Two generic mechanisms cover Vim's order of verb then object, and counts:

- `operator delete`, with no selection to act on, waits: the context `waiting` is `operator`, and
  the next motion's range is what it acts on. With a selection (Helix's order, or Vim's visual
  mode) it acts at once.
- A count or a register is typed first and used by the next action that takes one.

**Mappings.** A mapping is a TOML file: layers of key trees, each layer active under a condition
on the context, later layers first.

- A binding is a sequence of one or more keys, clicks or gestures, and names one action or a list
  of them.
- A key that starts a longer sequence waits for the rest; there is no time limit.
- A key bound to several actions runs the first that can run.
- A mapping may name a parent and hold only its differences, including taking a binding away.
- The built-in mapping `vim` is such a file, compiled into the program. A person's own is read
  from their configuration folder at start and usually begins `parent = "vim"`.

A sketch of the form (the exact spelling is the builder's):

```toml
name = "vim"
context.mode = ["normal", "insert", "visual", "visual_line"]   # the first is where it starts

[[layer]]
when = "mode == normal"
keys."h"   = "move left"
keys."G"   = "move line"                      # uses the waiting count; the last line with none
keys."g g" = "move first_line"
keys."d"   = "operator delete"
keys."A"   = ["move line_end", "set mode insert"]
keys.":"   = "ask_action"
click      = "place_cursor"

[[layer]]
when = "waiting == operator"
keys."d"   = "select line"                    # so `dd` deletes a line
keys."i w" = "select inside_word"

[[layer]]
when = "mode == insert"
keys."escape" = "set mode normal"
```

**Repeat.** What is recorded is actions with their arguments and the text typed, never keys, so
`.` gives the same result under any mapping.

**What can I press.** `show_keys` lists, for the context as it is, each binding with its action's
sentence. It is built from the trees and the registry, and written nowhere by hand.

**Running an action by name.** `ask_action` opens a one-line prompt. A mapping may give short
names: `w` for `save`, `q` for `quit`.

### 5.8 Vim basics: what the one mapping holds

- Modes: normal, insert, visual, visual line.
- Motions: `h j k l`, `w b e`, `0 ^ $`, `gg`, `G`, `f` and `t` with a character, `Ctrl-d`,
  `Ctrl-u`.
- Operators: `d c y`, doubled for a line, `D C x`, `p P`.
- Text objects: `iw aw`, and `i` or `a` with `( [ { "`.
- Into insert: `i a I A o O`.
- Counts, `.`, `u`, `Ctrl-r`, the unnamed register and the system clipboard (`"+`).
- `:w`, `:q`.
- Mouse: a click places the cursor, a drag selects, the wheel scrolls.

Some of Vim is more than table rows: a motion is charwise or linewise, inclusive or not, and `cw`
acts like `ce`. These are properties of motions and a few actions named for what they do; they
are not rules in the editor.

### 5.9 Finding something to add (part 4)

- `workspace` gains the query `files`: the files of the repository, leaving out what Git ignores.
- The action `add_to_document` opens a list in the window: files first, then the nodes of the
  chosen file by kind. Typing narrows it by a simple match on the letters in order, exact and
  same-case names first. What is chosen is added at the top of the document.
- `remove_from_document` removes the block under the cursor.

### 5.10 What is meant to be replaced

The look of everything: header rows, the status row, the key list, the add list, colours. They
are the least that makes the parts usable. The frame is plain data so that a redesign changes
what the view puts in it and how the window paints it, and not the core, the actions or the
mappings.

## 6. Dependencies

Each in the table is permissive and sits behind one module or crate. MPL-2.0 is allowed as well
(ruled on 2026-12-26; CONTRIBUTING.md has the rule): GPUI brings two such packages, `option-ext`
and `cbindgen`.

| Dependency | Licence | Used by | Behind |
|---|---|---|---|
| `gpui`, `gpui_platform` =0.3.0 (features `runtime_shaders`, `font-kit`) | Apache-2.0 | `window` | The crate itself |
| The tree-sitter grammars the core has, for highlight queries | MIT | `view` | The colour trait |
| `toml` | MIT or Apache-2.0 | `view` | The mapping reader |
| `ignore` | MIT or Unlicense | core | The `Files` adapter |

No code from Zed's `editor`, `vim` or `multi_buffer` crates (GPL), from cosmic-edit (GPL) or from
the prototypes. Licences are checked again when each is added.

## 7. Tests

- **Core**: service level as now, with `in_memory()`. The example of section 2 is a test: the two
  edits, one node and `not_parsing` for a node inside it in B, the agent's two ids in C, `u` back
  to A. Two watching connections see each other's edits in order. A block follows its text through
  typed edits, an agent's edit, an outside change, a save, being emptied and refilled by `u`, and
  its file's deletion (lost). An agent's edit that lands between a window's read and its key is in
  the reply to that key. An undo across two files that one file refuses changes neither.
- **View**: driven by actions and by keys through a mapping, against an in-process core built
  `in_memory()`. No window, no sleeping, all three systems.
- **The base is not Vim-shaped**: a few rows of two other mappings live in the tests, "delete a
  word" as Helix orders it (`select`, then `delete`) and as VS Code binds it (one key, `extend`
  then `delete`), and give the same text as the Vim rows.
- **Vim against Neovim**: a script runs key sequences in a headless Neovim and writes the
  expected text and cursor to files kept in the repository. The tests read the files; Neovim is
  not needed to run them.
- **Window**: GPUI's own test support, on macOS: a key reaches the view, a composition sends one
  edit, a frame is painted. Few of these; the rules are tested in the view.
- **Measurements**, reported with the refresh rate and taken at a random moment in the frame:
  a key to the end of paint, alone and with an agent editing; `type_in_blocks` through the socket.

## 8. The four parts, and what can be run at the end of each

Each part has its own plan, and ends with a hand run by the maintainer.

| Part | Built | Run at the end |
|---|---|---|
| 1. A window that shows | The workspace of three crates and its CI. The missed-frame experiment first, with a stop for the maintainer if GPUI is the cause and cannot be worked around. `documents` with `open_document`, `add_block`, `document_text`; the connection that stays open; the view's copy, layout and colour; the window. | `sorcerer-ide-window src/platform/adapters/fixed_clock.rs` shows the file in colour and scrolls with the wheel. |
| 2. Keys | Actions, selections, context, mappings, waiting, `show_keys`, `ask_action`; the Vim mapping's motions, visual modes and `y`; the Neovim files. | Move through the file with the keys of section 5.8; change a binding in a file of your own and see it hold. |
| 3. Editing | `edit_text` and the tree when needed; `take_back`; `settle`; `type_in_blocks`, `undo`, `redo`, `save_document`; `Announcements` and the push; insert mode, operators, `.`, composition, the wait for the echo; the measurements. | The example of section 2, then `u`, `Ctrl-r`, `:w`. An agent's `replace_node` from a terminal appears while you watch. |
| 4. Pieces | Blocks from several files: following, lost blocks, `DocumentStore`, `files`, the add list, `remove_block`. | A document of `now`, `at` and a test from `tests/clock.rs`, edited and saved, and still there after the core restarts. |

## 9. Calls made by the author, open to overrule

Decided by the maintainer: GPUI behind a wall; separation over every dependency; behaviours
separate from input, with Neovim-like keys as a mapping; a base that generalises, not full
support of any style; the first experience is a minimal one that will be redesigned.

The rest are the author's calls.

1. **Two new crates, not one**: the wall around GPUI is a crate boundary, and the view is built
   and tested on all three systems.
2. **A block follows bytes, not a node** (4.3).
3. **`edit_text` does not parse; `settle` does, called by `main.rs` after a typed edit and by
   every other command first; a query parses its own copy and records nothing; `not_parsing`
   for what needs a node inside the file while the text is broken, also when it is given the
   file's own node** (5.2). An agent is not held off a file that a person leaves broken: it reads
   it and replaces it whole, as one node. The rule "a query changes nothing" is kept with no
   exception.
4. **Undo is typed edits only, kept in `workspace` as reverses, grouped and ordered by
   `documents`, all or nothing across files**; 256 typed edits a file; redo is taking back the
   taking back (5.3).
   - **Ids do not always come back with an undo** (the known limit in 5.3). The kernel design
     meant undo to carry ids as moved edits; this piece does that only when the text returns to a
     known version.
   - **Undo groups belong to the document, shared by every window on it** (5.4).
   - **A typed edit is followed by the diff whether it was exact or guessed, and two authors at
     one point are put in order** (5.2).
5. **Events are announced through a port of `workspace` onto a queue, and `main.rs` passes them
   on** (5.5). Changes are numbered for each open file, and `file_changed` carries its edits.
   The kernel gains one function.
6. **One document, `main`, and its block list is kept between runs** (5.4).
7. **Blocks may not overlap.**
8. **Someone else's edit exactly at a block's edge is outside it.**
9. **Syntax colour is worked out in the view**, not sent by the core.
10. **JSON lines stay**; the hop was measured at 0.25 ms or less at the 99th percentile.
11. **No time limit on a key sequence**; the Vim basics have no pair of bindings that needs one.
12. **The mapping is read at start**, not reloaded while running.
13. **The window does not start a core**, and closing it loses nothing, since the core holds the
    text.
14. **Our own simple matcher for the add list.** The well-known one (`nucleo`) was turned down for
    being MPL-2.0. That is no longer a reason (section 6), so it may be looked at again.
15. **The contents of Vim basics** (5.8), which leave out search (`/`).
16. **Lines are not wrapped.**
17. **The architecture rules of the core (features, commands, queries, ports) stay the core's.**
    The view has one rule of its own: no I/O outside the link. `docs/architecture.md` gains a
    section for the two crates.

## 10. Left to the builder

- The spelling of the mapping file, of conditions, and of key names.
- The wire form of the new messages and pushes, within section 5.5.
- How an open file holds its edits, reverses and joined kept bytes.
- The names of types, and how the view is split into modules.
- The font, the two themes, and the look of every row.
- Budgets for the measurements, set from the first run as the kernel's were.
- What `spellbook` can check about the two new crates; gaps are noted, not scripted around.
