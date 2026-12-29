# Window, part 3, the core's half: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The core takes typed edits, takes them back, settles a file's tree after them, keeps
blocks in step with their text, and pushes what changed to every connection that watches.

**Architecture:** `workspace` gains a command that applies exact edits without parsing
(`edit_text`), one that parses afterwards (`settle`) and one that applies the reverses of typed
edits (`take_back`); every change to an open file is numbered and announced through a new port.
`documents` turns edits in blocks into edits in files, groups them for undo, and follows every
announced change. `protocol` carries the new requests and writes pushes between replies;
`src/main.rs` runs the one thread that joins the three.

**Tech Stack:** Rust 1.90 (the core crate), `serde` JSON lines, `proptest` (already a
dev-dependency). No new dependency.

**Spec:** [the design of part 3](../specs/2026-12-26-window-3-edits-design.md), section 5.1, and
[the window design](../specs/2026-12-25-window-design.md), sections 2, 5.2 to 5.5 and 7. Read both
before a task. Where they disagree the window design wins, but for the two points part 3's 5.1
changes: the reply to `undo` and `redo` carries the edits, and the core gives out group numbers.

## Global Constraints

- The rules of `CLAUDE.md` hold for every task: features first, commands change and queries read,
  no I/O outside adapters, `mod.rs` holds declarations only, the ten rules of "How the code reads".
- Every change to a file's text goes through the `mcp__sorcerer__` tools, and a file is saved
  before `cargo` or `git` reads it. No `sed` on a repository path, not even to read.
- New commands, queries and ports are made with `spellbook new …`; module lines come from
  `spellbook sync`, never typed.
- No Git worktree. Tasks run one after another on the branch `window-3-core`, cut from
  `window-3-design`.
- Tests are at the service level in `tests/`, built with `in_memory()`: no sleeping, no network,
  no shared state. A test that waits for another thread waits on a reply or a push, never on time.
- The core never names the view or the window. `cargo build --workspace` must pass after every
  task: where a public type changes, the view's and the window's use of it is repaired in the same
  task, with no change in what they do.
- The numbers of the design are the tests' numbers: `fixed_clock.rs` version A is 1,046 bytes and
  starts `5613ed51`; B (after `(` at 1037) starts `769010e9` and does not parse; C (after `)` at
  1038) starts `f7dc094e`, 1,048 bytes, 118 nodes; `now` is node 106, hash `76887934` in A and
  `a425fcd3` in C; `at` is node 88.
