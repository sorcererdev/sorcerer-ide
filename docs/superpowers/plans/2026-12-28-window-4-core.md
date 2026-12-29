# Part 4 of the window, the core: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the core, a block is a node: it is divided, lost and found again by itself, blocks can
be listed, added and removed, and the documents outlive a restart.

**Architecture:** `workspace` tells when a file has new nodes (`FileSettled`) and answers where the
nodes of some blocks are now (`nodes_found`). `documents` follows bytes as today and, whenever a
file's nodes are new, runs one step for all its blocks: find again. What the documents have to tell
waits in one line, in the order it happened. A store behind a port keeps the documents.

**Tech Stack:** Rust 1.90. One new dependency, `ignore`, in the core.

**Spec:** [the design](../specs/2026-12-28-window-4-pieces-design.md), sections 5.1 to 5.5, with the
tests of section 6 that need no view. Read it before a task. Section 5.6 has a plan of its own, on
the merged core.

## Global Constraints

- The rules of `CLAUDE.md` hold for every task. Every change to a file's text goes through the
  `mcp__sorcerer__` tools, saved before `cargo` or `git`. No `sed` on a repository path.
- New commands, queries and ports are made with `spellbook new …`; module lines come from
  `spellbook sync`.
- No Git worktree. Tasks run one after another on the branch `pieces-core`, cut from `main` once
  the design and this plan are merged. Commits are signed off.
- After every task `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast` and `spellbook check` pass. Where a public type changes,
  every use of it, also in `view/`, `window/` and `benches/`, is repaired in the same task.
- Tests are at the service level, with `in_memory()`: no sleeping, no network, no order. A test of
  the real disk uses a temporary folder.
- `documents`' lock is taken before `workspace`'s, never after. No file is read, written or parsed
  while the documents' lock is held, but for what `add_block`, a key and an undo do today.
- An agent's ten tools and their texts do not change.
- The example is version A of `src/platform/adapters/fixed_clock.rs`: 1,046 bytes, 38 lines,
  `5613ed51`. `now` is bytes 986 to 1,044, lines 35 to 37, first line
  `fn now(&self) -> SystemTime {`, hash `76887934`. **`later`** below is the text
  `"\n    fn later(&self) {}\n"` (24 bytes) typed at the end of the block of `now`: the block is
  then 986 to 1,068, and once divided `now` is 986 to 1,045 (lines 35 to 38, the blank line in it)
  and `later` is 1,045 to 1,068 (line 39).
- **Do not install the core or the window from `main` between this part and the view's part.** Until
  5.6 is built a window reads the document again when the list changes, and the cursor of a person
  typing `later` is not carried into the new block.

## Where the design is silent or cannot be built as written

What was decided after this plan, while building, is in [the report](../../reports/2026-12-29-window-4-core.md).

Decided here; the maintainer may overrule. Each is marked in its task.

1. **The store also keeps each node's rank, and the document's next block number.** The design finds
   the second of two alike by rank after a restart, and lines alone do not give a rank once the text
   is another. Without the next number a number would be used twice.
2. **A block that a finding loses is told as `block_lost`.** The design names that push for a file
   that went. Without it the state would show only at the next reading, which is an anti-goal.
3. **A file found to be no longer UTF-8 is announced** (`FileUnreadable`), and its blocks are told by
   `blocks_changed`. Today nobody is told, for the same anti-goal.
4. **The last block of a file with unsaved edits cannot be removed even when it is `lost`.** Section
   5.4 says a `lost` block can always be removed as its file has nothing unsaved. That holds for a
   file that went, not for a node that an agent's unsaved edit took out. The maintainer's own
   decision is the refusal, so it wins.
5. **A guessed edit whose diffed bytes lie inside a block is inside it, also at the block's very
   edge.** An agent that replaces a function at column 0 with a doc comment and the function puts
   text at the block's first byte. By call 8 alone that text would fall outside the block.
6. **A node counts as inside a block by its own lines, without its lead.** Else a doc comment that
   an agent inserts above `now`, outside the block, would push `now` out of its own block, and its
   statements would be taken for nodes to divide it into.
7. **Disk errors other than "not UTF-8" no longer make a block `unreadable`.** A reading no longer
   looks at the disk, and the core still holds the text. At the start of the core such a file is
   held as gone, so that later looks find it.
8. **`block_behind` goes as a refusal too**, since no block can be behind.

## Review Focus

1. A key arrives while a finding divides the block it was typed in, or just after an emptied block
   went: it lands at the same byte of the file or is refused, never elsewhere. (Tests in Task 7.)
2. Two agents' commands and a person's add at once: a window that applies the pushes in order ends
   with the core's document, and no push comes out of order. (Property test in Task 10.)
3. The core is stopped while a checkout has removed a file, or starts beside a store that is half
   written, or of a later format: no block is dropped without a word, the unreadable store is kept
   beside. (Tests in Task 9.)
4. A second `serve` in the same repository, and every client: neither reads nor writes the store.
   (Test in Task 9.)
