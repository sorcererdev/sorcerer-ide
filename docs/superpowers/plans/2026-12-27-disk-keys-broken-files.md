# Changes on disk, a key in a long file, broken files: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The core takes in a change on disk by itself and tells a window; a key's work no longer
grows with the parse of its block; an agent can read, replace and delete a file that does not
parse.

**Architecture:** Three parts, each a branch and a pull request of its own, in this order: A
(disk), B (keys), C (broken files). A adds a port and a command to `workspace` and one push; the
one joining thread drains it. B moves the colouring of a large block off the path of a key: the
view carries the old colours over the edit and asks the window, by an effect, to colour on a
thread. C makes a file typed broken one node, as a file opened broken is.

**Tech Stack:** Rust 1.90 (core), 1.100 (`view/`, `window/`). One new dependency, `notify`, in
the core, if the dependency check of CONTRIBUTING.md passes it.

**Spec:** [the design](../specs/2026-12-27-disk-keys-broken-files-design.md). Read it before a
task. This plan departs from it in two places, both in part A and both said there: the wait of
the joining thread is pinned, and a lost block is told by a push of its own.

## Global Constraints

- The rules of `CLAUDE.md` hold for every task. Every change to a file's text goes through the
  `mcp__sorcerer__` tools, saved before `cargo` or `git`. No `sed` on a repository path.
- New commands, queries and ports are made with `spellbook new …`; module lines come from
  `spellbook sync`.
- No Git worktree. Tasks run one after another. Branches: `disk-changes`, `key-cost`,
  `broken-files`, each cut from `main` after the one before is merged.
- Tests are at the service level, with `in_memory()`: no sleeping, no network. A test that waits
  for another thread waits on a reply, a push or `Announced::wait`, never on time.
- `cargo build --workspace` and `cargo test --workspace` pass after every task. Where a public
  type changes, every use of it is repaired in the same task.
- The tests' numbers are the designs': `fixed_clock.rs` version A is 1,046 bytes and starts
  `5613ed51`; B (after `(` at byte 1037) starts `769010e9` and does not parse; C (after `)` at
  1038) starts `f7dc094e` and has 118 nodes.
- No agent or background work on weekdays between 9:00 and 17:00, America/New_York.

## Review Focus

1. A checkout changes a file that has unsaved edits in a window: the edits are kept, the file is
   `Moved`, nothing is announced as a change. (Test in A2.)
2. Our own `save_file` wakes the watcher: nothing is taken in, nothing announced, and the joining
   thread does not go round for ever. (Test in A2 and A5.)
3. A checkout puts a folder, or bytes that are not UTF-8, where an open file was: no panic, and
   the joining thread goes on to the next path. (Test in A2.)
4. Carried colours after typing a letter of more than one byte (`é`), and after deleting across
   a span's edge: every span lies inside the text and on character boundaries. (Property test in
   B3.)
5. A person's `u` after an agent mended the file they broke: refused as `changed_since` and
   skipped, as after any agent's change, not a panic. (Test in C1.)

---

## Part A: changes on disk (branch `disk-changes`)

### Task A1: the port, its queue, and one wait for both

**Files:**
- Create: `src/workspace/internals/ports/disk_changes.rs` (`spellbook new port`),
  `src/workspace/internals/adapters/queued_disk_changes.rs`
- Modify: `src/workspace/internals/adapters/queued_announcements.rs`, `src/workspace/main.rs`,
  `src/main.rs` (`pass_events_on`), `view/src/link/in_process_core.rs` (its own `pass_events_on`)
- Test: `tests/workspace_disk_changes.rs` (new)

**Interfaces, produced:**

```rust
// ports/disk_changes.rs
pub trait DiskChanges: Send + Sync {
    /// One path that changed on disk and was not yet given, oldest first, or `None`.
    fn next_changed(&self) -> Option<FilePath>;
}

// adapters/queued_disk_changes.rs: the port for the running core and for tests, as the queue of
// announcements is. A path that waits already is not queued again.
impl QueuedDiskChanges {
    pub fn new(wake: Box<dyn Fn() + Send + Sync>) -> QueuedDiskChanges;
    pub fn changed(&self, path: FilePath); // queues, then calls `wake`
}

// main.rs
pub struct Heard { pub events: Vec<Event>, pub disk_changed: bool }
impl Announced { pub fn wait(&self) -> Option<Heard>; } // was Option<Vec<Event>>
impl TestDisk { pub fn tell_changed(&self, path: &str); }
```