- A file keeps its last 256 changes and its last 256 typed edits' reverses.
- Every task ends with: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace --no-fail-fast`, `spellbook check`, `spellbook sync --check`,
  then one signed-off commit (`git commit -s`), in a command of its own.
- Plain words, short sentences and American spelling in every comment and document.

## Calls this plan makes, open to overrule

The designs leave these to the builder. They are decided here so that the tasks agree.

1. **A reverse is followed through every way its bytes are known to have come** (task 5). Following
   a reverse through the plain kept bytes of later changes is wrong for the commonest case: type
   `ab`, press backspace, and an agent edits elsewhere in the file. The backspace removed `b`, its
   reverse brought `b` back, and the plain kept bytes no longer know that `b` is the same byte. The
   kernel already reports it (`Applied::brought_back`), and `take_back` uses it.
2. **Blocks follow a change edit by edit, in `documents`' domain**, not through the kernel
   function. One pass then gives the block's new range and the edits inside it, so the two cannot
   disagree. The kernel function is used by `workspace` only.
3. **A block follows every change to its file**, and `block_changed` is sent for each, with no
   edits when the change was outside it: the file's version changed, and the block's next edit
   must name it.
4. **Change numbers count for each open file** (the design). A file closed and opened again
   starts at 1 again; a block forgets the number it had followed when its file is deleted, created
   or renamed through the core. A file that goes and comes back on the disk alone is left to part
   4, with lost blocks.
5. **`next_reply` skips pushes**, and a new `next_message` gives both, so the view works unchanged
   until its own half reads pushes.
6. **A watching connection with more than 10,000 lines waiting is closed.** The design gives each
   connection its own queue and no bound.
7. **A whole-file block stays the whole file**, as part 1 left it.
8. **The edits of one file in one `edit_text` name one version and do not overlap**, or the call
   is refused.

## Review Focus

Each line names where its test lives.

1. **Type, backspace, an agent's edit elsewhere in the file, then undo**: the undo is done and the
   agent's edit stays. (Task 5.)
2. **A disk change taken in by a command that is then refused** is still announced, so a block is
   not left behind for good. (Task 2.)
3. **An edit whose range splits a character, or lies past the end of the text**, is refused as
   `no_such_range` and changes nothing, in a file with `é` and `€`. (Task 3.)
4. **A watching client that never reads** does not hold up a second watcher, an agent or the
   thread that passes events on; past 10,000 lines it is closed. (Task 8.)
5. **Undo when the newest group's edit is no longer among a file's 256**: refused as
   `edit_not_kept`, the group stays, and nothing changes. (Task 7.)

---

### Task 1: The kernel follows a range

**Files:**
- Modify: `src/kernel/kept.rs`, `src/kernel/edit.rs`
- Modify: `benches/kernel/rows.rs`, `docs/measurements/2026-12-23-kernel.md`
- Test: `tests/kernel_kept.rs`, `tests/kernel_properties.rs`

**Interfaces:**
- Produces:
  ```rust
  /// in src/kernel/kept.rs
  pub struct Followed { pub range: Range<usize>, pub touched: bool }
  impl Kept { pub fn follow_range(&self, old: Range<usize>) -> Followed }
  ```
  and `Edit::replaced` and `Edit::inserted` become `pub`.

The rule, on bytes that stayed in place (`Place::Stayed`); a byte a moved edit carried elsewhere
counts as removed:

- A range that holds bytes starts where its first byte that stayed landed, and ends one past
  where its last byte that stayed landed. When none stayed it is the empty range where the next
  byte after it that stayed landed, or the end of the new text.
- It is **touched** when one of its bytes did not stay, or when it is longer than it was (text was
  put strictly inside it). Text put exactly at its start or its end is outside it and does not
  touch it.
- An empty range (a point) lands where `move_position` puts it: after any text put at the same
  point. It is never touched.

- [ ] **Step 1: Write the failing tests** in `tests/kernel_kept.rs`, on the file of 233 bytes with
  81 bytes inserted at 150 that `Kept`'s doc comment uses, and on the same file with bytes 70 to
  150 deleted:

  | After | `follow_range` of | gives |
  |---|---|---|
  | insert at 150 | `152..227` | `233..308`, not touched |
  | insert at 150 | `150..150` | `231..231`, not touched |
  | insert at 150 | `100..150` | `100..150`, not touched |
  | insert at 150 | `150..233` | `231..314`, not touched |
  | insert at 150 | `100..200` | `100..281`, touched |
  | delete 70 to 150 | `100..120` | `70..70`, touched |
  | delete 70 to 150 | `60..160` | `60..80`, touched |
  | delete 70 to 150 | `100..100` | `70..70`, not touched |
  | cut 70 to 150 and paste it at the end (a moved edit) | `70..150` | touched, empty |

  And one property in `tests/kernel_properties.rs`: for any exact change and any range of the old
  text, a range that is not touched has the same bytes in the new text as it had in the old.

- [ ] **Step 2: Run** `cargo test --test kernel_kept follow_range` and see it fail to compile.
- [ ] **Step 3: Write `Kept::follow_range` and `Followed`**, with a doc comment that gives the
  first row of the table as its example.
- [ ] **Step 4: Run** `cargo test --test kernel_kept --test kernel_properties`. Expected: pass.
- [ ] **Step 5: Add the row `follow a range` to `benches/kernel/rows.rs`**, beside `move a
  position`, run `cargo bench -p sorcerer-ide`, set its budget from the first run as the other
  rows' were, and add the row to `docs/measurements/2026-12-23-kernel.md`.
- [ ] **Step 6: Commit** `Kernel: follow a range through kept bytes`.

### Task 2: Changes are numbered and announced

**Files:**
- Create: `src/workspace/internals/domain/changes.rs`
- Create (generator): `spellbook new port --set feature=workspace --set port=announcements`, and
  the adapter `src/workspace/internals/adapters/queued_announcements.rs`
- Modify: `src/workspace/internals/domain/open_file.rs`, `author.rs`, `edited_place.rs`;
  `src/workspace/main.rs`, `src/workspace/mod.rs`; every file of `src/workspace/commands/`;
  `src/workspace/queries/file_now.rs`, `file_after.rs`; `src/main.rs`;
  `view/src/link/socket_core_link.rs`
- Test: `tests/workspace_announcements.rs` (new); the eight test files that name `FileChanged`

**Interfaces:**
- Produces:
  ```rust
  /// src/workspace/internals/domain/changes.rs, re-exported by src/workspace/mod.rs
  pub struct ChangeNumber(u64);            // FIRST is 1; next(); get()
  pub const KEPT_CHANGES: usize = 256;
  pub struct ChangeMade {
      pub number: ChangeNumber,
      pub old: Version,
      pub new: Version,
      pub edits: Vec<Edit>,                // the kernel's, in order
      pub author: Author,
  }
  // Private to the workspace, beside each ChangeMade: its Kept, its brought_back, and (task 5)
  // its reverse when it was typed.

  /// Event::FileChanged gains two fields
  FileChanged { file, old, new, author, number: ChangeNumber, edits: Vec<Edit> }

  /// The port
  pub trait Announcements: Send + Sync { fn announce(&self, events: &[Event]); }

  /// src/workspace/main.rs
  impl Workspace {
      pub fn real(root: PathBuf) -> (Workspace, Announced);
      pub fn in_memory() -> (Workspace, TestDisk);                       // unchanged
      pub fn in_memory_announcing() -> (Workspace, TestDisk, Announced);
  }
  impl Announced {
      pub fn take(&self) -> Vec<Event>;          // what waits now, oldest first; never blocks
      pub fn wait(&self) -> Option<Vec<Event>>;  // blocks until some wait; None once ended and empty
      pub fn end(&self);
  }
  ```
- `OpenFile` gains its changes (`OpenFile::changed` takes the kernel `Change` beside its
  `Applied`, and gives the change the file's next number). A file just opened has none, and its
  first change is number 1. A rename keeps them.

One adapter, `QueuedAnnouncements`, fills the port in both builds: a queue behind a lock and a
condition, which calls nobody. `Announced` is the other end of it.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_announcements.rs`, with
  `Workspace::in_memory_announcing()` over version A:
  - `a_replace_is_announced_with_its_number_and_edits`: one `replace_node` of `now` gives
    `take()` of one `FileChanged` with `number` 1, `old` A, and `edits` that applied to A's text
    give the new text; a second replace has number 2.
  - `events_are_announced_in_the_order_the_changes_were_made`: two threads make 50 replaces each
    in two files; in `take()` each file's numbers run 1 to 50 in order.
  - `each_command_announces_what_it_returns`: for `insert_node`, `delete_node`, `create_file`,
    `delete_file`, `rename_file`, `save_file` and `discard_edits`, `take()` equals the events of
    the reply.
  - `a_disk_change_taken_in_by_a_refused_command_is_announced` (Review Focus 2): rewrite the file
    on the test disk as `AT_RENAMED`, send a `replace_node` with an id of version A's `now`; it is
    refused, and `take()` holds the one `FileChanged` by `Author::Disk`.
  - `a_refused_command_that_took_nothing_in_announces_nothing`.
  - `wait_gives_none_once_ended`: `end()`, then `wait()` is `None`.
- [ ] **Step 2: Run** `cargo test --test workspace_announcements`. Expected: does not compile.
- [ ] **Step 3: Make the port and the adapter**, give `Workspace` the field `announcements`, and
  fill it in the three builders.
- [ ] **Step 4: Number the changes.** `OpenFile` holds them, at most `KEPT_CHANGES`; every place
  that calls `OpenFile::changed` passes its `Change`; `Event::FileChanged` carries the number and
  the edits.
- [ ] **Step 5: Announce.** Each command calls `workspace.announcements.announce` with its events
  as the last thing inside the closure it gives `open.change`, so the command lock is still held.
  A disk change the look took in is announced when the command is then refused.
