# Three smaller things: changes on disk, a key in a long file, broken files

2026-12-27. Status: **draft, for the maintainer to approve.** A short design. It comes before
part 4 of the window, which has a design of its own.

## 1. Why

Three faults were left open by part 3 of the window. Each is small, and part 4 rests on the
first.

- **A change on disk reaches a window late.** The core looks at a file only when a command or a
  query names it. After a `git checkout` a block keeps its old text until something reads it, and
  a file that goes is announced by nothing.
- **A key costs more the longer the file.** In 5,839 lines a key is 9 ms of work, nearly all of
  it in the view, and with an agent in the same file the slowest key took 28 ms
  ([the measurement](../../measurements/2026-12-27-window-typing.md)).
- **An agent cannot mend a file a person typed broken.** Every node tool is refused with "try
  again shortly", which is false once the file is saved or left.

## 2. Goals and what is left out

Goals:

- A file changed, made or removed on disk is taken in by the core without anybody naming it, and
  a watching window is told.
- The work of a key on the window's own thread no longer grows with the parse of the block. The
  aim, to be measured with `--measure-typing` and not promised here: under 2 ms at p50 in
  `view/tests/neovim/cases.toml`, alone.
- An agent can read a file that does not parse, replace it whole and delete it, whoever broke it.

Left out:

- An incremental parse, and colour for the lines on screen only (section 4.4 says how this design
  leaves room for it).
- Blocks of several files, a list of files, a store: part 4.
- Guarding a person's lines from an agent beyond what is there today.
- An agent's `save_file` with no file named, which saves a person's half-typed text.

What would make it a failure: a key that waits for a checkout of many files; a letter shown in a
text the core does not hold; an agent's change landing over what a person typed after the agent
read the file.

## 3. Changes on disk

### 3.1 What is built

- **A port of `workspace`, `DiskChanges`,** named for what the feature needs: whether the disk may have
  changed since that was last asked (3.5). Its real adapter is told by the system's watcher of the
  repository's folder. Its in-memory double is told by a test. Nothing waits for time: there is no
  debounce.
- **A command, `take_in_from_disk`.** It runs in `Workspace::change`. Once a hint has come it runs the look that
  exists (`look_at_the_disk`) on **one** held file, announces what the look took in, and says whether more may
  wait. One file for each hold of the lock, so a key waits for one file at most, never for a whole checkout.
- **The one thread in `src/main.rs` drains the port** and calls the command until nothing is
  left, between its other work. No second thread joins the features. It must wake for a change on
  disk as it wakes for an event; how the two waits become one is the builder's.
- **A file that goes is announced.** A file found gone with nothing unsaved is closed, as today,
  and set aside (3.4), and now announces `FileDeleted` by `Author::Disk`. `documents` follows it: each
  block of the file becomes `lost` and is pushed as a `BlockLost`, so a window shows `lost` at once.

### 3.2 What stays

The table of what a moved file becomes does not change. With nothing unsaved the disk's text is
taken in as one change by `disk`. With unsaved edits the file is kept as held and marked `Moved`
or `Gone`; the person settles it with `discard`. Our own `save_file` wakes the watcher too: the
look finds the disk as last seen and does nothing.

### 3.3 Calls made here

- The watcher is the `notify` crate if its licences pass the dependency check; otherwise the
  system's own interface behind the same port.
- The whole repository is watched, and any sign of a change is a hint that names no file (3.5). A build writes
  thousands of files under `target/`: a sign of those alone is no hint.
- A file seen half-written is taken in as it is and again when the write ends. That costs one
  more change and is accepted.

### 3.4 A file that comes back

Added on 2026-12-27, decided with the maintainer.

A path's text has one history, and a file that goes from the disk is a gap in it, not its end. The
workspace **sets aside** the file as it held it: its text, its steps and its changes. While it is set
aside, the path is refused as `no_such_file`. A folder at the path is a file gone too. When a look finds a
text at the path again, that is **the next change from the text set aside**, by `disk`, with the next
number, and with no edits when the text is the same.

So a block follows the return as it follows any change, and a window applies it to the text that a lost
block kept: the block is shown again, with the cursor on its text. No event, push or state is new.
Whether a look fell in the gap or not, everyone ends with the same text, blocks and cursor. An undo
outlives the gap; one asked for while nothing is at the path is refused, and forgets its group. A folder
there refuses the undo too, but forgets nothing: unsaved edits may still be held.

Left out: a file made through the core where one went, or renamed to that path, is another file. The
blocks of the one that went stay `lost` until the document is read again. Part 4 decides whether that is to
be a return too. A rename on the disk is not followed: the old path has lost its file.

### 3.5 The watcher is a hint

Added on 2026-12-27, decided with the maintainer. It takes the place of a queue of paths.

A system's watcher can tell late, tell of a folder only, or lose count. So what it tells is only a **hint**
that something may have changed, and names no file. After a hint the core makes a **round**: it looks once at
every held file, open or set aside, one for each hold of the lock. A hint during a round makes one more round
after it. A change nobody told of is then found at the next hint of any kind.

Any sign is a hint: an event with no path, an error and a lost count too, and what happens under `.git/`, as
every git operation ends there. Only what happens under `target/` alone, and that a file was opened, read or
closed, are none. The close of a file that was open for writing is one. The start of a watch is a hint.

A window that becomes active gives the same hint, by the new request `look_at_the_disk`, and so does one that
first reads a block as `behind`. It is not enough for that window to read the document again: a query keeps
nothing, so no other window would be told.

Left out: a pause between rounds, a check of a file's time and size before it is read, and looks by the clock.
A round takes milliseconds.

## 4. A key in a long file

### 4.1 First, a profile