`QueuedAnnouncements` gains `nudge()`: it sets a flag and wakes `wait`, which gives the flag as
`disk_changed` and clears it. `Workspace` gains the field `disk_changes: Arc<dyn DiskChanges>`;
`real` and `in_memory_with_parser` build the queue with a `wake` that calls `nudge`. This departs
from the design's section 8, which left the wait open: it is one wait, on the queue that exists.

- [ ] **Step 1:** Write the failing tests: `a_path_told_wakes_the_wait` (after
  `disk.tell_changed("src/a.rs")`, `announced.wait()` is `Some` with no events and
  `disk_changed == true`); `a_path_told_twice_waits_once`; `events_and_a_path_come_in_one_wait`.
- [ ] **Step 2:** Run `cargo test --test workspace_disk_changes`. Expected: does not compile.
- [ ] **Step 3:** Make the port, the queue, `nudge`, `Heard` and `tell_changed`. Both
  `pass_events_on` functions take `heard.events` and ignore `disk_changed` for now.
- [ ] **Step 4:** Run `cargo test --workspace` and `spellbook check`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task A2: the command `take_in_from_disk`

**Files:**
- Create: `src/workspace/commands/take_in_from_disk.rs` (`spellbook new command`)
- Test: `tests/workspace_disk_changes.rs`

**Interfaces:** consumes `DiskChanges::next_changed`, `look_at_the_disk`, `Workspace::change`.
Produces:

```rust
pub enum MoreWaits { Yes, No }
/// Looks at one open file that changed on disk and announces what the look took in.
pub fn take_in_from_disk(workspace: &Workspace) -> Result<MoreWaits, Refusal>;
```

Inside one `Workspace::change`: take paths from the port until one is open or none is left; look
at that one; keep `looked.open`, announce `looked.events_taken_in()`; a refusal of the look is not
the command's (it answers `Ok`). `Yes` when a file was looked at, `No` when the port ran dry.

- [ ] **Step 1:** Write the failing tests, each on `Workspace::in_memory_announcing`:
  - `a_change_on_disk_is_taken_in_and_announced_once`: open A by `nodes`-then-`open_lines`,
    write D to the disk, `tell_changed`; one `FileChanged` by `Author::Disk`; a second call
    answers `No` and announces nothing.
  - `a_file_that_is_not_open_is_dropped`.
  - `ten_files_are_ten_commands`: ten open files told; the command answers `Yes` ten times, with
    one event after each.
  - `unsaved_edits_are_kept` (Review Focus 1): type `(`, write D, tell; no event, and
    `unsaved_files` says `disk_moved`.
  - `our_own_save_takes_nothing_in` (Review Focus 2): `save_file`, tell; no event.
  - `a_folder_or_bytes_that_are_not_text_do_not_stop_it` (Review Focus 3): two files told, the
    first now not UTF-8; the command answers `Yes`, then takes in the second.
- [ ] **Step 2:** Run them. Expected: fail, no such command.
- [ ] **Step 3:** Write the command.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task A3: a file that goes is announced

**Files:**
- Modify: `src/workspace/queries/file_now.rs` (`Looked`, `held_file_now`), its doc comment
- Test: `tests/workspace_disk_changes.rs`, `tests/workspace_disk.rs`

**Interfaces, produced:** `Looked` gains `pub closed: Option<Event>`: `FileDeleted { file,
version: the held text's, author: Author::Disk }` when the look closed a file found gone with
nothing unsaved. `Looked::events_taken_in` gives it too, so every command that finds the file gone
announces it, not only the new one.

- [ ] **Step 1:** Failing tests: `a_file_gone_is_announced_as_deleted_by_the_disk` (through
  `take_in_from_disk`); `a_key_that_finds_its_file_gone_announces_it` (through `edit_text`, which
  is still refused `NoSuchFile`); `a_file_gone_under_unsaved_edits_announces_nothing`.
