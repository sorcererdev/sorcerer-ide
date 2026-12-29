# Part 4 of the window: a document of pieces

2026-12-28. Status: **approved by the maintainer on 2026-12-28.** It is the design of part 4 of
[the window](2026-12-25-window-design.md) (its sections 5.4, 5.9 and 8), and it changes that
design in one place: what a block is.

## 1. Why

The window shows one file. The point of the editor is a document of pieces: the function `now`,
the function `at` and a test from another file, one below the other, edited and saved together,
and still there the next day. Part 4 builds that.

Three faults left open by earlier work turned out to be one question, what a block of part of a
file is tied to:

- After a restart the core has no history, so a stored range of lines says nothing sure.
- A change by the disk is a diff over the whole file, so a block followed through it is a guess.
  A file seen half written leaves a block empty at the wrong place for good (C1 of the
  disk-changes review).
- The block of a whole file already breaks the rule and is measured again at each read.

The answer, decided by the maintainer on 2026-12-28: **a block is a node.** Bytes are how it is
followed while every change is exact.

## 2. The example

`src/platform/adapters/fixed_clock.rs`, version A, as in the window design. The document `main`
holds one block, the function `now`: lines 35 to 37, kind `function_item`, first line
`fn now(&self) -> SystemTime {`, hash `76887934`.

| What happens | The document after |
|---|---|
| A person types a function `later` below line 37, inside the block | While the text is broken: one block, with what was typed. Once it parses: two blocks, `now` and below it `later` |
| The core stops and starts | The same two blocks, found by what the store kept |
| `git checkout` of a branch where `now` has another body | `now` is found by its kind and first line and shown with the new body |
| `git checkout` of a branch with no `now` | The block is `lost`. It keeps its place, its label and, in the window, the last text shown |
| `git checkout` back | The block is found and shown again |
| A slow `tool > fixed_clock.rs` leaves the file empty for a moment | `lost` for that moment, then found and shown |
| The person removes `later` with its edit unsaved | Refused: `later` is the last block of a file with unsaved edits |

## 3. Goals, non-goals, anti-goals

Goals

- A document holds blocks from several files. A person adds one from a list in the window and
  takes one out with a key.
- Every block is one node, always. What a block shows after a restart is what it showed before.
- A block whose node cannot be found is `lost`, and is found again by itself when the node is
  back.
- The documents are kept between runs of the core.
- A window is told when the list of blocks changes, whoever changed it.

Non-goals (not now, and not blocked)

- Following a block with the kernel's `carry`. Pieces 2 to 4 bring it up the stack for notes and
  reviews; blocks can move onto it then, behind the same command (section 4).
- Closing a file in the workspace when its last block is removed. It stays held.
- More than one document on screen; a list of documents; renaming one.
- More for a selection over several blocks than it does today (it yanks the text of each).
- The round of looks as one place (M6 of the disk-changes review): a small branch of its own.
- An undo that outlives a restart.

Anti-goals

- A block that shows text which is not its node's, once the file parses.
- Text a person typed that drops out of the document without their asking.
- A state of a block that only a reading of the document reveals.
- Text of a file in the store.

## 4. Approaches

How "a block is a node" is built. They differ in who knows where a node went.

1. **`documents` measures its blocks again from the nodes.** Blocks follow bytes through each
   change, as now. `workspace` gains one query that finds nodes; `documents` gains one step,
   "find this file's blocks again", which runs whenever the file's nodes are new. A restart, a
   checkout, a half-written file and a typed neighbour are one path. **Chosen by the maintainer.**
2. **A block holds a node id and `carry` moves it.** It is what the kernel was built for, and its
   guess across a change by the disk is better than a first line. But `workspace` would hand its
   maps up to `documents`, and the two finders of approach 1 are still needed, for the restart
   and for the split. Three mechanisms where two do.
3. **`workspace` keeps the blocks' nodes and announces where they went.** Then `workspace` knows
   of a feature above it, which the architecture forbids.

Decided before the approaches, each by the maintainer on 2026-12-28:

- A block is a node (over: bytes only; only whole-file blocks stored).
- A second node typed into a block becomes a block of its own, just below (over: a block is a
  run of nodes; the new node drops out of the document).
- Removing the last block of a file with unsaved edits is refused (over: saving it first; letting
  it go and counting unsaved files outside the document).