The reading of the code says the cost is the full parse and colour of the typed block at each
key, then the copies of the document. Nothing was profiled. The plan's first task measures where
the 9 ms goes in `cases.toml`. If the parse is not most of it, the plan stops and this section is
looked at again.

### 4.2 Colours off the path of a key

- When a block's text changes, its layout is made at once **without a parse**: the line starts
  are found, and the colours it had are carried over the edit. A span before the edit stays, and a
  span after it moves by the edit's length. A span keeps its colour, and grows or shrinks by the
  edit, when the edit starts after the span's start and ends at or before its end. So a letter
  typed in a comment or at its end, or its last letter deleted, leaves the comment in one colour.
  The rule is the same for every colour, so a letter typed right after `fn` is in the keyword's
  colour until the answer comes. A colour can also be wrong like that when a quote typed in a
  string ends it. Where two spans meet at an insertion, the one before takes what is typed and the
  other only moves. Any other span that the edit touches is cut to plain. The letter is shown in
  that frame.
- The layout then says the block's **colours are owed**: its number, file, version, lines and
  text. The view gives this as a plain value and takes the answer as a plain value. It starts no
  thread.
- **The window colours on a thread of its own,** the newest owed version of a block only, and
  gives the spans back to the view. The view takes them if the block is still of that file, at that
  version and on those lines, and drops them otherwise. Then it asks for a paint.
- A block that arrives new, with no colours to carry, is shown plain and coloured the same way.
  A block under 16 KiB is coloured at once on the path, as today, so a short file never flashes
  plain.

### 4.3 The smaller cuts

- A block is found equal to an old one by its number and version, not by comparing its text.
- A push that changes nothing (the echo of the view's own edit) lays nothing out again.
- The whole copy is not cloned for each reply where a move will do.
- In the core, `edit_text` and `take_back` ask the disk for a file's size, time of change and
  identity before they read it, and skip the read and the hash when the three are as last seen.
  Every other command reads the file in full as today, `save_file` among them, so a change the
  three miss is still caught before anything is written.

### 4.4 Room for the larger fix

The larger fix keeps a parse tree for each block, gives it each edit, and asks for colours of the
lines on screen only. To leave room, the owed work names the block, its file, its version and its
lines, and gives the text. It does not carry the edit: a colourer that keeps a tree knows the last
text it was given and finds the edit itself, off the path of a key. Then the larger fix replaces
what the colouring thread does; the owed colours, the carried spans and the answer taken by
version all stay. Its own hard part is not touched here: it drops `tree-sitter-highlight`, so a
language inside another (code in Markdown) has to be handled by hand.

## 5. Broken files

- **A file that does not parse is one node, whoever broke it.** A file typed broken now behaves
  as one opened broken already does: `nodes` gives the file's own node, `read_node` reads it,
  `replace_node` on it is allowed whether the new text parses or not, and `delete_file` takes it.
  A replacement that parses settles the file, and its nodes are back.
- **A person still typing is protected by the rule that exists:** `replace_node` names the node by
  the id that was read and is refused if the file changed since. No time limit is added.
- `insert_node`, `delete_node` and `whole_lines` are still refused, because there are no nodes
  inside to name. Adding a block of a stretch of a broken file stays refused; part 4 decides it.
- **The refusal says what to do, and that somebody may still be typing.** The file does not parse,
  who changed it last, then: "Somebody may still be typing. Try again shortly; if it stays broken,
  read the file as one node (ask nodes for the kind file) and replace it whole." The wire name
  `not_parsing` stays.
- **The tool `nodes` says so too.** Above the one line of a file typed broken stands the same first
  sentence, then "Somebody may still be typing. Until it parses, the file is one node." A file
  opened broken, or replaced by text that is still broken, has no such line: it was broken before
  anybody typed in it, so `nodes` says nothing of it, even when a person then types on.
  The messages on the wire and the command line's output do not change.
- The window design's section 5.2 and its call 3 ("an agent is held off a file for as long as a
  person leaves it broken") are changed to say this.

## 6. Approaches

**Changes on disk.** (a) A watcher that queues into the one joining thread, one file for each
command: chosen, because the rule of one thread stands and a key never waits long. (b) A second
thread that calls the command: simpler to wake, but it bends the rule. (c) Looking at every open
file on a timer: no new dependency, but late by the timer and work when nothing changed.

**A key.** (1) The cheap cuts only: the parse stays and the cost still grows with the file.
(2) Colours off the path of a key: **chosen by the maintainer on 2026-12-27.** (3) An incremental
parse and colour for the lines on screen: the proper fix and the largest; left until a profile
asks for it, and part 4's smaller blocks shrink the parse meanwhile.

**Broken files.** (a) A broken file is one node: chosen, because one state of a broken file
already works this way and nothing new is learnt by an agent. (b) Tell the agent to `discard`:
that command is the person's. (c) Let `save_file` clear the state: the file would still not parse.

## 7. Tests

At the service level, with `in_memory()` and a fixed clock.

- Disk: a path told to the double is taken in and announced once; a file not open is dropped; ten
  paths are ten commands; a file gone makes its block `lost` in a push; unsaved edits are kept.
- Keys, in `view/tests/`: after a typed letter the frame has the letter and the carried colours
  before any answer; an answer for an old version is dropped; `j k` in the typing layer loses no
  `j` while colours are owed. The measurement is run again and written down beside the old one.
- Broken: a file typed broken and saved is read, replaced whole and parses again; a replacement
  after one more typed letter is refused as changed; the refusal's text names the way.

## 8. Left to the builder

How the joining thread waits on both sources; the names inside the new port and command; where
the colouring thread lives in `window/`; the exact size under which a block is coloured at once
(16 KiB is a first guess, to be set from the profile).