- [ ] **Step 2:** Run. Expected: fail, no event.
- [ ] **Step 3:** Add the field and fill it in the one arm of `held_file_now`.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task A4: a lost block is pushed

The design says "pushed as a `BlockChanged`". A `WireBlockChange` carries edits and no state, so
this plan adds a push of its own, the one part 4's design names.

**Files:**
- Modify: `src/documents/internals/domain/document_event.rs`,
  `src/documents/commands/follow_changes.rs`, `src/protocol/messages.rs` (`Push`), the place
  `push` turns a `DocumentEvent` into a `Push`, `view/src/view/from_core.rs`, `view/src/copy.rs`
- Test: `tests/documents_following.rs`, `tests/protocol_pushes.rs`, `view/tests/following.rs`

**Interfaces, produced:**

```rust
DocumentEvent::BlockLost { document: DocumentName, block: u64 }
Push::BlockLost { document: String, block: u64 }
// {"push":"block_lost","document":"main","block":1}
```

`follow_changes` gives one `BlockLost` for each block of the file on a `FileDeleted`, whoever the
author, after forgetting the edits as today. The view's copy sets that block's `state` to `"lost"`
and empties its text; a block it does not hold is ignored.

- [ ] **Step 1:** Failing tests: `a_deleted_file_loses_each_of_its_blocks` (two blocks, two
  events, in the document's order); `block_lost_is_one_line_of_json` (the line above, exactly);
  in the view, `a_lost_block_shows_its_header_and_no_lines` (the header ends `  lost`).
- [ ] **Step 2:** Run. Expected: fail.
- [ ] **Step 3:** Add the event, the push and the view's step.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task A5: the joining thread drains the port

**Files:**
- Modify: `src/main.rs` (`pass_events_on`), `view/src/link/in_process_core.rs` (the same)
- Test: `tests/program.rs` or `tests/protocol_pushes.rs`, with the in-process parts

In each turn of the loop, after the events are passed on and the files settled: if
`heard.disk_changed`, call `take_in_from_disk` **once**, inside `going_on_after_a_panic`; on
`MoreWaits::Yes` nudge again, so the next turn passes that file's events on before the next file
is looked at. The helper is named for the step (`look_at_one_changed_file`).

- [ ] **Step 1:** Failing test `a_checkout_reaches_a_watching_window`: a link watches `main` with
  a block of A; the test writes D to the disk and tells; the link reads one `block_changed` push
  by `disk`. And `a_removed_file_reaches_a_watching_window`: one `block_lost`.
- [ ] **Step 2:** Run. Expected: the test waits for ever (give it the suite's usual limit).
- [ ] **Step 3:** Write the step in both functions.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task A6: the watcher on the real disk

**Files:**
- Create: `src/workspace/internals/adapters/watched_folder.rs`
- Modify: `Cargo.toml` (`cargo add notify`), `src/workspace/main.rs` (`real`), `NOTICE` and the
  dependency table of the window design if the check asks, `docs/architecture.md`, `CLAUDE.md`
  ("A change is made in one place" gains a sentence on the disk)
- Test: `tests/workspace_real_disk.rs`

**Interfaces, produced:** `WatchedFolder::start(root: &Path, queue: Arc<QueuedDiskChanges>) ->
Result<WatchedFolder, String>`; dropping it ends the watch. It queues each changed path as a
`FilePath` from the root, and drops paths under `.git/` and `target/` and paths that are no
`FilePath`. `Workspace::real` starts it and holds it; when it cannot start, the core reports the
message once and runs without it, as it does today.

- [ ] **Step 1:** Run the dependency check of CONTRIBUTING.md on `notify`. If a licence fails,
  stop and report: the fallback (the system's interface) is a decision for the maintainer.
- [ ] **Step 2:** Failing test `a_file_written_by_another_program_wakes_the_wait`: a workspace on
  a temporary folder, a file written with `std::fs`, then `announced.wait()` gives
  `disk_changed == true`. And `a_file_under_the_git_folder_does_not`: write there, then a second
  file outside; the first wait is for the second file (`next_changed` gives it first).
- [ ] **Step 3:** Write the adapter.
- [ ] **Step 4:** Run `cargo test --workspace` and `spellbook check`. Expected: pass.
- [ ] **Step 5:** Commit. Write the report `docs/reports/2026-12-27-disk-changes.md` with a hand
  run for the maintainer: `git checkout` of another branch with a window open.

### Task A7: a file that comes back

Added on 2026-12-27, from section 3.4 of the design.

**Files:**
- Modify: `src/workspace/internals/domain/open_files.rs`, `src/workspace/queries/file_now.rs`,
  `src/workspace/commands/take_in_from_disk.rs`, `src/documents/commands/follow_changes.rs`,
  `src/documents/internals/domain/groups.rs`, `view/src/out_of_date.rs`, `view/src/copy.rs`,
  `docs/architecture.md`, `CONTRIBUTING.md` (CC0-1.0, the licence of `notify`)
- Test: `tests/workspace_disk_changes.rs`, `tests/documents_following.rs`,
  `tests/documents_typing.rs`, `tests/protocol_pushes.rs`, `view/tests/lost_blocks.rs`

**Interfaces, produced:** `OpenFiles::file_set_aside(&self, path) -> Option<&Arc<OpenFile>>` and
`OpenFiles::holds(&self, path) -> bool`; `OpenFiles::without` sets the file aside, and `with` drops
what was set aside at the path. No new event, push or state.

- [ ] **Step 1:** The workspace sets a file that goes aside, and takes its return in as the next
  change from its text, by the disk.
- [ ] **Step 2:** A folder at the path of an open file with nothing unsaved is a file gone.
- [ ] **Step 3:** Tests that blocks and pushes follow the return, with no code of their own.
- [ ] **Step 4:** The view applies the return to the text that a lost block kept.
- [ ] **Step 5:** An undo outlives the gap: `follow_changes` forgets no group on a `FileDeleted`.
- [ ] **Step 6:** The documents.
### Task A8: the watcher is a hint

Added on 2026-12-27, from section 3.5 of the design. It takes the place of the queue of paths of tasks A1, A5
and A6.

**Files:**
- Create: `src/workspace/internals/domain/hinted.rs`, `src/workspace/commands/look_again.rs`,
  `view/tests/focus.rs`
- Rename: `src/workspace/internals/adapters/queued_disk_changes.rs` to `noted_disk_changes.rs`
- Modify: the port `disk_changes.rs`, `watched_folder.rs`, `open_files.rs`, `take_in_from_disk.rs`,
  `src/workspace/main.rs`, `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`,
  `src/cli/queries/reply_text.rs`, `view/src/input.rs`, `view/src/exchange.rs`, `view/src/copy.rs`,
  `view/src/view/`, `window/src/document_window.rs`, the documents
- Test: `tests/workspace_disk_changes.rs`, `tests/workspace_real_disk.rs`, `tests/protocol_answer.rs`,
  `tests/protocol_pushes.rs`, `tests/cli_replies.rs`, `view/tests/focus.rs`, `view/tests/following.rs`,
  `window/tests/window.rs`

**Interfaces, produced:** `DiskChanges::hint(&self)` and `DiskChanges::take_hint(&self) -> Hinted`;
`look_again(&Workspace) -> Result<(), Refusal>`; `Request::LookAtTheDisk` and `Answer::Looking`;
`Input::BecameActive`; `TestDisk::tell_something_changed(&self)` in place of `tell_changed`. `OpenFiles::holds`
goes.

- [ ] **Step 1:** The port holds a hint, and `take_in_from_disk` makes a round.
- [ ] **Step 2:** `look_again`.
- [ ] **Step 3:** The watcher gives hints, one of them at its start.
- [ ] **Step 4:** The request and its answer.
- [ ] **Step 5:** The view asks for a look when its window becomes active.
- [ ] **Step 6:** The window tells it so.
- [ ] **Step 7:** The view asks for a look when a block is first read as `behind`.
- [ ] **Step 8:** The documents.

---

## Part B: a key in a long file (branch `key-cost`)

### Task B1: the profile, and the gate

**Files:** Create `docs/measurements/<date>-key-profile.md`.

- [ ] **Step 1:** Build in release. Run the command at the end of
  `docs/measurements/2026-12-27-window-typing.md` for `view/tests/neovim/cases.toml`, alone, and
  sample the window's process for its 500 timed keys with macOS's `sample`.
- [ ] **Step 2:** Write down the share of the window's thread spent in `GrammarColours::spans_of`,
  in `DocumentCopy` clones, in `LineStarts::of`, and in the equal-block compare.
- [ ] **Step 3:** **Gate.** If the colouring is under half of the key's time, stop and report to
  the maintainer; do not start B3 or B4. B2 and B5 go ahead either way.
- [ ] **Step 4:** Commit.

### Task B2: the smaller cuts in the view

**Files:**
- Modify: `view/src/layout.rs` (`DocumentLayout::after`), `view/src/shown_document.rs`
- Test: `view/tests/colour.rs`, with a `Colours` double that counts its calls

- A block of `blocks` with the number and version of an old one keeps that one's line starts and
  spans; its header is made again (a save changes `unsaved` and no version).
- `take_changes` lays nothing out when nothing was applied.
- `take_reply`, `take_changes` and `take_save` move the copy out (`std::mem::take`) and do not
  clone it.

- [ ] **Step 1:** Failing tests: `the_echo_of_an_edit_colours_nothing` (count stays);
  `a_save_colours_nothing_and_the_header_loses_unsaved`; `a_block_with_another_version_is_coloured`.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide-view --test colour`. Expected: the first two fail.
- [ ] **Step 3:** Make the three changes.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task B3: carried colours, and colours owed

**Files:**
- Create: `view/src/colour/carried.rs`
- Modify: `view/src/layout.rs`, `view/src/shown_document.rs`, `view/src/effect.rs`,
  `view/src/input.rs`, `view/src/view/the_view.rs`
- Test: `view/tests/colour.rs`, `view/tests/typing.rs`

**Interfaces, produced:**

```rust
// colour/carried.rs
/// The one stretch of `old` that `new` replaces, found from the bytes they share at each end,
/// and how long its replacement is. For "fn at()" and "fn xat()": (3..3, 1).
pub fn replaced_stretch(old: &str, new: &str) -> (Range<usize>, usize);
/// A span before the stretch stays, one after it moves, one it touches is dropped (plain).
pub fn carried(spans: &[Span], replaced: Range<usize>, new_length: usize) -> Vec<Span>;

// layout.rs
const COLOURED_AT_ONCE_BELOW: usize = 16 * 1024; // bytes of a block's text

// effect.rs
Effect::ColourBlock(ColoursOwed)
pub struct ColoursOwed {
    pub block: u64, pub version: String, pub file: String, pub text: String,
    /// What changed since the colours the block is shown in, for a colourer that keeps a tree.
    pub replaced: Range<usize>, pub new_length: usize,
}

// input.rs
Input::Coloured(Coloured)
pub struct Coloured { pub block: u64, pub version: String, pub spans: Vec<Span> }
```

A shown block whose text is `COLOURED_AT_ONCE_BELOW` or longer is never coloured on the path: an
old block of its number gives it carried spans, and a new one starts plain. Either way the view
queues one `ColourBlock` for that block and version. `Input::Coloured` sets the spans when the
block is still at that version, and is dropped otherwise. A shorter block is coloured at once, as
today, and makes no effect.

- [ ] **Step 1:** Failing tests:
  - `carried_spans_stay_inside_the_text` (Review Focus 4), a property test: for any text, spans
    and one edit (insert or delete, `é` among the letters), every carried span lies inside the
    new text, on character boundaries, in order and without overlap.
  - `a_letter_in_a_long_block_is_shown_before_its_colours`: a block of 20 KiB; after the reply
    the frame has the letter, the spans after it moved by 1, the double was not called, and
    `next_effect` gives one `ColourBlock` at the new version with `replaced` empty at the letter's
    byte and `new_length == 1`.
  - `colours_for_an_older_version_are_dropped`: two letters, then `Coloured` for the first.
  - `a_new_long_block_is_plain_until_coloured`.
  - `a_short_block_is_coloured_at_once`: 1,046 bytes, no effect, the double called once.
  - `j_then_k_loses_no_j_while_colours_are_owed`, in `view/tests/typing.rs`, with `j k` mapped to
    the row of `escape` in the typing layer: `j`, `x` types `jx`; `j`, `j`, `k` types `j` and
    leaves the layer.
- [ ] **Step 2:** Run. Expected: fail.
- [ ] **Step 3:** Write `carried.rs`, then the layout and the view's two ends.
- [ ] **Step 4:** Run `cargo test --workspace` and `spellbook check` (no mode's name, no toolkit
  type in `view/src/`). Expected: pass.
- [ ] **Step 5:** Commit.

### Task B4: the window colours on a thread

**Files:**
- Create: `window/src/colouring.rs` (starts with `#![cfg(target_os = "macos")]`)
- Modify: `window/src/start.rs`, `window/src/messages.rs`, `window/src/document_window.rs`
- Test: `window/tests/window.rs`

**Interfaces, produced:** `colour_on_a_thread(colours: Box<dyn Colours>) -> (Sender<ColoursOwed>,
Receiver<Coloured>)`, built as `read_on_a_thread` is. The thread takes all that waits and colours
only the newest owed of each block. The window sends each `Effect::ColourBlock` to it, gives each
answer to the view as `Input::Coloured`, and asks for a paint. `start.rs` builds a second
`GrammarColours` for the thread.

- [ ] **Step 1:** Failing test `a_long_file_is_coloured_after_it_is_shown`: the window's test
  support opens `cases.toml`; the first painted frame has plain runs, and a later one, waited for
  on the answer and not on time, has a coloured run.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide-window`. Expected: fail.
- [ ] **Step 3:** Write the thread and its two ends.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task B5: a key does not read the file

**Files:**
- Create: `src/workspace/internals/domain/disk_stamp.rs`
- Modify: `src/workspace/internals/ports/files.rs`, the two `Files` adapters,
  `src/workspace/internals/domain/open_file.rs`, `src/workspace/queries/file_now.rs`,
  `src/workspace/queries/files_asked.rs`, `src/workspace/main.rs` (`TestDisk`)
- Test: `tests/workspace_edit_text.rs`, `tests/workspace_take_back.rs`

**Interfaces, produced:**

```rust
/// What tells one state of a file on disk from the next without reading it.
pub struct DiskStamp { pub length: u64, pub changed_at_nanos: u128, pub identity: u64 }
trait Files { fn stamp(&self, file: &FilePath) -> Result<Option<DiskStamp>, String>; } // None: no file
impl TestDisk { pub fn reads_of(&self, path: &str) -> usize; }
```

`OpenFile` remembers the stamp taken **before** the read of each look and after each save, so a
write between the two shows at the next look. `files_asked` looks with a new
`look_at_the_disk_for_a_key`: the spelling is checked as today; when the stamp is the one
remembered the file is as held and is not read. Every other caller keeps `look_at_the_disk`. The
in-memory disk gives each write a new stamp, also a write of the same bytes.

- [ ] **Step 1:** Failing tests: `ten_keys_read_the_file_once`; `a_key_after_a_write_on_disk_takes
  it_in` (one `FileChanged` by `disk`, then the key's); `a_save_reads_the_file_whatever_the_stamp`;
  the same first two for `take_back`.
- [ ] **Step 2:** Run. Expected: the first fails with 10 reads.
- [ ] **Step 3:** Add the stamp, the method and the look.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass.
- [ ] **Step 5:** Commit.

### Task B6: measured again

- [ ] **Step 1:** Run the three files of `2026-12-27-window-typing.md` again, alone and with the
  agent, three runs each, and add the table to the file of B1 beside the old numbers.
- [ ] **Step 2:** Say plainly whether `cases.toml` alone is under 2 ms at p50. If it is not, say
  what the profile now shows; do not go on to the larger fix.
- [ ] **Step 3:** Commit. Write the report `docs/reports/<date>-key-cost.md`, with the hand run
  for the maintainer: typing in a long file with the display awake, `j k` among the keys.

---

## Part C: broken files (branch `broken-files`)

### Task C1: a file typed broken is one node

**Files:**
- Modify: `src/workspace/internals/domain/open_file.rs`, `src/workspace/queries/file_now.rs`
  (`settled`), `src/workspace/queries/file_settled.rs`, the doc comments of `nodes`, `read_node`,
  `whole_lines`, `replace_node`, `delete_file`, `insert_node`, `delete_node`
- Test: `tests/workspace_broken.rs` (new), `tests/documents_typing.rs`

**Interfaces, produced:** `OpenFile::as_one_node(&self, tree: Tree) -> SettledFile`: the file at
its text with the one-node tree of a broken parse, recording nothing. `settled` gives it where it
refused `NotParsing`. `look_and_settle` gives it in `now` and keeps `open` as it was, so a refused
command does not end the chain of steps an id is followed through. On such a file an id that is
not the file's own node at this version is refused `NotParsing`, as today. The `settle` command
does not change: it still answers `Settled::NotParsing` and records nothing.

- [ ] **Step 1:** Failing tests, on version A with `(` typed at 1037 (B, `769010e9`):
  - `a_file_typed_broken_has_one_node`: `nodes` gives one line, kind `file`, lines 1 to 38.
  - `it_is_read_whole`: `read_node` of that id gives 1,047 bytes.
  - `it_is_mended_by_replacing_it_whole`: `replace_node` with C's text; then `nodes` gives 118.
  - `it_may_be_replaced_by_text_that_is_still_broken`.
  - `a_letter_typed_since_the_read_refuses_the_replace`: type `x`, then replace with the id read
    before; refused `NodeChanged`, and the text has the `x`.
  - `saved_broken_it_is_still_mended`: `save_file` first, then as the third test.
  - `it_can_be_deleted`: `delete_file` with the file's id.
  - `a_node_inside_it_is_still_refused`: `insert_node` after the id of `at` read in A is
    `NotParsing`; then `)` is typed and the same id is followed, as before this task.
  - In `tests/documents_typing.rs`, `undo_after_an_agent_mended_the_file_is_refused_not_a_panic`
    (Review Focus 5): `undo` answers `changed_since`.
- [ ] **Step 2:** Run. Expected: the first fails with `NotParsing`.
- [ ] **Step 3:** Make the change.
- [ ] **Step 4:** Run `cargo test --workspace`. Expected: pass; tests that pinned `NotParsing`
  for `nodes` and `read_node` are changed to the new answer in this task.
- [ ] **Step 5:** Commit.

### Task C2: the refusal says what to do, and the documents agree

**Files:**
- Modify: `src/tool_server/queries/tool_text.rs:414`, the tools' instructions text if it speaks of
  a broken file, `docs/superpowers/specs/2026-12-25-window-design.md` (5.2 and call 3),
  `CLAUDE.md` ("Five kinds of file have nodes"), `docs/architecture.md`
- Test: `tests/tool_server_messages.rs`

The text, exactly: `{refusal.text()} Somebody may still be typing. Try again shortly; if it stays
broken, read the file as one node (ask nodes for the kind file) and replace it whole.` On a file
typed broken the tool `nodes` says above its one line, exactly: `{refusal.text()} Somebody may still
be typing. Until it parses, the file is one node.`

- [ ] **Step 1:** Failing test `a_node_in_a_broken_file_is_refused_with_the_way_to_mend_it`: the
  text ends with the sentences above.
- [ ] **Step 2:** Run. Expected: fail.
- [ ] **Step 3:** Change the text and the documents.
- [ ] **Step 4:** Run `cargo test --workspace`, `spellbook check`. Expected: pass.
- [ ] **Step 5:** Commit. Write the report `docs/reports/<date>-broken-files.md`.

---

## Known limits, for the reports

- A file made through the core where one went, or renamed to that path: the blocks of the one that
  went stay `lost` until the document is read again. Part 4 decides whether it is the same file.
- `target/` is left out by name. In a repository that builds elsewhere each build has every held file looked
  at, over and over while it lasts.
- Two writes inside one tick of the disk's clock that keep the length are not seen by a key. A
  save and every agent's command still read the file.