5. A checkout swaps two functions, or leaves one of two that look alike: the order down the file is
   right, no two blocks share a byte, and typing in either lands in it. (Tests in Task 6.)

---

### Task 1: one shape for a file that is gone

**Files:**
- Modify: `src/workspace/internals/domain/{last_seen,open_file,open_files,author}.rs`,
  `src/workspace/queries/file_now.rs`, `src/workspace/commands/{create_file,delete_file,discard_edits,rename_file}.rs`,
  `src/protocol/commands/answer.rs` and `src/tool_server/queries/tool_text.rs` (their matches on `Event`)
- Test: `tests/workspace_disk_changes.rs`, `tests/workspace_disk.rs`, `tests/workspace_create.rs`,
  `tests/workspace_rename.rs`

**Interfaces, produced:**

```rust
pub enum LastSeen {
    Version(Version),
    NotThereYet,
    /// Nothing, or a folder, is at the path.
    Gone(Edits),
    /// The bytes there are not UTF-8, and nothing was unsaved.
    NotText,
}
/// Whether a file that went had edits not saved when it was found gone.
pub enum Edits { Unsaved, AllSaved }

impl OpenFile { pub fn is_closed_to_everyone(&self) -> bool } // Gone(AllSaved) or NotText
impl OpenFiles {
    pub fn get(&self, path) -> Option<&Arc<OpenFile>>;  // as today: not one closed to everyone
    pub fn held(&self, path) -> Option<&Arc<OpenFile>>; // every one
    pub fn gone(&self, path: &FilePath) -> OpenFiles;   // takes the place of `without`
}
Event::FileUnreadable { file: FilePath, version: Version, author: Author } // on the wire `file_unreadable`
```

`set_aside` and `file_set_aside` go. `unsaved()` is true for `Gone(Unsaved)`, also when an undo
brings the old text back (as today), and false for `Gone(AllSaved)` and `NotText`.

| Held as | The look finds | After |
|---|---|---|
| open, nothing unsaved | bytes not UTF-8 | `NotText`, one `FileUnreadable` by the disk, refused `NotUtf8` |
| `Gone(AllSaved)` or `NotText` | a text, also the same one | one `FileChanged` by the disk from the held text, open again |
| `NotText` | nothing, or a folder | `Gone(AllSaved)`, one `FileDeleted` by the disk |
| `Gone(AllSaved)` | bytes not UTF-8 | `NotText`, one `FileUnreadable` |
| either | the same as before | refused as before, nothing announced |

Every other row of `held_file_now` stays. The row "the disk holds the very text held" must not catch
a closed file: its return is a change with no edits.