- [ ] **Step 6: Repair the callers**: `src/main.rs` and `view/src/link/socket_core_link.rs` take
  the pair from `Workspace::real` (the view's link drops the `Announced`); the tests that build a
  `FileChanged` gain the two fields.
- [ ] **Step 7: Run the task's closing commands** (Global Constraints). Expected: all pass.
- [ ] **Step 8: Commit** `Workspace: changes are numbered and announced`.

### Task 3: `edit_text`

**Files:**
- Create (generator): `spellbook new command --set feature=workspace --set command=edit_text`
- Modify: `src/workspace/internals/domain/open_file.rs`, `refusal.rs`;
  `src/protocol/commands/answer.rs` and `src/tool_server/queries/tool_text.rs` (the new refusals'
  reasons and texts)
- Test: `tests/workspace_edit_text.rs` (new)

**Interfaces:**
- Consumes: `Kept::follow_range` (task 1); `ChangeMade`, `ChangeNumber`, `Announcements` (task 2).
- Produces:
  ```rust
  pub struct TextEdit { pub file: FilePath, pub version: HexStart, pub range: Range<usize>, pub text: String }
  pub struct EditTextRequest { pub edits: Vec<TextEdit>, pub author: Author }
  pub struct Edited { pub files: Vec<FileEdited>, pub events: Vec<Event> }
  pub struct FileEdited {
      pub file: FilePath,
      pub number: ChangeNumber,       // of this call's one change to the file
      pub version: Version,           // the file's version now
      pub since: Vec<ChangeMade>,     // every change after the version sent, this one last
  }
  pub fn edit_text(workspace: &Workspace, request: &EditTextRequest) -> Result<Edited, Refusal>;

  /// New refusals, with their reasons on the wire
  Refusal::TextChanged { file }      // "text_changed"
  Refusal::NoSuchRange { file }      // "no_such_range"
  Refusal::EditsOverlap { file }     // "edits_overlap"
  ```
- `OpenFile` gains what is not yet settled: the kept bytes of the typed edits since its tree's
  version, joined with `Kept::then`, and who typed last. `None` means `tree` is the tree of
  `text`. `edit_text` never calls the parser.

What the command does, in order:

1. Takes each file as it is now, after a look at the disk (the first edit opens it).
2. For each file: the version its edits name is the latest of the file's kept versions that the
   hex start fits. None fits, or the edits of the file name two versions: `TextChanged`.
3. Each range is checked in the text of that version's length and followed forward through each
   later change with `follow_range`. A touched range: `TextChanged`. A point is never touched.
   When the version named is the file's now, nothing is followed.
4. A range that splits a character or passes the end of the text: `NoSuchRange`. Two ranges of one
   file that share a byte: `EditsOverlap`. Two points at one place go in the order they were sent.
5. One change for each file, exact, applied with `Kept::of_change`; it gets one number. The file
   keeps its tree and joins the kept bytes to what is not settled.
6. All files are swapped in at once, or none is. The events are announced under the lock.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_edit_text.rs`, over version A:
  - `a_typed_edit_is_applied_though_the_text_no_longer_parses`: `(` at `1037..1037` of A gives
    version `769010e9`, number 1, and `file_text` gives 1,047 bytes, unsaved.
  - `the_second_edit_gives_version_c`: then `)` at `1038..1038` of B gives `f7dc094e`, number 2.
  - `an_edit_measured_in_an_older_version_lands_where_its_bytes_are`: after an agent renames `at`
    (`AT_RENAMED` by `replace_node`), `(` sent at `1037..1037` of version A lands after `time`,
    and `since` holds the agent's change and then this one.
  - `two_authors_at_one_point_are_put_in_order`: `x` at `1037..1037` of A, then `y` at
    `1037..1037` of A: the text reads `timexy`.
  - `a_range_whose_bytes_changed_is_refused`: after an agent replaces `now`, a delete of
    `1033..1037` of A is `TextChanged`, and the text is the agent's.
  - `a_version_never_held_is_refused` as `TextChanged`.
  - `two_files_are_edited_or_neither`: one edit in `fixed_clock.rs` and one in a second file whose
    range is past its end: `NoSuchRange`, and neither file changed or opened unsaved.
  - `a_range_that_splits_a_character_is_refused` (Review Focus 3): in a file holding `é: €`, the
    ranges `1..1`, `0..1` and `0..99` are each `NoSuchRange`.
  - `overlapping_edits_are_refused`; `two_deletes_in_one_file_are_one_change` (ranges `10..12` and
    `20..22` of one version give one number and both gone).
  - `the_edit_is_announced`: `take()` is one `FileChanged` with the number and one exact edit.
  - `a_typed_edit_never_parses`: build the workspace over a parser double that counts calls, or,
    if the feature has no way to swap the parser, assert through a file of a kind with no grammar
    that the reply is the same. (The count is the better test; add `in_memory_with_parser` to
    `src/workspace/main.rs` only if it is small.)
- [ ] **Step 2: Run** `cargo test --test workspace_edit_text`. Expected: does not compile.
- [ ] **Step 3: Make the command with the generator and fill its holes**, as the six steps above.
  The top function reads as those steps.
- [ ] **Step 4: Give the three refusals their text and reasons.** `TextChanged`: "the text of
  {file} changed where this edit was made: read it again."; `NoSuchRange`: "{file} has no such
  range of bytes."; `EditsOverlap`: "two edits of {file} share a byte.".
- [ ] **Step 5: Run the task's closing commands.** Expected: all pass. The node commands and
  queries on a file with typed edits are task 4's; until then no test types and then reads nodes.
- [ ] **Step 6: Commit** `Workspace: edit_text, a typed edit that does not parse`.

### Task 4: `settle`, and nodes while the text is not settled

**Files:**
- Create (generator): `spellbook new command --set feature=workspace --set command=settle`
- Modify: `src/workspace/queries/file_now.rs`, `nodes.rs`, `read_node.rs`, `whole_lines.rs`;
  `src/workspace/commands/replace_node.rs`, `insert_node.rs`, `delete_node.rs`, `delete_file.rs`,
  `discard_edits.rs`, `rename_file.rs`; `refusal.rs`; `src/protocol/commands/answer.rs`;
  `src/tool_server/queries/tool_text.rs`
- Test: `tests/workspace_settle.rs` (new)

**Interfaces:**
- Consumes: the unsettled state of `OpenFile` (task 3).
- Produces:
  ```rust
  pub enum Settled { Recorded, NothingToSettle, NotParsing, TextMovedOn }
  pub fn settle(workspace: &Workspace, file: &FilePath) -> Result<Settled, Refusal>;
  Refusal::NotParsing { file: FilePath, author: Author }   // "not_parsing"
  ```

The rules:

- **`settle`** reads the file as held, parses its text outside the command lock, then takes the
  lock and records one step from the tree's version to the text's, over the joined kept bytes, by
  the author who typed last. It records nothing when the text does not parse (`NotParsing`), or
  when the text is no longer the version it parsed (`TextMovedOn`).
- **A query that needs nodes** (`nodes`, `read_node`, `whole_lines`) and finds typed edits not
  settled parses its own copy, carries ids over the joined kept bytes for its answer, and keeps
  nothing.
- **A command that names a node** (`replace_node`, `insert_node`, `delete_node`, `delete_file`)
  settles first, inside its lock, and keeps the settled file even when it then refuses.
- Either is refused as `NotParsing`, with who typed last, when the file's tree is clean and its
  text does not parse. A file whose tree was never clean is one node, as today.
- `file_text`, `unsaved_files`, `save_file` and `edit_text` use the file as held and never parse.
- A change that is not typed and meets typed edits that cannot be settled (the disk's text taken
  in, `discard_edits`, a rename to another language) starts the steps again at its new tree, as a
  broken version ends the chain today.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_settle.rs`. The first is the example
  of the window design's section 2:
  - `the_example_of_the_design`: read `now` and `at` in A (`106@5613ed51.76887934`, node 88).
    Type `(`: `nodes` and `replace_node` of `at` are refused as `NotParsing` with `Author::Person`.
    Type `)`: `settle` gives `Recorded`; `nodes` gives 118 nodes; `replace_node` with A's id of
    `now` is `NodeChanged`, and the node it names now is 106 with hash `a425fcd3`; `replace_node`
    with A's id of `at` is done.
  - `b_is_never_recorded`: after both keys and one `settle`, an id read in B's one-node tree does
    not exist to be asked; an id of A's `at` is followed in one step (assert through `read_node`).
  - `settle_while_broken_records_nothing`: after `(`, `settle` is `NotParsing`, and after `)` and
    `settle`, A's id of `at` is still let through.
  - `settle_with_nothing_typed` is `NothingToSettle`.
  - `a_query_before_settle_answers_and_keeps_nothing`: type `(` and `)` with no `settle`; `nodes`
    gives 118 nodes; `read_node` of an id it gave answers; type `x` at 0 and delete it again; the
    same id is refused with `ReadAgain` until a `settle`, by the design's rule.
  - `a_command_settles_first`: type `(` and `)` with no `settle`, then `replace_node` of `at` with
    A's id is done, and its step is the agent's alone (A's id of `now` is `NodeChanged`).
  - `a_file_that_never_parsed_is_one_node`: a `.rs` file of `fn (` typed into still answers
    `nodes` with one node.
  - `discarding_broken_typed_text_gives_the_disks_text_back`: after `(`, `discard_edits` is done
    and `nodes` gives 116 nodes.
  - `a_save_does_not_ask_for_a_parse`: after `(`, `save_file` writes the 1,047 bytes.
- [ ] **Step 2: Run** `cargo test --test workspace_settle`. Expected: fails.
- [ ] **Step 3: Write `settle`**, and the one place that gives a file settled or says why not; the
  three queries and four commands take their file from it.
- [ ] **Step 4: Give `NotParsing` its texts.** For a person: "{file} does not parse as it stands;
  {author} changed it last.". In `tool_text.rs`, for an agent: the same, and "Try again shortly.".
- [ ] **Step 5: Run the task's closing commands.** Expected: all pass.
- [ ] **Step 6: Commit** `Workspace: settle, and not_parsing while a file is broken`.

### Task 5: `take_back`

**Files:**
- Create (generator): `spellbook new command --set feature=workspace --set command=take_back`
- Create: `src/workspace/internals/domain/ways.rs`
- Modify: `src/workspace/internals/domain/changes.rs`, `open_file.rs`, `refusal.rs`;
  `src/workspace/commands/edit_text.rs`; `answer.rs`, `tool_text.rs` (reasons and texts)
- Test: `tests/workspace_take_back.rs` (new), `tests/workspace_properties.rs` (new)

**Interfaces:**
- Consumes: `edit_text`, the changes of a file with their `Kept` and `brought_back` (tasks 2, 3).
- Produces:
  ```rust
  pub struct TypedEdit { pub file: FilePath, pub number: ChangeNumber }
  pub struct TakeBackRequest { pub edits: Vec<TypedEdit>, pub author: Author }
  pub struct TakenBack {
      /// One for each edit asked for, in the order they were taken back (newest first):
      /// the edit, and the typed edit that took it back. Taking `by` back is the redo.
      pub made: Vec<Reversal>,
      /// The changes made, in the order they were made.
      pub changes: Vec<(FilePath, ChangeMade)>,
      pub events: Vec<Event>,
  }
  pub struct Reversal { pub taken_back: TypedEdit, pub by: TypedEdit }
  pub fn take_back(workspace: &Workspace, request: &TakeBackRequest) -> Result<TakenBack, Refusal>;

  Refusal::ChangedSince { file: FilePath, author: Author }   // "changed_since"
  Refusal::EditNotKept { file: FilePath }                    // "edit_not_kept"
  ```
- Every typed edit (`edit_text`, and each reversal) keeps its reverse with its change:
  `change.reverse(&text_before)`, a kernel `Change` measured in the version the edit gave. A
  change that was not typed has none, and naming it is `EditNotKept`, as is a number the file no
  longer keeps.

How one edit is taken back. The edits of the request are sorted newest first within each file;
each is taken back in the file as the ones before it left it.

1. **The file's version is the one the edit gave** (nothing came after, or everything after has
   been taken back): the reverse is applied as recorded.
2. **Otherwise each edit of the reverse is followed** to the text now, through every way its
   bytes are known to have come (`ways.rs`). For the changes `c1 … cm` after the edit:
   - the ways after `c1` are `c1`'s kept bytes, and each of its `brought_back` that starts at the
     version the edit gave;
   - the ways after `ci` are each way after `c(i-1)` joined with `ci`'s kept bytes
     (`Kept::then`), and, for each `brought_back` of `ci` that starts at the version some earlier
     `cq` gave (the latest such), each way after `cq` joined with it;
   - a byte is **still there** when a run of some way holds it, and it is where that run puts it.
3. A range the reverse removes is **untouched** when every byte of it is still there and they lie
   side by side in the text now. A point where the reverse brings bytes back is untouched when the
   byte before it and the byte at it, where the text has them, are still there and side by side.
4. One touched edit refuses the whole request as `ChangedSince`, naming the author of the latest
   of `c1 … cm` at which that edit went from untouched to touched.
5. The followed reverse is applied as one typed change: it gets a number, a reverse of its own,
   joins what is not settled, and is announced. All of the request is done, in every file, or none.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_take_back.rs`, over version A:
  - `u_gives_version_a_again`: type `(` then `)` (numbers 1 and 2); `take_back` of both gives
    version `5613ed51`, two reversals numbered 3 and 4; after `settle`, `read_node` of
    `106@5613ed51.76887934` answers with `now`'s text.
  - `redo_is_taking_back_the_taking_back`: then `take_back` of 3 and 4 gives `f7dc094e`.
  - `a_delete_is_brought_back`: delete `1033..1037` (`time`), take it back: version A.
  - `typed_text_that_was_then_shortened_is_taken_back_whole`: type `ab` at 1037 (1), delete the
    `b` (2); `take_back` of both gives version A.
  - `an_agents_edit_elsewhere_stays` (Review Focus 1): type `ab` at 1037 (1), delete the `b` (2),
    then `replace_node` renames `at` near the top of the file; `take_back` of 1 and 2 is done,
    the text is `AT_RENAMED`'s, and nothing else changed.
  - `an_edit_in_the_way_refuses_and_names_its_author`: type `()` at 1037 as one edit; session 1
    types `x` between the brackets with `edit_text`; `take_back` is
    `ChangedSince { author: Author::Session(1) }` and the text still holds `(x)`.
  - `text_put_where_bytes_were_taken_out_refuses`: delete `time`; session 1 types `x` at that
    point; `take_back` is `ChangedSince`.
  - `text_beside_typed_text_does_not_refuse`: type `(` at 1037; session 1 types `;` right after
    it; `take_back` removes the `(` and leaves the `;`.
  - `two_files_are_taken_back_or_neither`: one edit in each of two files, then session 1 types
    inside the second file's typed text: `ChangedSince`, and the first file is as it was.
  - `a_change_that_was_not_typed_cannot_be_taken_back`: the number of a `replace_node`'s change is
    `EditNotKept`.
  - `the_257th_newest_edit_is_not_kept`: 257 typed edits, `take_back` of number 1: `EditNotKept`.
  - `taking_back_is_announced_as_typed_changes`.
- [ ] **Step 2: Write the failing property** in `tests/workspace_properties.rs`: for a file of 20
  short lines, a random list of up to 12 typed edits by a person inside lines 10 to 20 (inserts
  and deletes) mixed with up to 4 typed edits by session 1 inside lines 1 to 5, `take_back` of
  all the person's edits is done, and the text is what session 1's edits alone give.
- [ ] **Step 3: Run** `cargo test --test workspace_take_back --test workspace_properties`.
  Expected: does not compile.
- [ ] **Step 4: Keep each typed edit's reverse** in `edit_text`.
- [ ] **Step 5: Write `ways.rs`**: the ways from one version to the text now, and the landing of a
  range and of a point in them. Its doc comment carries the `ab`, backspace, agent example with
  its real offsets.
- [ ] **Step 6: Make `take_back` with the generator and fill it**, as the five steps above.
- [ ] **Step 7: Give the refusals their text.** `ChangedSince`: "{file} was changed by {author}
  where this edit was made, so it cannot be taken back."; `EditNotKept`: "that edit of {file} is
  too old to take back.".
- [ ] **Step 8: Run the task's closing commands.** Expected: all pass.
- [ ] **Step 9: Commit** `Workspace: take_back, the reverse of typed edits`.

### Task 6: Blocks follow their text

**Files:**
- Create (generator): `spellbook new command --set feature=documents --set
  command=follow_changes`
- Modify: `src/documents/internals/domain/block.rs`, `document.rs`; `src/documents/mod.rs`
- Test: `tests/documents_following.rs` (new); `tests/documents.rs` (one test changes)

**Interfaces:**
- Consumes: `Event::FileChanged { number, edits, .. }`, `Announced::take` (task 2);
  `Edit::replaced`, `Edit::inserted` (task 1).
- Produces:
  ```rust
  pub struct BlockEdit { pub range: Range<usize>, pub text: String }  // in the block's text, as
                                                                     // the edits before it left it
  pub struct BlockChange {
      pub block: BlockNumber,
      pub number: ChangeNumber,
      pub old: Version,
      pub new: Version,
      pub author: Author,
      pub edits: Vec<BlockEdit>,
      pub lines: (usize, usize),      // the block's lines after the change
  }
  pub enum DocumentEvent {
      BlockChanged { document: DocumentName, change: BlockChange },
      FileSaved { document: DocumentName, file: FilePath, version: Version, author: Author },
  }
  pub fn follow_changes(documents: &Documents, events: &[Event]) -> Vec<DocumentEvent>;

  /// The domain function tasks 6 and 7 share
  impl Block {
      /// `own` says the change is this document's typed edit in this block: text put exactly at
      /// the block's first or last byte is then inside it. Otherwise it is outside.
      pub fn through(&self, change: &ChangeMade, own: bool) -> (Block, BlockChange);
  }
  ```
- A block keeps: its range of bytes and the version it is measured in, its label, the number of
  the last change it followed, and the ranges it had in its last 256 versions (task 7 turns an
  edit measured in an older version into bytes of the file with them). Its lines are worked out
  from the file's text when it is read.

The rules of `through`, edit by edit, each edit's range measured in the text the edits before it
left:

- An edit wholly before the block moves it. One wholly after leaves it.
- An edit inside the block is one `BlockEdit`, and the block grows or shrinks by it.
- An edit that covers part of the block and part of its outside removes the part inside; its text
  is outside.
- An insert exactly at the block's first or last byte is inside when `own`, and outside otherwise.
- A block left with no bytes is an empty block: it keeps its place and its label.
- A whole-file block is bytes 0 to the new length, and every edit is inside it.

The rules of `follow_changes`, under the documents' lock:

- `FileChanged`: each block of the file whose followed number is below the event's, and whose
  version is the event's `old`, goes `through` it with `own` false and gives one `BlockChanged`.
  A block that has passed the number is skipped. A block at another version is left behind.
- `FileSaved`: one `FileSaved` for each document with a block of the file.
- `FileDeleted`, `FileCreated`, `FileRenamed` of a block's file: the block forgets the number it
  followed. Nothing is given; lost blocks are part 4's.

- [ ] **Step 1: Write the failing tests** in `tests/documents_following.rs`, with
  `Workspace::in_memory_announcing()`; a helper `follow(&documents, &announced)` calls
  `follow_changes` with `announced.take()`:
  - `a_whole_file_block_follows_two_keys`: `(` and `)` by `edit_text`; after `follow`, the block
    is bytes 0 to 1,048 at `f7dc094e`, and the two `BlockChanged` hold the edits `1037..1037 "("`
    and `1038..1038 ")"`.
  - `a_block_of_now_follows_a_change_above_it`: with a block of `now` (bytes 986 to 1,044, lines
    35 to 37), an agent's `replace_node` renames `at`; after `follow` the block is shown, not
    behind, its text is still `now`'s, and its `BlockChanged` has no edits and the new version.
  - `an_agents_function_below_now_is_outside_the_block`: `insert_node` after `now` leaves the
    block's text as it was.
  - `an_agents_edit_inside_now_is_in_its_block`: `replace_node` of `now` gives edits whose ranges
    are measured from the block's first byte, and applying them to the block's old text gives its
    new text.
  - `an_outside_change_is_followed`: the disk's text taken in (rename `at` on the test disk, then
    any query) moves the block of `now`.
  - `a_save_is_passed_on` as `FileSaved`, and the block is no longer unsaved.
  - `a_change_already_passed_is_skipped`: `follow` twice with the same events gives nothing the
    second time.
  - `edits_applied_to_the_old_text_give_the_new_text`: a property over random typed edits in a
    file with a block of its middle lines: for every `BlockChanged`, the edits applied in order to
    the block's text before give the block's text after.
- [ ] **Step 2: Change** `after_a_change_the_whole_file_is_shown_and_a_function_is_behind` in
  `tests/documents.rs`: the function is behind until the change is followed, and shown after.
- [ ] **Step 3: Run** `cargo test --test documents_following --test documents`. Expected: fails.
- [ ] **Step 4: Write `Block::through`**, then `follow_changes` with the generator.
- [ ] **Step 5: Run the task's closing commands.** Expected: all pass.
- [ ] **Step 6: Commit** `Documents: blocks follow their text`.

### Task 7: `type_in_blocks`, `undo`, `redo`, `save_document`

**Files:**
- Create (generator): four `spellbook new command --set feature=documents --set command=…`
- Create: `src/documents/internals/domain/groups.rs`
- Modify: `src/documents/internals/domain/document.rs`, `refusal.rs`; `src/documents/mod.rs`
- Test: `tests/documents_typing.rs` (new)

**Interfaces:**
- Consumes: `edit_text` (task 3), `take_back` (task 5), `save_file`, `Block::through` (task 6).
- Produces:
  ```rust
  pub struct GroupNumber(pub u64);                       // 1 is a document's first
  pub enum InGroup { New, Numbered(GroupNumber) }
  pub struct BlockTextEdit { pub block: BlockNumber, pub version: HexStart, pub range: Range<usize>, pub text: String }
  pub struct TypeInBlocksRequest { pub document: DocumentName, pub edits: Vec<BlockTextEdit>, pub group: InGroup, pub author: Author }
  pub struct Typed {
      pub group: GroupNumber,
      pub made: Vec<(BlockNumber, ChangeNumber)>,        // this call's change, for each block edited
      pub changes: Vec<BlockChange>,                     // every change followed, in order
  }
  pub fn type_in_blocks(documents: &Documents, request: &TypeInBlocksRequest) -> Result<Typed, DocumentsRefusal>;

  pub struct Undone { pub group: GroupNumber, pub changes: Vec<BlockChange> }
  pub fn undo(documents: &Documents, document: &DocumentName, author: Author) -> Result<Undone, DocumentsRefusal>;
  pub fn redo(documents: &Documents, document: &DocumentName, author: Author) -> Result<Undone, DocumentsRefusal>;

  pub struct SavedFile { pub file: FilePath, pub outcome: Result<Version, Refusal> }
  pub fn save_document(documents: &Documents, document: &DocumentName, author: Author) -> Result<Vec<SavedFile>, DocumentsRefusal>;

  /// New refusals, with their reasons on the wire
  DocumentsRefusal::NoSuchBlock { block }        // "no_such_block"
  DocumentsRefusal::BlockNotShown { block }      // "block_not_shown": lost, behind or unreadable
  DocumentsRefusal::OutsideTheBlock { block }    // "outside_the_block"
  DocumentsRefusal::GroupClosed { group }        // "group_closed"
  DocumentsRefusal::NothingToUndo                // "nothing_to_undo"
  DocumentsRefusal::NothingToRedo                // "nothing_to_redo"
  ```

The rules:

- **`type_in_blocks`** holds the documents' lock from start to end. Each edit's range is in its
  block's text at the version it names; the block's range in that version (the file's now, or one
  of the 256 it keeps) makes it a range of the file. A version the block does not keep is
  `Workspace(TextChanged)`. A range past the block's text is `OutsideTheBlock`. It is one call of
  `edit_text`. Then every block of each file edited goes `through` each change of the reply's
  `since` that it has not passed, with `own` true for this call's change in a block an edit named.
- **Groups** (`groups.rs`): a document keeps the groups made, oldest first, and the groups taken
  back. A group is its number and its typed edits, each a block, a file and a change number.
  `InGroup::New` makes the next number. `InGroup::Numbered(n)` must be the newest group made, or
  it is `GroupClosed`. Any `type_in_blocks` forgets the groups taken back. A document keeps its
  newest 1,024 groups.
- **`undo`** takes the newest group made, as one `take_back`, and follows the blocks through its
  changes with `own` true in the group's blocks. The group moves to those taken back, holding the
  reversals. A refusal leaves everything as it was. No group made: `NothingToUndo`.
- **`redo`** is the same on the newest group taken back, which moves to those made.
- **`save_document`**: `save_file` for each file of a block that is unsaved, each on its own; one
  refusal does not stop the others. It follows nothing: the save is announced.

- [ ] **Step 1: Write the failing tests** in `tests/documents_typing.rs`, over version A with a
  whole-file block unless said:
  - `two_keys_are_one_group`: `(` at `1037..1037` with `InGroup::New` gives group 1; `)` at
    `1038..1038` of B with `Numbered(1)`; `document_text` is version C. `undo` gives group 1 and
    two changes, and the document is version A, not unsaved. `redo` gives C again.
  - `undo_with_nothing_typed` is `NothingToUndo`; `redo` after a new edit is `NothingToRedo`.
  - `an_older_group_is_closed`: typing with `Numbered(1)` after group 2 was made is `GroupClosed`.
  - `an_edit_in_a_block_of_now_is_measured_from_the_blocks_start`: with a block of `now`, `(` at
    `51..51` of the block lands at byte 1037 of the file.
  - `text_typed_at_a_blocks_last_byte_belongs_to_it`: typing at `58..58` of the block of `now`
    makes its text one byte longer.
  - `an_agents_edit_between_the_read_and_the_key_is_in_the_reply`: an agent renames `at` and
    nothing is followed; `(` typed at version A's `1037..1037` gives `changes` of the agent's
    change and then the person's, and `made` names the second.
  - `a_selection_across_two_blocks_is_one_edit_for_each`: blocks of `at` and `now`, one request
    with a delete in each: both are done; with the second range past its block, neither is.
  - `a_block_emptied_is_refilled_by_undo`: a block of one line (the `}` on line 38, bytes 1,044
    to 1,046), all of it deleted: the block is empty, shown, and keeps its label; `undo` gives its
    text back inside it.
  - `an_undo_across_two_files_that_one_refuses_changes_neither`: one group with an edit in each
    of two files; session 1 types inside the second file's typed text; `undo` is
    `Workspace(ChangedSince)`, both files are as they were, and a second `undo` is refused the
    same way.
  - `an_edit_too_old_to_take_back_leaves_its_group` (Review Focus 5): group 1 is one typed edit;
    then 256 typed edits by session 1 through `edit_text` elsewhere in the file; `undo` is
    `Workspace(EditNotKept)` and the text is unchanged.
  - `two_windows_share_the_groups`: two callers type one group each; `undo` twice takes back the
    second and then the first.
  - `save_document_saves_each_unsaved_file`: two files typed in, one made a folder's name on the
    test disk so its save is refused: one `Ok` with the version, one `Err`, and the first is on
    the test disk.
  - `a_lost_block_cannot_be_typed_in`: `BlockNotShown`.
  - `follow_changes_skips_what_type_in_blocks_followed`: after a typed edit, `follow` gives no
    `BlockChanged`.
- [ ] **Step 2: Run** `cargo test --test documents_typing`. Expected: does not compile.
- [ ] **Step 3: Write `groups.rs`**, then the four commands with the generator.
- [ ] **Step 4: Give the six refusals their text**, in the manner of the five there are.
- [ ] **Step 5: Run the task's closing commands.** Expected: all pass.
- [ ] **Step 6: Commit** `Documents: type_in_blocks, undo, redo and save_document`.

### Task 8: The new messages, and pushes

**Files:**
- Create (generator): `spellbook new command --set feature=protocol --set command=push`, and
  `--set command=next_message`
- Modify: `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`, `next_reply.rs`;
  `src/protocol/internals/ports/link.rs`; both adapters; `src/cli/queries/reply_text.rs`;
  `view/src/copy.rs`, `view/src/opening.rs` (only if a match no longer covers `Answer`)
- Test: `tests/protocol_documents.rs`, `tests/protocol_pushes.rs` (new),
  `tests/protocol_unix_socket.rs`, `tests/cli_replies.rs`

**Interfaces:**
- Consumes: the commands of task 7, `DocumentEvent` (task 6).
- Produces, in `messages.rs` (all `snake_case` on the wire):
  ```rust
  Request::TypeInBlocks { document: String, edits: Vec<WireBlockEdit>, group: Option<u64> }  // None: a new group
  Request::Undo { document: String }
  Request::Redo { document: String }
  Request::SaveDocument { document: String }

  pub struct WireBlockEdit { pub block: u64, pub version: String, pub range: (usize, usize), pub text: String }
  pub struct WireEdit { pub range: (usize, usize), pub text: String }
  pub struct WireBlockChange { pub block: u64, pub number: u64, pub old: String, pub new: String,
                               pub author: String, pub edits: Vec<WireEdit>, pub lines: (usize, usize) }
  pub struct WireMade { pub block: u64, pub number: u64 }
  pub struct WireSavedFile { pub file: String, pub version: Option<String>, pub refusal: Option<WireRefusal> }

  Answer::Typed { group: u64, made: Vec<WireMade>, changes: Vec<WireBlockChange> }
  Answer::Undone { group: u64, changes: Vec<WireBlockChange> }
  Answer::Redone { group: u64, changes: Vec<WireBlockChange> }
  Answer::DocumentSaved { files: Vec<WireSavedFile> }

  #[serde(tag = "push", rename_all = "snake_case")]
  pub enum Push {
      BlockChanged { document: String, change: WireBlockChange },
      FileSaved { document: String, file: String, version: String, author: String },
  }
  #[serde(untagged)]
  pub enum Message { Push(Push), Reply(Reply) }
  ```
  A version is written as `WireBlock::version` is. The window's requests are made by
  `Author::Person`.
- Produces, as commands and on the port:
  ```rust
  pub fn push(protocol: &Protocol, events: Vec<DocumentEvent>);
  pub fn next_message(watched: &Watched, until: Option<Instant>) -> Result<Option<Message>, LinkError>;
  // next_reply keeps its signature: it gives the next reply and drops the pushes before it.

  trait Link     { fn push(&self, push: &Push); /* to every open connection that watches its document */ }
  trait Watching { fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError>; }
  ```

The rules of a watching connection, for both adapters:

- Each has its own queue of lines. `Link::push` puts a line on the queue of every connection that
  watches the push's document and returns; it never writes to a client itself.
- While a connection's request is being answered, pushes for it wait, and are queued after the
  reply. So the reply to a window's own edit is written before any push that the edit caused, and
  pushes keep their order.
- A queue that passes 10,000 lines closes its connection.
- A connection that did not send `watch` gets no push and is closed after its one reply, as now.

- [ ] **Step 1: Write the failing tests.**
  In `tests/protocol_documents.rs`: each new request against the in-memory link, with the JSON of
  one `type_in_blocks` request and its reply written out in full in the test (`(` at 1037 of
  version A in block 1, a new group), `undo`, `redo`, `save_document`, and the reason of each new
  refusal of tasks 3 to 7.
  In `tests/protocol_pushes.rs`, serving in memory, with a helper that plays `src/main.rs`'s
  thread by hand (`push(&protocol, follow_changes(&documents, &announced.take()))`):
  - `two_watchers_see_each_others_edits_in_order`: each types one edit; each gets its own reply
    and then the other's `block_changed`, and the numbers rise.
  - `a_reply_comes_before_the_push_its_edit_caused`: a second thread plays the helper in a loop
    while one watcher types 200 edits, one after another; for every edit the watcher reads its
    reply before the `block_changed` of the same number. Run again over the socket link.
  - `an_agents_change_reaches_a_watcher`: a one-shot `ReplaceNode` gives the watcher one
    `block_changed` by `session 1` or `person`, as the request's author is.
  - `a_save_reaches_a_watcher` as `file_saved`.
  - `a_watcher_of_another_document_gets_nothing`; `a_one_shot_connection_gets_no_push`.
  - `next_reply_skips_pushes`: with two pushes waiting and then a reply, `next_reply` gives the
    reply, and `next_message` would have given the three in order.
  - `a_watcher_that_never_reads_is_closed_and_holds_up_nobody` (Review Focus 4): 10,001 pushes
    with one watcher not reading and one reading: the reader gets all of them, and the other's
    next read is `NoCore`.
  In `tests/protocol_unix_socket.rs`: `a_push_crosses_the_socket` (one edit by one watcher, read
  as a push by another), and `a_slow_reader_does_not_block_a_push` (a watcher that does not read
  while 2,000 pushes of 1 KiB each are made: `push` returns each time, and a second watcher reads
  all 2,000).
  In `tests/cli_replies.rs`: the text of each new answer.
- [ ] **Step 2: Run** the four test files. Expected: do not compile.
- [ ] **Step 3: Add the messages and the arms of `answer`**, with the wire forms of the new
  refusals.
- [ ] **Step 4: Add `Link::push` and change `Watching::next`**; make `push` and `next_message`
  with the generator; `next_reply` loops over `next` until a reply or the deadline.
- [ ] **Step 5: The in-memory link**: a push is a call on the line, so the serving loop takes it
  between two requests.
- [ ] **Step 6: The socket link**: a registry of watching connections shared by the link and its
  listener, a queue and a writing thread for each, and the hold while a request is answered.
- [ ] **Step 7: `reply_text`** for the four answers: "typed, in group 1", "undone: group 1",
  "redone: group 1", and for a save one line a file, `saved <file>` or `<file>: <refusal text>`.
- [ ] **Step 8: Run the task's closing commands.** Expected: all pass, the view's and the window's
  tests included.
- [ ] **Step 9: Commit** `Protocol: typed edits, undo, save, and pushes between replies`.

### Task 9: `src/main.rs` passes events on

**Files:**
- Modify: `src/main.rs`
- Test: `tests/program.rs`

**Interfaces:**
- Consumes: `Announced::wait`, `Announced::end` (task 2); `settle` (task 4); `follow_changes`
  (task 6); `push` (task 8).

The thread, started in `listen_and_serve` beside the agents' thread:

1. waits for the next events; ends when `wait` gives `None`;
2. calls `follow_changes` and hands what it gives to `push`;
3. calls `settle` for each file a `FileChanged` among them names, once each.

A guard like `StopsAgentsWhenDropped` calls `Announced::end` when the core serves no more
requests, a panic included, so the scope can end. `WaysIn` holds the documents and the
`Announced`; a client's `WaysIn` never waits on it.

- [ ] **Step 1: Write the failing tests** in `tests/program.rs`, against the built program and a
  repository in a temporary folder, as the tests there are:
  - `an_agents_replace_appears_on_a_watching_connection`: `serve`; a watching connection adds the
    whole file; `sorcerer-ide replace …` from the command line; the watcher's next message is a
    `block_changed` whose edits give the new text.
  - `a_file_is_settled_after_it_is_typed_in`: the watcher types `(` and `)`; it then reads
    messages until the push of its second edit has come, sends `document_text`, and
    `sorcerer-ide nodes …` answers with 118 nodes. (If the settle can still be running then, the
    query answers all the same: a query parses its own copy. The test holds either way and never
    sleeps.)
  - `stop_ends_the_core_with_a_watcher_connected`: the program exits with 0.
- [ ] **Step 2: Run** `cargo test --test program`. Expected: the first fails with no push.
- [ ] **Step 3: Write the thread and its guard.** The loop's body is three calls whose names say
  the three steps.
- [ ] **Step 4: Run the task's closing commands.** Expected: all pass.
- [ ] **Step 5: Commit** `The core passes events on: follow, push, settle`.

### Task 10: The measurement, the documents, the report

**Files:**
- Create: `benches/type_in_blocks.rs` (a second `[[bench]]`, `harness = false`), and
  `docs/measurements/2026-12-27-typed-edit.md`
- Modify: `Cargo.toml`, `docs/architecture.md`, `CLAUDE.md`, `.sorcerer/scry.toml`,
  `.sorcerer/spellbook/rules.toml`, `CONTRIBUTING.md` (if it lists the commands)
- Create: `docs/reports/2026-12-27-window-3-core.md`

- [ ] **Step 1: Write the bench**: a core serving on a Unix socket in a temporary folder, one
  watching connection, 2,000 `type_in_blocks` of one character each at the end of line 36 of
  `fixed_clock.rs`, and the same on the largest `.rs` file of `src/`. It reports the median, the
  99th percentile and the worst time from the request written to the reply read, and the same for
  `edit_text` called directly. It fails over its budget unless `SORCERER_BENCH_REPORT_ONLY` is
  set, as the kernel's does.
- [ ] **Step 2: Run** `cargo bench -p sorcerer-ide --bench type_in_blocks`, set the budgets from
  the first run, and write the numbers, the machine and the date to the measurements file. If the
  look at the disk on every key is more than a tenth of the median, say so there: it is the first
  thing to take off the path.
- [ ] **Step 3: Bring the four rule files into step**: the port `Announcements`, `settle` as the
  command that parses, the order of the two locks (`documents`, then `workspace`), pushes on a
  watching connection, and the thread in `src/main.rs`. Note in the report what `spellbook check`
  cannot yet check of these.
- [ ] **Step 4: Write the report**, as part 2's is: what was built, what differs from the two
  designs (the calls at the top of this plan, and any made while building), what is left for the
  view's half (it must read pushes with `next_message`; its in-process core needs the three steps
  of task 9's thread), and the known limits (ids after an undo that does not return to a known
  version; a file that goes and comes back on the disk under a block).
- [ ] **Step 5: Run the task's closing commands, and `cargo bench -p sorcerer-ide`.** Expected:
  all pass.
- [ ] **Step 6: Commit** `Window, part 3, the core's half: measurement and report`.

---

## After the last task

A whole-branch review on the most capable model, since undo and the text of files are at stake;
then a pull request from `window-3-core`, merged on the three checks that are not the macOS job.
The view's half is planned in a fresh session, from the report.