- A new block goes at the top of the document (over: below the cursor's block; in file order).

## 5. Design

### 5.1 What a block is

A block is a node of a file: the node's whole lines, with its lead, as now. It keeps:

- its number, its file and its lines in the version it has followed to, as now;
- its **label**: the node's kind and first line;
- the node's **hash**.

The label and the hash are those of the node now, not of the node it was opened from. This
replaces the window design's "the label of the node it was opened from", its call 2 ("a block
follows bytes, not a node") and the exception for the block of a whole file. Call 8 stands:
someone else's edit exactly at a block's edge is outside it.

Between two findings (5.2) a block may hold more than its node: what was typed in it and is not
yet a node, and lines of no node, such as a blank line.

States: `shown`, `lost` and `unreadable`. **`behind` goes**: it meant "measured in a version that
cannot be tied to this one", and finding the node again answers that.

| The file | A block of the node `file` | A block of any other node |
|---|---|---|
| Parses | shown | shown when found, else `lost` |
| Broken by typing, since it last parsed | shown, following bytes | shown, following bytes |
| Broken as the disk gave it | shown: the file is one node | `lost` until it parses |
| Gone, or a folder at its path, with unsaved edits | shown: the core holds the only text | shown, as the row of that text above says |
| Gone, or a folder at its path, nothing unsaved | `lost` | `lost` |
| Not UTF-8 | `unreadable` | `unreadable` |

A file broken by typing gives its own node to `add_block`, as it gives it to an agent (the mend
of 2026-12-28); a stretch of it stays refused.

### 5.2 Following, and finding again

**Following** is unchanged: through each change to its file, a block's lines go through the
change's kept bytes.

**Finding again** is new, and is one step for every block of one file. It runs when the file's
nodes are new:

- after a change that leaves the file parsed (an agent's command, a change by the disk, a file
  made where one went);
- after `settle` records the nodes of typed text. `settle` announces this: a new event of
  `workspace`, `FileSettled`, with the file and its version. It has no change number, as it
  changes no text. This departs from "settling announces nothing".
- at the start of the core, for every stored block.

How a block is found depends on whether its edges can be trusted. They can when every change
since the last finding left both edges in bytes kept exactly. They cannot when a guessed edit
reached over an edge or held the whole block. It is the kind of the edit that says so
(`Exact` or `Guessed` in the kernel), never the author: an agent's `replace_node` is a guess
inside the node it replaces and exact outside it, and a change by the disk or a `discard` is a
guess over the whole file.

**Edges trusted: the block is only ever divided.** No line leaves the document.

1. Take the outermost nodes that fill whole lines inside the block's lines.
2. One or none: the block keeps its lines, and takes that node's label and hash. A blank line
   typed below `now` stays in the block of `now`.
3. Several: the block's own node is the one with the stored hash; else the one with the stored
   kind and first line; else the first of the stored kind; else the first. It keeps the block's
   number. Each other node becomes a **new block** with a new number, placed in the document
   just above or below as it lies in the file. Lines of no node (blank lines between two
   functions) stay with the block above them, and with the first block when nothing is above.
4. An empty block that touches another block of its file goes: it holds no byte the other does
   not border. An empty block that touches none stays, shown, as in the window design.

So `later`, typed below `now`, is a new block below it; a function an agent's `replace_node`
writes after `now` in the same call is one too; and a call typed inside `now` is no block, since
it is inside the node.

Undo needs no rule of its own. `u` takes the text of `later` out of the file; its block is then
empty and touches the block of `now`, so it goes. `Ctrl-r` puts the text back at the end of the
block of `now`, and the next finding divides it again. The new block has a new number.

**Edges not trusted, or no history** (the start of the core, a block that is `lost`). In the
whole file:

1. The node with the stored hash. Among several, the one of the same rank: the second of them if
   the block's node was the second.
2. Else the node with the stored kind and first line, by rank in the same way.
3. Else the block is `lost`.

The block becomes the found node's whole lines, with its lead, and no more. A found node that
would overlap a block already found leaves the later block of the document `lost`. A block of
the node `file` is always found while the file has a text.

A `lost` block is looked for at each later finding for its file.

Known limits, the author's calls:

- There is no third try by where the bytes landed. A node whose first line and body both changed
  in one guessed edit is `lost` until the person removes it and adds it again. A wrong block is
  worse than a lost one (C1).
- Blank lines kept in a block by rule 3 are not found again after a guess or a restart: the
  block is then its node's lines.

**An edit measured before a finding.** A finding moves a block's edges with no change number,
so a key in flight may name a block as it was. The rule: such an edit lands at the same bytes of
the file, in whichever block holds them now, and never at another byte. One that covers two
blocks now is still one call of `edit_text`. What the wire carries to make this sure (the
block's first line as the window has it, or a count of the findings) is the builder's. The view
holds the same rule for its copy, and undo groups name bytes of a file, not the block that held
them.

The order of a file's blocks down the file is worked out again at each finding, since a checkout
can reorder nodes.

**Decided while building, 2026-12-28.** The first by the maintainer. The others changed a rule above and
are open to overrule.

- **A comment that leads nothing stays in the block above it**, as a blank line does, also one with a
  blank line below it. It makes no block of its own.
- **A block with nothing but blanks that borders another block of its file goes, and gives its bytes to that
  one**, the one above first. Rule 4 spoke of an empty block only. After `o`, `later` and `u` the block of
  `later` still held the line end that `now` had.
- **What a person types in a block makes its edges count as kept from then on**, also when a guess came
  before it. Else text typed between a guess and the next finding would drop out of the document. The cost: when
  the guess had moved the block's lines elsewhere, every function between the first and the last line that it kept
  becomes a block, and goes into the store.
- **A key that went through a guess which touched its block is made in the block it named, or is refused** as
  `text_changed`. It is never handed to another block by a later finding. Nobody knows whether the bytes that a
  guess put there are the ones meant, so "the same bytes of the file" says nothing sure there. It is made only when
  its whole line was kept: the line in the text before the guess, with its line end, and for a range the lines of
  all its bytes. A diff keeps single letters by chance, and hardly a whole line. The cost: a key on a line that an
  agent changed anywhere is refused, also when it would have been right.

### 5.3 `workspace`

- **Query `nodes_found`**: for a file, a version and what each block keeps (lines, label, hash,
  and whether its edges are trusted), where each node is now, the nodes to become new blocks, or
  that one is not found. It answers for the text the workspace holds and does not look at the
  disk. Asked about a version the file has moved on from, it says so, and the finding waits for
  the later event.
- **Event `FileSettled`** (5.2).
- **Query `files`**: the files of the repository, leaving out what Git ignores and the Git
  folder. Hidden files are in it. The `Files` port gains a listing method; its real adapter uses
  the `ignore` crate (MIT or Unlicense, already in the window design's table).
- **One shape for a file that is gone** (M5 of the disk-changes review): gone is what was last
  seen of the disk, with unsaved edits or without, and the set-aside list goes. This is needed
  here, not only tidier:
  - A stored block whose file is not there when the core starts must still be held, as gone
    with no text, so that the round of looks finds the file when a checkout brings it back.
    Today `open_lines` leaves such a file closed and nothing would look. A file that is not
    UTF-8 at the start is held in the same way.
  - A file made through the core where one went is then a change like any other, and its blocks
    are looked for.

### 5.4 `documents`

Commands

- `add_block(document, file, node, place)`: as now. The place is the top unless the bottom is
  asked for. A stretch of a file that does not parse stays refused; its own node is taken (5.1).
- **`remove_block(document, block)`**: takes the block out. Refused as `unsaved_edits`, naming
  the file, when it is the last block of a file that has unsaved edits, whoever made them. A
  `lost` or `unreadable` block can always be removed: by the table of 5.1 its file has nothing
  unsaved. When the last block of a file goes, every undo group that touches that file is
  forgotten whole, as the code does today for a file made or renamed. An undo would else change
  a file nobody sees, and half a group taken back is not one undo. The cost: a group that also
  typed in another file is lost for that file too. Such a group comes only from one edit over
  several blocks. Decided while building, 2026-12-28: the same holds when any block of the file goes, also while
  another stays. `later`, typed below `now`, was typed in the block of `now`, so no rule by block would keep an
  undo from changing it once its own block is removed. The cost: what was typed in the file's other blocks cannot
  be undone either. A block that a finding takes out forgets nothing.
- `follow_changes`: follows as now, then finds again (5.2). It asks `workspace` under the
  `documents` lock, which is the order the locks allow.
- At the start, in the core that serves and in no other program (a command-line client and an
  agent's bridge build `Documents` too, and must not read or write the store): the store is
  read, each block's file is opened or held as gone (5.3), and the blocks are found.

Queries

- `document_text`: as now, without `behind`. It reads the text the workspace holds and never
  shows a text that no command took in; the watcher's hint and a window's focus bring the disk
  in (decided 2026-12-27).
- **`nodes_to_add(document, file)`**: the nodes a person may add: the file itself, then every
  node that fills whole lines of its own, to any depth, each with its id, kind, first line and
  lines. A node inside a block of the document, or around one, is marked with that block's
  number. A file that does not parse gives only its `file` row.

Events, each pushed to the windows that watch the document

- `block_changed`, `file_saved`, `block_lost`: as now.
- **`blocks_changed`**: the numbers of the document's blocks in order, and in full (as
  `document_text` gives a block) each block that is new, was found again after being `lost`, or
  has new lines or a new label from a finding. A block that went is one whose number is no
  longer in the list. The author's call: a list of numbers and the changed blocks, not every
  text each time.
- Decided with the view's half, 2026-12-29: `blocks_changed` and `block_lost` have a number, `list`, counted
  for each document from 1 at each start of the core, so that a window knows which it has already. It is not
  kept in the store.

Port **`DocumentStore`**: `kept()` and `keep(documents)`. The real adapter is one JSON file,
`sorcerer-ide/documents.json` under the Git folder of the working tree; the sockets' folder is
emptied at a reboot and cannot hold it. This corrects the window design's "beside the sockets'
folder".

- It holds every named document: for each, its blocks in order, each with its number, file,
  lines, kind, first line and hash; and a format number, 1.
- It is written after each command that changes a list, a label or a hash, through a temporary
  file and a rename.
- A store that cannot be read is moved aside as `documents.json.unreadable`, the core says so
  once on its error output, and the documents start empty.
- With no Git folder there is no store; the in-memory double is used and nothing is kept.
- Undo groups are not stored.
- Decided while building, 2026-12-28: the core that serves holds the lock of `documents.lock`, beside the
  store, for as long as it runs. Two cores on one repository would else each write the whole store from
  its own memory. The second serves, neither reads nor writes the store, and says so once.
- Decided while building, 2026-12-28: a hash or a rank that alone is another is written once the block's file has
  nothing unsaved. After a restart only the saved text is there. Until then ten letters would be ten writes.
- Decided while building, 2026-12-28: a store of a later format, as a newer core writes one, is left where it is.
  Nothing is kept in that run, and the core says so once. An unreadable store is set aside under a name that is
  free, so none that was set aside before is replaced.

### 5.5 The wire and the command line

Requests: `RemoveBlock`, `Files`, `NodesToAdd`. Push: `BlocksChanged`. `behind` leaves the block
states. The command line gains `remove <block> [--document]`, which is the person's, as `add` is.
An agent's ten tools do not change.

### 5.6 The view

- **The frame gains a list of choices**: rows of plain text, one chosen, some marked as not to be
  chosen, under the prompt. No toolkit type.
- **`add_to_document`** opens the list of files. Typed letters narrow it: letters in order,
  exact and same-case matches first, our own matcher (the author's call; `nucleo` would be a
  dependency to save some forty lines). Choosing a file shows its nodes (`NodesToAdd`), narrowed
  over kind and first line. Choosing a node sends `AddBlock` at the top and puts the cursor in
  the new block. `cancel` goes back from the nodes to the files, then closes the list.

  ```
  add: clo                                 add: fixed_clock.rs > n
    src/platform/ports/clock.rs              file          (whole file, 38 lines)
    src/platform/adapters/fixed_clock.rs     function_item fn now(&self) -> SystemTime {
    tests/clock.rs                           function_item pub fn new(time: SystemTime) -> Self {
  ```

- **`remove_from_document`** sends `RemoveBlock` for the block under the cursor. A refusal is
  shown on the status row. The cursor goes to the block that takes its place.
- **Actions of the list**: `choose_next`, `choose_previous`, `accept`; `cancel` exists. All are
  found in the mapping. The author's call for the built-in mapping, open to overrule: `space a`
  adds and `space x` removes outside typing; in the list `Ctrl-n`, `Ctrl-p`, the arrows, `Enter`
  and `Esc`.
- **`j k` in the list's prompt** does what it does in the other prompt, and the `j` is never
  lost. It has a test.
- **`BlocksChanged`** brings the copy to the new list. The cursor stays at its place in the text:
  a person typing `later` is in the new block when it appears, at the same character. Cursors of
  blocks that stay are kept by number.
- `view/src/out_of_date.rs` names `lost` and `unreadable` only.
- **A window started with a file** adds the whole file at the top only when the document has no
  block of that file, as now. Else it adds nothing and puts the cursor in the first block of
  that file.
- Decided while building, 2026-12-29: the list is the prompt with rows under it, so there is no action `accept`
  and `cancel` does not go back. `prompt_accept` takes the chosen row, and `prompt_cancel` goes back and then
  closes. After a block is added or removed by the window the document is read once. A place is carried by its
  file, line and column. The other calls are in [the report](../../reports/2026-12-29-window-4-view.md).

### 5.7 What is meant to be replaced

The look of the list and its rows, the keys of the built-in mapping, and the header row's words.

## 6. Tests

At the service level, with `in_memory()`, a fixed clock and the in-memory store; the view's with
no window. At least:

- each row of the table in section 2, the half-written file among them;
- two functions with the same first line, found by rank after a restart;
- a typed neighbour above a block and one below; a node typed inside a block's node makes no
  block; a blank line typed below a block stays in it while the next function is typed;
- `u` after a typed neighbour takes its block away, and `Ctrl-r` brings one back;
- a key measured before a split, in the part that stayed and in the part that left, lands at the
  same byte of the file;
- an agent's `replace_node` of an `impl` that holds a block: the block is found by what is
  stored, not by its bytes;
- an emptied block that touches no other, typed into again;
- a file gone with unsaved edits: its block is shown and cannot be removed;
- a stored block whose file is missing at the start, shown once the file is back;
- `remove_block` refused and allowed; the undo after the last block of a file went;
- a store written and read back by a second `Documents`; an unreadable store;
- `files` with an ignored file, a hidden file and the Git folder;
- the view: narrowing, the marked rows, the cursor through a split, `j k` in the list.

The window design's random runs of typing against an agent are run again with blocks of parts.

## 7. Parts, and the hand run

One design, two plans, each its own branch and pull request.

| Part | Built |
|---|---|
| The core | 5.1 to 5.5 |
| The view | 5.6, on the merged core |

The hand run, at the end of the second: a document of `now`, `at` and a test from
`tests/clock.rs`, added from the list; edited and saved; still there after the core restarts.
Then: type a function below `now` and see its block appear; check out a branch without `now` and
come back; try to remove a block with an unsaved edit.

## 8. Calls made by the author, open to overrule

The first four came from the reviewer's reading and change what a person sees.

1. **A finding with trusted edges only divides a block.** A blank line typed in a block stays in
   it, until a guess or a restart makes the block its node's lines again (5.2).
2. **An empty block that touches another block of its file goes.** So `u` after typing `later`
   takes its block away, and `Ctrl-r` brings one back with a new number (5.2).
3. **A file gone from the disk with unsaved edits keeps its blocks shown**, since the core holds
   the only text; so its last block cannot be removed (5.1).
4. **Removing the last block of a file forgets every undo group that touches the file, whole**,
   and leaves the file held (5.4).
5. A node is found by hash, then kind and first line, with rank among several alike; no third
   try by bytes (5.2).
6. Edges are trusted by the kind of the edits, exact or guessed, never by the author (5.2).
7. An edit measured before a finding lands at the same bytes of the file (5.2).
8. An overlap after a finding leaves the later block `lost` (5.2).
9. `settle` announces `FileSettled` (5.2).
10. `behind` goes (5.1).
11. `block_lost` stays as it is; `blocks_changed` carries numbers and the changed blocks (5.4).
12. The store: every document, under the Git folder, read and written only by the core that
    serves, moved aside when unreadable (5.4).
13. M5 is done here, because a stored block of a missing file needs it; M6 is not (5.3).
14. The list offers every node that fills whole lines, to any depth; hidden files are listed; our
    own matcher (5.4, 5.6).
15. The built-in keys (5.6).
16. The cursor goes into a block that was added (5.6).
17. A window started with a file whose blocks exist adds nothing (5.6).
18. Decided while building, 2026-12-28, by the maintainer: a comment that leads nothing, typed below a
    function or with a blank line below it, stays in the block above and is no block of its own (5.2).
19. Decided while building, 2026-12-28, and open to overrule, as are all below: a block with nothing but
    blanks that borders another block of its file goes, and gives its bytes to that one, the one above
    first. This widens call 2 (5.2).
20. What a person types in a block makes its edges count as kept from then on, also after a guess. This
    narrows call 6 (5.2).
21. A key that went through a guess is made in the block it named or is refused, never in another block. This
    narrows call 7 (5.2).
22. One core alone keeps the store of a repository: it holds a lock for as long as it runs. A second core
    serves, and keeps nothing (5.4).
23. After a guess that touched its block, an edit is made only when its whole line was kept (5.2).
24. Removing any block of a file forgets every undo group that touches the file, whole. This widens call 4 from
    the last block to each (5.4).
25. The store of a newer core is left where it is, and nothing is kept in that run. Letters typed in a body are
    written once they are saved (5.4).

## 9. Left to the builder

- The names of the new types, and how `nodes_found` is split inside.
- How the finding waits when the file has moved on (5.3), so long as a block never takes lines
  of one version as lines of another.
- Where the Git folder of a working tree is read from, with no process started if it can be
  avoided.
- How many rows of the list the frame carries.
- CLAUDE.md, `docs/architecture.md`, `.sorcerer/scry.toml` and `.sorcerer/spellbook/rules.toml`
  are kept in step, and the window design's 5.4 gets a line that points here.
