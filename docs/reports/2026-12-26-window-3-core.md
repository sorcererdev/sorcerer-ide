# Window, part 3, the core's half: report, 2026-12-26

What the core can do now, what differs from the plan and the two designs, what the maintainer has to
decide or know, what the window's half starts from, and the known limits. The designs are
[the window's](../superpowers/specs/2026-12-25-window-design.md) (sections 5.2 to 5.5) and
[part 3's](../superpowers/specs/2026-12-26-window-3-edits-design.md); the plan is
[here](../superpowers/plans/2026-12-26-window-3-core.md).

## What can be done now

**At the window, nothing new yet.** It still shows, moves and copies. Its half comes next.

**A program that speaks to the core can now edit as a person does.** Over one connection to the socket
it can:

- type in a block, letter by letter, also while the text is broken: `(` and then `)`;
- undo and redo what was typed, in every file it was typed in, while an agent goes on changing the
  same files;
- save all the files of a document at once;
- be told of every change to the files it shows, whoever made it, without asking.

**What an agent notices:** while a person's typing leaves a file broken, a change to one of its nodes
is refused with `not_parsing`, and the agent is told so. Before and after, its ids are followed over
what was typed.

## What was built

| Part | Built |
|---|---|
| Kernel | A range is followed through a change, with whether it was touched. |
| `workspace` | `edit_text`, `settle`, `take_back`, `open_lines`; the query `changes_after`; numbered changes, announced in order through the port `Announcements`. |
| `documents` | `type_in_blocks`, `undo`, `redo`, `save_document`, `follow_changes`. A block follows its text. |
| `protocol` | Four requests (`type_in_blocks`, `undo`, `redo`, `save_document`); two pushes (`block_changed`, `file_saved`) between the replies of a watching connection. |
| `src/main.rs` | One thread that follows each event, pushes it, then settles the files. |

[The architecture document](../architecture.md) says how they work together.

## Numbers

- **Tests:** 1,309 pass and none fail, on macOS: 974 in the core, 301 in the view, 34 in the window
  (`cargo test -p <crate>`, summing the "test result" lines). There were 1,046 before this part.
  Linux and Windows were not run; CI will show them.
- **A key** is answered in 0.06 ms in `fixed_clock.rs` and 0.16 ms in the longest file of `src/` (1,238
  lines), at the median. The worst single key through the socket, in the three runs that set the budgets,
  took 2.24 ms, on a machine that was not idle.
- **The look at the disk is the first thing to take off the path of a key.** It is more than a third
  of a key in the short file, and in the long one a sixth to nearly a half, depending on whether the
  hash of what was read is counted. The plan's line was a tenth.
- **Undo of 2,000 keys** with an agent's change in the middle: 7 ms in the short file, 80 ms in the
  longest, 0.21 s in one of 5,000 lines. Other commands wait meanwhile.
- **Another window is behind** by about 3 ms in the longest file and 13 ms in 5,000 lines when a
  parse is under way.
- **Memory:** 33 to 50 MB for each open file that has had 10,000 changes.

All are in [the measurements](../measurements/2026-12-26-typed-edit.md), with the commands. The
budgets there are loose, since one of the three runs they come from was disturbed.

## What differs from the plan and the designs

The largest first. Each can be overruled; the cost is what a change would take.

1. **A file keeps its last 10,000 changes, not 256.** Each key is one change, and an undo uses up as
   many again, so with 256 a long stretch of typing could never be undone. *Cost:* a constant; the
   price is the memory above.
2. **Change numbers never begin again for a path while the core runs.** The design counts from when a
   file is opened. But a file can be closed with no event, and an old number would then name another
   author's change, which an undo would take back. *Cost:* a small map of last numbers, never pruned.
3. **A text is taken back by its bytes, never because the version is the same.** The plan had a
   short cut: same version, apply the reverse as it is. An agent may have deleted the text and written
   the same again, and the undo would have removed the agent's. The short cut now holds only when all
   that came after was typed and taken back again, by number. *Cost:* one function.
4. **What a person types in a block stays in that block.** A key at a block's last byte lands before
   text that an agent has since put exactly there. The design's rule, that the later edit lands after,
   holds everywhere else. *Cost:* one fact on each typed edit.
5. **Every key names the last change its text held**, beside the version, and "no change yet" is a
   value of its own (0 on the wire). A file can have the same version twice, with the block in another
   place each time. *Cost:* two fields on the wire.
6. **The reply to a key alone brings a window up to now**, with all the changes since the one it
   named, also those it was told of. *Cost:* the window skips numbers it has had.
7. **A window is told of its own typing too**, once, when the event comes; else a second window
   would never see it.
8. **Once a file is changed, nothing is refused.** An agent that renames a file at that moment can no
   longer turn a key that was made into a refusal, or lose its undo.
9. **An undo that can never work is forgotten, not kept.** The design leaves a refused group in
   place. That still holds when another change is in the way (`changed_since`). But a group whose
   edits are kept no longer (`edit_not_kept`), or whose file is gone (`no_such_file`), would block
   every undo behind it. An undo pressed while a file is away therefore loses that group. A group is
   also forgotten when one of its files is made, deleted or renamed.
10. **Adding a block opens its file.** A file nobody has opened announces no change, so its block fell
    behind for good at the first change on the disk. *Cost:* the small command `open_lines`.
11. **A file typed broken takes no node command at all** until it parses again, as the design says. The
    consequence was not foreseen: see the first point of the next section.
12. **Limits on a client that does not read.** The plan had 10,000 lines. There are also 64 MiB, not
    counting the longest line, so that one long document always arrives; 30 seconds with a line waiting
    and nothing taken; and 2 seconds when the core stops. The 64 MiB were first meant to count what waits
    before a new message; leaving out the longest line does the same wherever that line is in the queue.
13. **The aim of 0.1 s for a huge undo was dropped.** Nearly all of the time is the hash of one version
    for each key. Hashing larger pieces is later work in the kernel.
14. **An insert strictly inside a range that the same call removes is refused** as `edits_overlap`:
    there is no right place for it. The text is "two edits of {file} overlap."
15. **`edit_not_kept` says "that edit of {file} can no longer be taken back."** It is not always too
    old: its file may have been closed since.
16. **`documents`' domain names ten types of `workspace`** (`Author`, `ChangeMade`, `ChangeNumber`,
    `FilePath`, `FileText`, `LastChange`, `Refusal`, `TextEdit`, `TimeOfTheVersion`, `WholeLines`).
    The rule allows what a lower feature re-exports; four were listed before. *Cost if overruled:*
    wrapper types.
17. **A panic while passing a change on costs that change only.** The core says so on standard error and
    goes on. A window then misses a number (see the window's list).
18. **Smaller ones.** Two blocks of a file may touch, and the document keeps which is above. An event
    carries the text after it. A query that takes in a change of the disk announces nothing, since it
    keeps nothing. `settle` takes its text under the command lock, since a change is announced a moment
    before the open files have it. When nobody listens, announcements are not kept. `WholeLines`, the
    measure of a node's lines, carries the number of the file's last change; a new block starts with that
    change as followed and told, so it goes through no older one that still waits. A block of a whole
    file follows every change above its number, whatever its version. A query on nodes that comes before
    `settle` records nothing, so an id it gave is refused as `read_again` once the text has moved on; the
    plan's test of that could not pass as written, and was changed.
19. **A document read before a change is followed has its blocks caught up.** Otherwise a block of part of
    a file was `behind`, with no text, for as long as the thread that follows was busy, and a window
    that opened then kept an empty block. The read keeps nothing, so the change is still told once.
    *Cost:* one query, `text_and_changes`.

### The plan's eight calls

| Call | Now |
|---|---|
| 1. A reverse is followed through every way its bytes came | Changed in how: worked out from the edits and their own reversals (3 above). |
| 2. Blocks follow a change edit by edit, in `documents` | Stands. |
| 3. A block follows every change to its file, and is told of each | Stands. |
| 4. Numbers count for each open file and start again at 1 | **Overturned** (2 above). |
| 5. `next_reply` skips pushes; `next_message` gives both | Stands. |
| 6. A connection with more than 10,000 lines waiting is closed | Stands, with more limits (12 above). |
| 7. A block of a whole file stays the whole file | Stands. |
| 8. The edits of one file in a call name one version and do not overlap | Stands, and they name one last change too. |

## For the maintainer to decide or know

- **An agent cannot mend or delete a file that was typed broken and saved.** Every node command is
  refused until the text parses, so the agent is stuck until a person mends it. The maintainer would
  like an agent to be able to; it was put off on 2026-12-26 and is work for later.
- **`undo` takes back the newest typed change of the document, whoever typed it.** With two windows on
  one document, one undoes the other's typing, until people are told apart.
- **An undo that another change is in the way of shuts off every older one.** Refused as
  `changed_since`, the group stays the newest, so each `undo` after it is refused too, and nothing typed
  before it can be undone, in other files of the document either. It takes an agent that rewrote what was
  typed, or a `discard`. **To decide before the window's half:** it stays so, as the design says, or a
  second `undo` goes past the refused group to the one before it.
- **An agent's `save_file` with no file named saves a person's half-typed text too**, also when it does
  not parse. With the first point of this list, an agent can save what it then cannot mend.
- **A person's lines are not guarded from an agent that has read them.** An agent whose id was read
  before a key is refused if the key changed that node. One that reads after it may replace the function
  while the person is still in it. It was the first finding of the second prototype, and it is not in
  this part.
- **There is no file watcher.** A `git checkout` or a `cargo fmt` reaches a window only when a command
  next looks at that file, such as a key typed in it.
- **The real window has not been run against a core that pushes.** From reading, it does no harm: the
  window never reads, the core closes the connection after a while, and the window does not notice.
  The hand run is below, and should be done before the merge.

### Hand run

Use a second clone, so that the core serving the first is left alone: a core listens for its own folder
only. The branch need not be pushed, as the clone is made from the first clone's folder. Start there, and
run every command after the first in `sorcerer-hand-run`, in each terminal. Do not use an installed
`sorcerer-ide`: `./target/release/` is this branch.

1. In the first clone's folder, then in the new one:

   ```sh
   git clone --branch window-3-core . ../sorcerer-hand-run
   cd ../sorcerer-hand-run
   cargo build --workspace --release
   ./target/release/sorcerer-ide serve
   ```

   It says "serving this repository".
2. In a second terminal, first go to `sorcerer-hand-run`, then:
   `./target/release/sorcerer-ide-window src/platform/adapters/fixed_clock.rs`.
   The file shows.
3. In a third, first go to `sorcerer-hand-run`, then paste this. It finds the id of the function `now` and
   replaces it. The id changes with each replace, so it is looked up each time:

   ```sh
   change_now() {
     [ "${PWD##*/}" = sorcerer-hand-run ] || { echo "go to sorcerer-hand-run first"; return 1; }
     file=src/platform/adapters/fixed_clock.rs
     id=$(./target/release/sorcerer-ide nodes $file --kind function_item | awk '/fn now/ {print $1}')
     printf 'fn now(&self) -> SystemTime { /* %s */ self.time }' "$1" |
       ./target/release/sorcerer-ide replace $file "$id"
   }
   change_now 0
   ```

   It says "changed, not saved". The window goes on showing the old text: that is expected until its own
   half is built.
4. In the third again: `for n in $(seq 100); do change_now $n; done`. So many are needed because the
   system itself holds the first few kilobytes for a window that does not read. Then wait more than 30
   seconds: the core closes the window's connection.
5. Scroll, move the cursor and copy in the window: all works as before. The core has printed no error, and
   still serves: `./target/release/sorcerer-ide document` shows `/* 100 */` near its end.
6. `:q` closes the window. Then, in the third terminal, where the check of the folder comes first because
   `stop --discard` throws away unsaved edits:
   `[ "${PWD##*/}" = sorcerer-hand-run ] && ./target/release/sorcerer-ide stop --discard`.
   It ends this clone's core at once and says "stopped". The clone can then be deleted.

What was seen: (the maintainer fills this in.)

## For the window's half

Its plan starts from this list.

- **Read pushes all the time**, with `next_message`, on a thread of its own. A client that reads
  nothing is closed after 30 seconds with a line waiting. **Connect again when closed**, with `watch`,
  and start from the document it gives.
- **Apply a block's changes in the order of their numbers.** Skip a number already had. Compare `old`
  with the version of the copy as well. When a number is missing, wait for the push that fills the gap.
  A change outside the block comes too, with no edits: the version and the number still move on.
- **Send with every key** the version and the number of the last change that the copy holds: `version`
  and `last_change`, 0 for none yet. Both come with each block of the document.
- **Name the group.** A key with `group` left out starts a new undo; its reply gives the number for the
  next key of the same change.
- **On `group_closed`, send the same key again with `group` left out**, or it is lost. With two windows
  this is routine: a key typed in the other one, or an undo, closes the group of the change being typed.
- **A block given as `behind` has no text to apply changes to.** A change that only waits to be followed
  no longer causes it. Three things do: a change on the disk that no command has looked at, one that
  nobody saw, and, very rarely, a read in the instant a change is being recorded (see the known limits).
  Not all of them bring a push for the block, so do not wait for one: read the document again a moment
  later, and when a push for the block comes.
- **`unsaved` cannot be kept from pushes alone.** An undo back to the saved text, or a change on the disk,
  alters it and no message says so. Read the document again for it.
- **After a panic in the core's event thread** windows wait for a number that never comes. The core
  should then close the watching connections, and `documents` should follow what was missed
  (`changes_after`), or a block of a part of a file is told of nothing more until someone types in that
  file. Both are to be built with connecting again.
- **The view's in-process core needs the three steps of that thread** for its tests: follow, push,
  settle. Today it drops the announcements.
- **A rename onto the path of a block** can give `text_changed`, or `block_behind` when a block is
  added, until the document is read again.
- **A late event can forget a newer undo.** A file made, deleted or renamed forgets the groups in it
  when the event is followed, and something may have been typed since. It needs a number in those three
  events.

## Known limits

- **Ids after an undo.** A node's id read before the undo is followed only if the text comes back to a
  version the core has recorded. Otherwise the agent is told to read again.
- **An agent's id lasts 256 steps.** Each key that leaves a text that parses is one step, so beside a
  person who types, an id read more than 256 such keys ago is refused as `read_again`.
- **A document read in the instant between the announcing of a change and its landing** can still give a
  block of a part of a file as `behind`, if the change was followed in that instant. It was found by
  reading and never seen.
- **A file that goes from the disk and comes back** with another text leaves a block of a part of it
  `behind`. This is left to part 4, with lost blocks.
- **A very large undo holds up other commands.** One edit of 16,000 ranges took 1.3 s to take back, and
  9,900 keys each on a line of its own about 2 s. Both are from the reviews of the tasks and were not
  measured again today.
- **The first key in a file that is not open costs a parse** (3 ms in the longest file). A window does
  not meet it, as adding a block opens the file.
- **While someone types without a pause in a long file,** parses are begun and thrown away. The design
  asks for that; replies do not wait for it, but pushes do.
- **The benchmark's budgets can fail at random on a busy machine.** One of the runs came close to one
  of them.

## What `spellbook check` cannot check of the new rules

They are about which function calls which, and in what order, and a match sees one piece of syntax.
They are written as a rule for scry (`changes-in-one-place-and-in-order`), and as a gap in
`rules.toml`:

- that a command changes the open files only in `Workspace::change`, and so announces what it did (all but
  `close_workspace`, which ends the workspace and announces nothing);
- that `edit_text` and `take_back` never parse the text they wrote, and leave it to `settle`;
- that the lock of `documents` is taken before the one of `workspace`;
- that the thread in `src/main.rs` follows, then pushes, then settles;
- which types of `workspace` the domain of `documents` may name.

Nor does a test guard what `src/main.rs` does after a panic, while it passes a change on or while it
settles a file. Both were tried once in a copy with a panic put in; the program's own file has no place for
a test to put one.

A gap in the core's own tools was met too: blank lines at the very end of a Markdown file belong to
no node but the file's own, so taking one out means replacing the whole file.