- `create_file` where a text is held: the new text is one change from it (a diff over the whole
  file, by the request's author), last seen as `NotThereYet`. Announced and replied: `FileCreated`,
  then that `FileChanged`. Where nothing is held it is as today.
- `rename_file` to a path where a text is held drops that text, as today, and the renamed file is
  kept **open** there, also when nobody had it open, so that the blocks at that path can be found.

- [ ] **Step 1:** Write the failing tests:
  - `bytes_that_are_not_text_are_announced_once` (two rounds over `[0xff]`: one `FileUnreadable`,
    version A's);
  - `a_file_unreadable_and_text_again_is_one_change_from_the_text_before`, with the same text (no
    edits) and with version D;
  - `a_file_unreadable_and_then_gone_is_announced_as_deleted`;
  - `an_undo_back_to_the_saved_text_of_a_file_that_went_stays_unsaved`;
  - `a_file_made_here_where_one_went_is_the_next_change_from_its_text`: the events are
    `[FileCreated, FileChanged]`, numbered on, by the session that made it. It takes the place of
    `a_file_made_here_where_one_went_drops_what_was_set_aside`;
  - `a_closed_file_renamed_to_where_one_went_is_open_there`: `changes_after` of the new path does
    not read the disk (`disk.reads_of` stays the same).
- [ ] **Step 2:** Run `cargo test --test workspace_disk_changes`. Expected: does not compile.
- [ ] **Step 3:** Make the change, the enum first; follow the compiler.
- [ ] **Step 4:** Run all the checks. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 2: a file with new nodes is told of

**Files:**
- Modify: `src/workspace/internals/domain/author.rs`, `src/workspace/commands/settle.rs`,
  `src/workspace/queries/file_settled.rs` (`look_in_nodes`), `src/workspace/queries/file_now.rs`
  (`Looked`), the matches on `Event`
- Test: `tests/workspace_settle.rs`, `tests/workspace_announcements.rs`

**Interfaces, produced:** `Event::FileSettled { file: FilePath, version: Version }`, on the wire
`file_settled`. `file_to_settle` gives `None` for it. `Looked` gains `settled: Option<Event>`, which
`events_taken_in` gives last.

`settle` announces it when it answers `Recorded`. A command that settles typed text on its way
(`look_in_nodes`) records nodes too, and `settle` then finds nothing to do. So a **refused** command,
and `open_lines`, announce it through `events_taken_in`. A command that is done announces its
`FileChanged` or `FileDeleted` instead, which says as much, so no reply ever carries it.

- [ ] **Step 1:** Failing tests: `settling_announces_the_new_nodes` (`(` and `)` typed, `settle`: one
  `FileSettled` at version C, `f7dc094e`); `a_broken_text_announces_nothing`;
  `a_refused_command_that_settled_announces_the_nodes` (`(`, `)`, then `replace_node` with an id of
  `now` read in A: refused, one `FileSettled`; the `settle` after it is `NothingToSettle`);
  `a_replace_that_settled_replies_without_it`.
- [ ] **Step 2:** Run. Expected: fail, no event.
- [ ] **Step 3:** Make the change, and the doc comment of `settle`, which says nothing is announced.
- [ ] **Step 4:** Run all the checks. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 3: where the nodes are

**Files:**
- Create: `src/workspace/internals/domain/node_mark.rs`, `src/workspace/internals/domain/finding.rs`,
  `src/workspace/queries/nodes_found.rs`, `src/workspace/queries/nodes_of_whole_lines.rs`
- Modify: `src/workspace/internals/domain/{whole_lines,open_files}.rs`, `src/workspace/mod.rs`,
  `src/workspace/commands/open_lines.rs`
- Test: `tests/workspace_nodes_found.rs` (new), `tests/workspace_whole_lines.rs`

**Interfaces, produced** (all re-exported by `workspace`):

```rust
/// What is kept of a node so that it can be found again.
pub struct NodeMark { pub kind: String, pub first_line: String, pub hash: Hash, pub rank: Rank }
/// Which one the node is, from 1 down the file, among those of its kind with its hash, and among
/// those with its kind and first line.
pub struct Rank { pub of_the_hash: usize, pub of_the_label: usize }
// `WholeLines` has `mark: NodeMark` in place of `kind` and `first_line`.

pub struct NodeSought { pub mark: NodeMark, pub whole_file: bool, pub edges: EdgesKept }
pub enum EdgesKept { Trusted(Range<usize>), Unknown }

pub struct NodesFoundRequest {
    pub file: FilePath,
    pub version: Version,
    pub last_change: LastChange,
    pub sought: Vec<NodeSought>,
}
pub enum NodesFound {
    /// The text is another by now, or typed edits wait in it. A later event brings the finding.
    NotNow,
    /// For each node sought, in their order.
    Found(Vec<NodeFound>),
}
pub enum NodeFound {
    Here(WholeLines),
    /// The block's bytes in parts, down the file, none left out; `own` is the block's own.
    Divided { parts: Vec<WholeLines>, own: usize },
    Nowhere,
}
pub fn nodes_found(workspace: &Workspace, request: &NodesFoundRequest) -> Result<NodesFound, Refusal>;

pub struct NodesOfWholeLines { pub last_change: LastChange, pub nodes: Vec<(NodeLine, WholeLines)> }
pub fn nodes_of_whole_lines(workspace: &Workspace, file: &FilePath) -> Result<NodesOfWholeLines, Refusal>;
```

How `nodes_found` answers (section 5.2; the finders are plain functions in `finding.rs`):

- It never parses and never looks at the disk. A file closed to everyone is refused as today
  (`NoSuchFile`, `NotUtf8`).
- **It reads the open files with the command lock taken for a moment** (`OpenFilesCell` gains
  `now_between_commands()`). An event is announced a moment before the open files have it, so without
  this the finding could see the file before the change it was told of, answer `NotNow`, and never be
  asked again.
- `whole_file`: always `Here`, the whole file, with its mark now.
- `Trusted(bytes)`: take the outermost nodes, no root and no node that leads another
  (`node_led_by`), each as `node_stood_for`, that have their **own** first and last line to
  themselves (`unit_of` is `Ok`) and both those lines inside `bytes` (departure 6). None: `Here` with
  the bytes and the mark as they were. One: `Here` with the bytes as they were and that node's mark.
  Several: `Divided`. A part starts at its node's lead, cut to `bytes`, but the first starts at
  `bytes.start`; it ends where the next begins. `own` is the first of: the same kind and hash; the
  same kind and first line; the same kind; the first.
- `Unknown`: among all nodes that fill whole lines, by kind and hash, else by kind and first line. One
  alike is it. Of several alike, the one of the same rank, or `Nowhere` when there are fewer. The
  answer is the node's whole lines with its lead. In a file that does not parse: `Nowhere`.

`open_lines` takes the own node of a file that typing broke, and does not keep that one node in the
open files (see `FileInNodes::into_file`). A node inside it stays refused as `NotParsing`.

`nodes_of_whole_lines` gives the file's own node first, then every node that fills whole lines, to
any depth, in the order of the file; only the first for a file that does not parse. It reads a held
file as held and any other from the disk, and keeps nothing.

- [ ] **Step 1:** Failing tests, on version A unless said:
  - `a_node_is_found_by_its_hash_where_it_moved`, `by_its_first_line_when_its_body_changed`;
  - `the_second_of_two_alike_is_found_second`, `is_nowhere_when_two_of_three_are_left_and_it_was_third`;
  - `trusted_edges_keep_a_blank_line`: with `"\n"` typed at 1,044, bytes 986 to 1,045;
  - `later_divides_the_block`: parts 986..1045 and 1045..1068, `own` 0; with
    `"    fn later(&self) {}\n\n"` typed at 986 instead, parts 986..1010 and 1010..1068, `own` 1;

  - `a_statement_typed_inside_now_divides_nothing`;
  - `a_doc_comment_put_above_the_block_leaves_it_whole` (departure 6);
  - `a_comment_with_its_function_is_one_part`;
  - `text_that_waits_to_be_settled_is_not_now`, `another_last_change_is_not_now`;
  - `a_file_broken_on_the_disk_has_only_its_own_node`;
  - `open_lines_takes_the_file_that_typing_broke`, and an id of `at` read in A is still followed once
    `)` is typed;
  - `nodes_of_whole_lines` gives `file` lines 1 to 38 first and `now` at lines 35 to 37, and no
    `SystemTime` of line 35.
- [ ] **Step 2:** Run `cargo test --test workspace_nodes_found`. Expected: does not compile.
- [ ] **Step 3:** `NodeMark` in `WholeLines` first, with every use repaired; then the queries.
- [ ] **Step 4:** Run all the checks. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 4: the files of the repository

**Files:**
- Create: `src/workspace/queries/files.rs`
- Modify: `src/workspace/internals/ports/files.rs`, `adapters/{disk_files,in_memory_files}.rs`,
  `src/workspace/internals/domain/refusal.rs`, `Cargo.toml` (`cargo add ignore`)
- Test: `tests/workspace_files.rs` (new)

**Interfaces, produced:** `Files::list(&self) -> Result<Vec<FilePath>, String>`;
`files(workspace: &Workspace) -> Result<Vec<FilePath>, Refusal>`, in path order;
`Refusal::FilesNotListed { message: String }`, reason `files_not_listed`, text
`cannot list the files of this repository: {message}.`

The query gives what the port lists and the open files that are not on the disk yet. The real
adapter walks with `ignore::WalkBuilder`: hidden files in, `.gitignore`, `.git/info/exclude` and the
global ignore file heeded, `.ignore` files not, links not followed, anything named `.git` left out.
Only plain files are given; a name that is no `FilePath` is left out. One folder that cannot be read
is passed over; only a root that cannot be read is an error. The double lists what it holds.

- [ ] **Step 1:** Run the licence check of CONTRIBUTING.md on `ignore` and what it brings. If one
  fails, stop and report.
- [ ] **Step 2:** Failing tests: `files_leaves_out_what_git_ignores` (temporary repository with
  `.gitignore` holding `/built`, `built/a.rs`, `.github/ci.yml`, `src/a.rs`, `.git/config`: the
  answer is `.github/ci.yml`, `.gitignore`, `src/a.rs`); `a_file_not_saved_yet_is_listed`;
  `a_file_that_went_is_not_listed`.
- [ ] **Step 3:** Write them. **Step 4:** Run all the checks. Expected: pass.
- [ ] **Step 5:** Commit.

### Task 5: what the documents tell waits in one line

`add_block` and `remove_block` are to be told to every window, from the thread that answers, while
the joining thread tells of changes. Two threads that push what each was given can swap two lists,
and a window would keep the older. So what is told has one order: that of the documents' lock.

**Files:**
- Create: `src/documents/commands/tell.rs`, `src/protocol/commands/pass_told_on.rs`
- Modify: `src/documents/main.rs`, `internals/domain/{held_documents,document_event}.rs`,
  `commands/{follow_changes,add_block}.rs`, `src/protocol/{messages.rs,commands/push.rs,commands/answer.rs}`,
  `src/main.rs`, `view/src/link/in_process_core.rs`, `view/src/view/from_core.rs`,
  `tests/support/watched_core.rs`, `benches/type_in_blocks/behind_a_key.rs`
- Test: `tests/protocol_pushes.rs`, `tests/documents.rs`

**Interfaces, produced:**

```rust
pub fn follow_changes(documents: &Documents, events: &[Event]); // gives nothing any more
/// Hands `give` all that waits to be told, in order. One caller at a time, `give` included.
pub fn tell(documents: &Documents, give: impl FnOnce(Vec<DocumentEvent>));
pub fn pass_told_on(protocol: &Protocol); // `tell` with `push`; `push` stays as it is

DocumentEvent::BlocksChanged { document: DocumentName, order: Vec<BlockNumber>, blocks: Vec<BlockNow> }
Push::BlocksChanged { document: String, order: Vec<u64>, blocks: Vec<WireBlock> }
// {"push":"blocks_changed","document":"main","order":[2,1],"blocks":[…]}
```

Every command puts its events in the line while it holds the documents' lock. The line has a lock of
its own for `tell`, taken before nothing else. The joining thread calls `follow_changes` and then
`pass_told_on` for each event; `answer` calls `pass_told_on` after `add_block`. `add_block` tells
`BlocksChanged` with the new block. Tests get `support::told_after(&documents, &events) -> Vec<DocumentEvent>`.

Until 5.6 is built, the view answers `BlocksChanged` by reading the document again, as after a
change that does not go on from its text.

- [ ] **Step 1:** Failing tests: `blocks_changed_is_one_line_of_json`;
  `an_added_block_reaches_every_watcher` (two watch, one adds: both get `order` `[1]` and the block;
  the one that added reads its reply first); `what_is_told_has_the_order_it_happened_in` (100 adds of
  one-line functions on one thread, 100 changes followed on another, both calling `pass_told_on`: in
  the pushes each `order` is one longer than the last); in the view,
  `a_changed_list_has_the_document_read_again`.
- [ ] **Step 2:** Run. Expected: does not compile. **Step 3:** Make the change.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 6: a block is a node

**Files:**
- Create: `src/documents/commands/find_again.rs` (a step the commands share, `pub(super)`),
  `src/documents/internals/domain/found_again.rs`
- Modify: `src/documents/internals/domain/{block,document,stretch,held_documents,refusal}.rs`,
  `commands/{follow_changes,add_block,catch_up}.rs`, `queries/{document_text,caught_up}.rs`,
  `src/workspace/queries/text_and_changes.rs`, `src/protocol/{messages.rs,commands/answer.rs}`,
  `src/cli/queries/reply_text.rs`
- Test: `tests/documents_finding.rs` (new), `tests/documents.rs`, `tests/documents_following.rs`,
  `view/tests/{focus,lost_blocks}.rs` where they have a core give `behind`

**Interfaces:** consumes `nodes_found`, `EdgesKept`, `NodeMark`, `BlocksChanged`. Produces
`BlockState::{Shown, Unreadable { reason }, Lost}` (`Behind`, `BlockBehind` and `caught_up_with` go);
`find_again(documents, file)`, which every later task calls;
`Document::found_again(self, file, found: Vec<NodeFound>) -> Document`.

**Following.** A block also keeps whether its edges are trusted since the last finding, and whether it
is lost. Of one change, with `diffed` a guessed edit's range and `block` the block's bytes, both in
the text before the change:

- `diffed` not empty, inside `block` and not all of it: the edit is typed in this block
  (`TypedIn::ThisStretch`, departure 5), and the edges stay trusted;
- `diffed` and `block` share no byte: as today, trusted;
- else: as today, and the edges are not trusted from here on. A change with no edits changes nothing.

A lost block goes through a change by number and version only, and tells nothing.

**Reading.** `text_and_changes` gives a held file as it is held and looks at the disk only for one
that is not held. A block is `Lost` when it was not found or its file is refused as not there, and
`Unreadable` when the file is refused as `NotUtf8`.

**Finding again** (`find_again`), in each document with a block of the file, under the lock:

1. Take the blocks through the changes that wait (`caught_up`), those still told later as today.
2. Ask `nodes_found` once for all of them, in the document's order. `NotNow` or a refusal: stop.
3. `Here`: the block takes the bytes, lines and mark. `Divided`: the own part keeps the number; each
   other part is a new block, with the next numbers down the file, placed in the document just above
   or below as it lies in the file.
4. A block found from `Unknown` that shares a byte with one placed before it is lost.
5. An empty block that borders another block of the file goes. Of two empty ones the lower goes.
6. Work out `down_the_files` anew from the bytes; two at one byte keep the order they had.
7. Trust the edges again. Tell one `BlocksChanged` when a block is new, went, is found after being
   lost, or has other lines or another label than before the finding; and before it one `BlockLost`
   for each block lost now that was not. Nothing changed: nothing told.

| Event | `follow_changes` does |
|---|---|
| `FileChanged` | follow, then `find_again` |
| `FileSettled` | `find_again` |
| `FileCreated` | nothing (a `FileChanged` comes with it where a text was held) |
| `FileDeleted` | `BlockLost` for each block of it that was not lost, as today |
| `FileUnreadable` | `BlocksChanged` with each block of it |
| `FileRenamed` | forget the groups as today; `BlockLost` for each block of `from`; the blocks of `to` have no history, then `find_again(to)` |

`catch_up` finds again too, for every file. `add_block` first takes the blocks through the changes up
to the one its lines were measured in, and so never meets one that is behind; a lost block is in the
way of nothing but the whole file.

- [ ] **Step 1:** Failing tests in `tests/documents_finding.rs`, each through `told_after`:
  - `a_function_typed_below_now_becomes_a_block`: type `later`; before `settle` one block of 82
    bytes; after it `order` is `[1, 2]`, 1 has lines 35 to 38, 2 has line 39 and the first line
    `fn later(&self) {}`. The same with the text typed at the block's start: `order` `[2, 1]`;
  - `a_blank_line_stays_while_the_next_function_is_typed`;
  - `an_agent_that_replaces_now_with_two_functions_makes_two_blocks`, also for a function at column 0
    with a doc comment put above it (departure 5);
  - `a_checkout_with_another_body_shows_the_new_body`; `without_now_loses_the_block` (one
    `BlockLost`, file still there); `and_back_finds_it` (`BlocksChanged` with its text);
  - `a_file_seen_half_written_is_lost_for_that_moment` (disk `""`, then version A);
  - `an_agents_replace_of_the_impl_finds_the_block_by_what_is_kept`, with `at` and `now` swapped;
    and `typing_after_a_swap_lands_in_each` (Review Focus 5): both blocks in the document, one edit in
    each in one call;
  - `one_of_two_alike_left_makes_the_later_block_lost`: two functions with one first line, both
    blocks, a checkout that leaves one; no two shown blocks share a byte;
  - `an_undo_takes_the_new_block_away`: after `later` and `undo` and `settle`, `order` is `[1]`;
  - `an_emptied_block_that_borders_none_stays`, and text typed into it is its text;
  - `a_file_broken_by_typing_keeps_its_blocks` and `one_broken_on_the_disk_loses_them_until_it_parses`;
  - `a_file_gone_with_unsaved_edits_is_shown`;
  - `a_file_made_where_one_went_has_its_blocks_looked_for`; `a_rename_loses_the_blocks_of_the_old_path`
    and finds those of the new;
  - `an_unreadable_file_is_told`; `a_reading_shows_no_text_that_no_command_took_in`;
  - `a_finding_that_changes_nothing_tells_nothing`.
- [ ] **Step 2:** Run. Expected: does not compile.
- [ ] **Step 3:** Following and its trust first, then reading, then the finding. Tests that pinned
  `Behind` or `BlockBehind` now pin the new answer: the old text until a command took the disk in.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 7: a key and an undo name bytes of the file

**Files:**
- Modify: `src/documents/internals/domain/{block,document,block_text_edit,block_change,followed,own_changes,groups}.rs`,
  `src/documents/commands/{type_in_blocks,undo}.rs`, `src/protocol/{messages.rs,commands/answer.rs}`,
  `view/src/{copy.rs,actions/edits.rs}`
- Test: `tests/documents_typing.rs`, `tests/protocol_documents.rs`, `view/tests/changes.rs`

A finding moves edges and has no change number, so a version and a last change no longer say which
text of a block is meant. **The findings are counted.**

**Interfaces, produced:** `FindingNumber(pub u64)`, 0 before the first, counted in each document and
not stored. A finding that moved an edge, made a block or took one out has the next number, and every
block of that file remembers it as a step beside its changes (within the same 256). Its
`BlocksChanged` has every block of the file in full, as each has the new number. `BlockNow`,
`BlockTextEdit`, `BlockChange` and `WireBlock`, `WireBlockEdit`, `WireBlockChange` gain `finding`
(on the wire a number, `0` when left out). In a `BlockChange` it is the finding its ranges are
counted after.


The step of a finding holds where the block's old bytes are now: pieces of its text before, each with
the block that holds it now and the byte it starts at there. An edit is taken through the steps since
the time it names. Through a change, as today. Through a finding:

- a point goes to the lowest piece that starts at or before it and reaches it; a point where two
  pieces meet is the start of the lower one;
- a range is cut where the pieces are cut, still one call of `edit_text`; the text goes in at the
  first cut and the others only take out;
- bytes that no block holds now: refused as `TextChanged`.

From there the edit goes on through the steps of the block that holds it. A block that a finding took
out is remembered with its steps, the last 64 of them, so an edit that names it is still brought to
the block that holds its place; it is in no list and no reading. `made` names the blocks as the
request did. The view sends the `finding` of its block, and has the document read again when a change
has another `finding` than its block.

**Undo.** A group's `held_before` has the bytes of **every** block of the file just before the change.
A text that comes back goes to the block of that number when it still borders or holds the place, else
to the block above that ends there, else to the one that holds or borders it.

- [ ] **Step 1:** Failing tests:
  - `a_key_measured_before_a_split_lands_at_the_same_byte`: after `later` is divided off, `x` at
    51 and at 70 of the undivided text of block 1 land at bytes 1,037 and 1,056 of the file, the
    second in block 2;
  - `a_delete_over_the_cut_is_one_change`: 50..70, `made` has one number, and each block has its part;
  - `a_key_in_a_block_that_went_lands_where_it_was`;
  - `a_key_in_bytes_no_block_holds_is_refused_as_text_changed`, and the file is as it was;
  - `redo_brings_the_block_back`: `later`, settle, `undo`, settle, `redo`, settle: `order` is
    `[1, 3]` and block 3 has the text of `later`; and with no settle between undo and redo the text
    is in a block, never outside all;
  - a property test: random edits, named at a random earlier reading, over version A with the blocks
    `at` and `now` and a finding after each change that parses. Every edit made is at the byte that
    the workspace's own history gives for it;
  - `an_edit_without_a_finding_is_read_as_before_the_first` on the wire; in the view,
    `a_change_after_another_finding_has_the_document_read_again`.
- [ ] **Step 2:** Run. Expected: fail. **Step 3:** Make the change.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 8: list, add, remove

**Files:**
- Create: `src/documents/commands/remove_block.rs`, `src/documents/queries/nodes_to_add.rs`
- Modify: `src/documents/internals/domain/{document,refusal}.rs`, `src/protocol/{messages.rs,commands/answer.rs}`,
  `src/cli/queries/{request_of_arguments,reply_text}.rs`, `CLAUDE.md` (the person's commands)
- Test: `tests/documents.rs`, `tests/protocol_documents.rs`, `tests/cli_requests.rs`, `tests/cli_replies.rs`

**Interfaces, produced:**

```rust
pub fn remove_block(documents: &Documents, document: &DocumentName, block: BlockNumber) -> Result<(), DocumentsRefusal>;
DocumentsRefusal::UnsavedEdits { file: FilePath } // reason `unsaved_edits`
// text: "{file} has unsaved edits, and this is its last block: save it first."

pub struct NodeToAdd { pub node: NodeLine, pub in_block: Option<BlockNumber> } // `lines` are the whole lines
pub fn nodes_to_add(documents: &Documents, document: &DocumentName, file: &FilePath) -> Result<Vec<NodeToAdd>, DocumentsRefusal>;

Request::RemoveBlock { document: String, block: u64 }        // Answer::BlockRemoved
Request::Files                                               // Answer::Files(Vec<String>)
Request::NodesToAdd { document: String, file: String }       // Answer::NodesToAdd(Vec<WireNodeToAdd>)
pub struct WireNodeToAdd { pub node: WireNode, pub kind: String, pub lines: (usize, usize),
                           pub first_line: String, pub in_block: Option<u64> }
```

`remove_block` tells `BlocksChanged` with the new order and no block. The last block of a file is
refused while the file has unsaved edits, whoever made them and whatever the block's state (departure
4). Once it is removed, every group with an edit in the file is forgotten (`without_edits_in`); the
file stays held. `nodes_to_add` asks the workspace with no documents' lock held, since it may parse.
A node is marked when its lines share a byte with a block that is not lost; the file's own row is
marked with the first block of the file.

The command line: `sorcerer-ide remove <block> [--document <name>]`, `main` when none is given;
prints `removed block 2 of main`.

- [ ] **Step 1:** Failing tests: `the_last_block_of_a_file_with_unsaved_edits_stays`, for a person's
  key, an agent's change, a file gone under them and a block lost by an agent's unsaved edit; after
  `save_document` it is removed; `one_of_two_blocks_goes_with_edits_unsaved`; `a_lost_block_goes`;
  `an_undo_after_the_last_block_went_has_nothing_to_undo`, also for a group that typed in two files;
  `a_removed_number_is_not_used_again`; `nodes_to_add_marks_what_a_block_holds` (with `now` a block:
  `file`, the `impl` and `now` have `in_block` 1, `at` none); `a_broken_file_can_be_added_whole` and
  its list is one row; each request and answer as one line of JSON; the arguments and text of `remove`.
- [ ] **Step 2:** Run. Expected: does not compile. **Step 3:** Write them.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 9: the documents are kept

**Files:**
- Create: `src/documents/internals/ports/document_store.rs`,
  `src/documents/internals/adapters/{json_document_store,in_memory_document_store,git_folder}.rs`,
  `src/documents/internals/domain/kept_document.rs`, `src/documents/commands/restore_documents.rs`,
  `src/workspace/commands/hold_file.rs`
- Modify: `src/documents/main.rs`, every command of `documents` that changes a list or a mark,
  `src/main.rs`, `src/workspace/internals/adapters/watched_folder.rs`, the callers of `Documents::real`
- Test: `tests/documents_kept.rs` (new), `tests/program.rs`, `tests/workspace_real_disk.rs`

**Interfaces, produced:**

```rust
pub trait DocumentStore: Send + Sync {
    fn kept(&self) -> Vec<KeptDocument>;
    fn keep(&self, documents: &[KeptDocument]);
}
pub struct KeptDocument { pub name: DocumentName, pub next_number: BlockNumber, pub blocks: Vec<KeptBlock> }
pub struct KeptBlock { pub number: BlockNumber, pub file: FilePath, pub lines: (usize, usize), pub mark: NodeMark }

pub fn restore_documents(documents: &Documents) -> Result<(), DocumentsRefusal>;
/// Holds a file, so that its changes are announced: as it is on the disk, or closed to everyone
/// with an empty text (`NotText`, or for any other refusal `Gone(AllSaved)`).
pub fn hold_file(workspace: &Workspace, file: &FilePath) -> Result<(), Refusal>;

impl Documents {
    pub fn real(workspace: Arc<Workspace>, root: &Path) -> Documents;
    pub fn in_memory(workspace: Arc<Workspace>) -> Documents;
    pub fn in_memory_with(workspace: Arc<Workspace>, store: &TestStore) -> Documents; // shared by two
}
```

`<git folder>/sorcerer-ide/documents.json`, exactly these names:

```json
{"format":1,"documents":[{"name":"main","next_number":2,"blocks":[
  {"number":1,"file":"src/platform/adapters/fixed_clock.rs","lines":[35,37],
   "kind":"function_item","first_line":"fn now(&self) -> SystemTime {",
   "hash":"<32 digits>","rank_of_the_hash":1,"rank_of_the_label":1}]}]}
```

- The Git folder is `<root>/.git`, or, when that is a file, the path after `gitdir: ` in it, taken
  from the root when it is relative. No process is started. With neither, the in-memory double is used.
- **Writing.** A command ends by keeping what is held, after it has let go of the documents' lock, so
  that no key waits for the disk: take the store's own lock, read the documents now, and write when a
  list, a label, a hash, a rank or a next number is another than last written. Lines alone are no
  reason. The latest is always written last. A temporary file in the same folder, then a rename.
- **Faults.** A store that cannot be read, is no such JSON, has a name or a path that is refused, or
  another format, is renamed to `documents.json.unreadable`, in place of an older one. The adapter
  says on standard error, once: `the kept documents could not be read and were set aside as
  {path}: {reason}. The documents start empty.` A write that fails is said once until one succeeds,
  and the core goes on: `the documents could not be kept: {reason}.`
- **Only the core that serves.** `listen_and_serve` calls `restore_documents` once both sockets are
  bound and before "serving" is printed and any thread starts. `real` touches no file by itself.
- **Restoring.** Each block's file is held, then `find_again` runs with every edge `Unknown`. What is
  not found is lost, with its kept lines and label. Nothing is told, as nobody watches yet.
- The watcher gives no hint for what happens in `<root>/.git/sorcerer-ide` alone, or each write would
  have every held file looked at.

- [ ] **Step 1:** Failing tests: `a_second_core_shows_the_same_blocks` (`now` and `later`, order and
  numbers, and the next block added is 3); `two_alike_are_found_by_rank`;
  `a_block_whose_file_is_missing_is_shown_once_it_is_back` (lost; then the disk has version A and is
  looked at: `BlocksChanged` with 58 bytes), the same for a file not UTF-8 at the start;
  `a_key_that_changes_no_mark_writes_nothing` and `one_that_changes_the_hash_writes_once_settled`
  (`TestStore::writes()`); on the real disk `an_unreadable_store_is_set_aside`, one test for each of a
  half-written file, format 2 and a file of `../x`; `a_worktree_keeps_its_own`; in `program.rs`
  `the_document_is_there_after_a_restart` and `a_second_serve_and_a_client_leave_the_store_alone`
  (its bytes and time of change are the same).
- [ ] **Step 2:** Run. Expected: does not compile.
- [ ] **Step 3:** `spellbook new port` first; then `hold_file`, the restore, the real adapter, `main.rs`.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 10: random runs, the cost of a key, the documents

**Files:**
- Modify: `tests/documents_typing.rs`, `benches/type_in_blocks/behind_a_key.rs`,
  `docs/architecture.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `.sorcerer/scry.toml`,
  `.sorcerer/spellbook/rules.toml` (comments), `docs/superpowers/specs/2026-12-25-window-design.md`
- Create: `docs/reports/<date>-window-4-core.md`

- [ ] **Step 1:** Run the random runs of typing against an agent with blocks of parts: `at` and `now`
  of version A, the agent replacing nodes and the `impl`, the disk rewritten, blocks added and
  removed, a finding after each settle. After every step: no two shown blocks of a file share a byte;
  once the file parses each shown block holds a node or is empty; and a copy that applies the pushes
  in order, `BlocksChanged` as given and a `BlockChanged` by the rule of `DocumentCopy`, equals
  `document_text` (Review Focus 2).
- [ ] **Step 2:** Measure in the bench a finding with 10 blocks in the longest file of `src/`, and the
  p50 and p99 of a key with findings going on beside it, against `main`. A finding holds the
  documents' lock, so a key can wait for it. If it takes more than 1 ms at p50, stop and report; do
  not tune.
- [ ] **Step 3:** Bring the documents in step. `docs/architecture.md`: what a block is, three states,
  finding again, one shape for a file that is gone, `FileSettled` ("announces nothing" goes), the one
  line of what is told, the store. `CLAUDE.md`: the joining thread's steps, and `documents`' domain
  names what it names now (add `EdgesKept`, `NodeFound`, `NodeMark`, `NodeSought`, `Rank`), the same
  list in `scry.toml` and `rules.toml`. The window design's 5.4 gets one line that points to the design of part 4.
- [ ] **Step 4:** Run all the checks, and `spellbook sync --check`. Expected: pass.
- [ ] **Step 5:** Commit. Write the report: what was built, the departures above, the measurements,
  the known limits below, and that the hand run waits for the view's part.

---

## Known limits, for the reports

- A node whose first line and body both changed in one guessed edit is `lost` until it is removed and
  added again. Blank lines kept in a block are gone after a guess or a restart (both the design's).
- A block does not follow its file through a rename; it is `lost`, as before.
- A guessed edit that covers exactly a block's bytes counts as reaching over its edges, so a second
  function that an agent writes there does not become a block.
- A comment typed on its own below a function becomes a block of its own: it is a node.
- The undo groups forgotten with the last block of a file do not come back when the file is added
  again.

