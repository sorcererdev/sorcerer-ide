# Missing Edits, Part 1: `create_file` and `insert_node` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person or a coding agent can make a new file, and put new code beside a node of a file, through the core: steps 1 and 2 of the spec's example.

**Architecture:** Two new commands of `workspace`, each one request of `protocol`, one command of `cli` and one tool of `tool_server`. The rules (a node and its lead, the lines it stands on, the blank lines around an insert) are pure functions in `workspace`'s domain. The parser port says which kinds lead and what separates; the files port learns where a new path would lie and how to write a file that must not be there yet. The kernel does not change.

**Tech Stack:** Rust 1.100 (edition 2024). No dependency added.

**Spec:** `docs/superpowers/specs/2026-12-24-missing-edits-design.md`, part 1 of section 8. Read it first; "§" numbers below refer to it. Part 2 (`delete_node`, `delete_file`, `rename_file`), part 3 (grammars) and part 4 (switching Edit and Write off) have plans of their own.

## Global Constraints

- Read `CLAUDE.md` first. "How the code reads" applies to every function; doc comments need a worked example; British spelling, plain words. `mod.rs` files hold declarations only.
- New commands and queries are made with `spellbook new …`, then filled in. Module lines in regions are written by `spellbook sync`, never typed.
- Every commit passes `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `spellbook check` and `spellbook sync --check` ("the full check list" below), and is signed off (`git commit -s`). Stage files by name.
- No I/O outside adapters and `src/main.rs`. No rule about code in `tool_server`, `protocol` or `cli`.
- **The kernel does not change.** If it seems to need to, stop and ask the maintainer (§5.1).
- Only `tests/*_real_disk.rs`, `tests/*_unix_socket*.rs`, `tests/core_sockets.rs` and `tests/program.rs` touch the disk, each test in its own `tempfile::TempDir`. No test sleeps or calls a model.
- `tests/clock.rs` must not change: the hand run uses its ids. Tests use copies (Task 3).
- The code must still build and pass on Windows.
- Nothing private in the repository: no local paths, no personal names.
- Where a number here disagrees with what the code produces, stop and report it. Every id, line, byte count and result below was produced by a throwaway program on commit `939e102`.

## Review Focus

1. **Text that is indented as the agent had it.** A method sent as `fn c() {\n    1\n}` and put in an `impl` lands with only its first line indented; the reply must show that, so the agent sees it. Test in Task 3 (`the_reply_shows_the_text_as_it_landed`).
2. **A file whose last line has no line end.** An insert after its last node starts a line of its own and leaves the file without a final line end, as it was. Test in Task 3 (`after_the_last_node_of_a_file_with_no_final_line_end`).
3. **A file with `\r\n` line ends.** The line ends the core adds are `\r\n` too. Test in Task 3 (`a_file_with_crlf_gets_crlf`).
4. **Two new files whose names differ only in case**, on a disk that ignores case. Saving the first must not leave the second stuck, nor stop `status` and `stop` from answering. Test in Task 2 (`two_new_files_that_are_one_file_on_the_disk`).
5. **`before: null` beside a real `after`.** Agents fill in every argument of a schema. It is the same as leaving `before` out. Test in Task 5 (`null_beside_a_real_place_is_absent`).

## Decisions this plan makes (open to overrule)

1. **The edit goes in at the start of the next line, not at the end of the unit's last line.** In the example that is byte 1,266, not the 1,265 the spec's first draft gave (the spec is corrected). The resulting text is the same. It matters because the Rust grammar counts the line end as part of a `///` or `//!` comment: an insert before that line end would be inside the comment, and the comment's id would be lost. Tried beside every node of 41 of our own files: at the line end, 963 of 5,880 inserts lost an id; at the start of the next line, none did.
2. **The grammar's own root node counts as the file's root.** In a Rust file that is node 1, `source_file`. It covers the whole file as node 0 does, so nothing stands beside it either. The rule is general: a node with no parent, or whose parent is node 0.
3. **`insert_node`'s reply gives the list of §2 and then the text as it landed.** §2 shows only the list and §5.3 says the reply always shows the text. The list cannot show a wrong indent, since a node starts after its indent. The cost is that the agent reads its own text once more.
4. **Discarding a never-saved file gives an event, `FileDeleted`** (file, the version it held, author). §5.10 names none for this case, and without one a history would show a file created and never gone. Part 2 gives the same event for `delete_file`.
5. **A new file whose path has come to mean another file counts as "changed on disk"**, not as `AnotherSpelling` (Review Focus 4). Otherwise `status` and `stop` would be refused until it was discarded. Its discard never looks at the disk, so it always works.
6. **A path with nothing at it is refused for its folders by every command, not only by `create_file`**: `nodes linked/new.rs`, where `linked` is a link to `src`, now answers "use `src/new.rs`" where it said "no such file". `Spelling::Nothing` goes away, since a missing file now has a spelling too.
7. **A new file is written whole beside its place and then linked into place** (`hard_link`, which fails when the path is taken). On a disk without hard links the file is made in place with `create_new`, which also never replaces a file, but a crash there can leave half of it.
8. **`NothingBesideTheRoot` does not name `delete_file` yet.** Its text is "nothing can be put beside a file's root. Give a node inside it; to change the whole file, replace the file's own node." Part 2 puts in the words of §5.12.
9. **The agent's text for an empty text becomes** "the new text is empty. Nothing was changed." Today's ("A node cannot be deleted with this tool") makes no sense for an insert.
10. **At the command line, `create` and `insert` take standard input exactly.** Only `replace` drops one final line end, as today.
11. **Open issues #2, #5 and #9 are not touched.** None comes free with this work.

**A result of the spec's spacing rule the maintainer may not expect.** The new text joins the unit it was put beside, with the blank lines that unit has on its *other* side. So a `use` put *after the first* `use` of `tests/clock.rs` gets a blank line above it, because a blank line stands above that first `use`; and it then sits directly on the second `use`. Put *before the first*, or after any other, it joins the group cleanly. This plan builds the rule as written, with a test that states this case.

---

## File structure

```
src/workspace/
  commands/create_file.rs            the create_file command
  commands/insert_node.rs            the insert_node command
  queries/file_after.rs              the file as an edit would leave it (shared with replace_node)
  internals/domain/
    last_seen.rs                     what the workspace last saw on the disk: the three states
    line_facts.rs                    which kinds lead and what separates, as a grammar says it
    unit.rs                          a node with its lead, and the lines it stands on
    insertion.rs                     where an insert goes, with its indent and blank lines
    node_line.rs                     NodeLine, moved from queries/nodes.rs: three commands give it
tests/
  workspace_create.rs  workspace_insert.rs
  support/clock.rs     fixtures/{clock_a,clock_b,system_clock}.rs.txt
```

Changed: `workspace`'s ports, adapters, `file_now.rs`, `save_file.rs`, `discard_edits.rs`, `replace_node.rs`; `protocol/{messages,commands/answer}.rs`; both `cli` queries; `src/main.rs`; `tool_server`'s `tool.rs`, `call_tool.rs`, `tool_text.rs`, `tools_of_session.rs`, `answer_message.rs`.

**Before Task 1:** branch `missing-edits-1` from `main`; commit the spec and this plan on it.

---

### Task 1: A path with nothing at it has a spelling

**Files:**
- Modify: `src/workspace/internals/ports/files.rs`, `src/workspace/internals/adapters/{disk_files,in_memory_files}.rs`, `src/workspace/internals/domain/file_path.rs`
- Test: `tests/workspace_real_disk.rs`

**Interfaces:**
- Produces: `Spelling { Under(String), Outside }` (no `Nothing`). `Files::spelling(&self, file: &FilePath) -> Result<Spelling, String>` answers for a missing file too: where it would lie. Whether a file is there is `Files::read`'s answer alone.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_real_disk.rs`, with `repository()` and `functions(..)` as they are there:
  - `a_new_path_through_a_link_is_refused_with_its_own_name`: link `linked` → `src`; `functions(&workspace, "linked/new.rs")` is `Err(another_spelling("linked/new.rs", "src/new.rs"))`; `"linked/deep/new.rs"` gives `src/deep/new.rs`.
  - `a_new_path_through_a_link_out_of_the_root_is_refused`: link `out` → another `TempDir`; `"out/new.rs"` is `PathOutsideTheRoot { path: "out/new.rs" }`.
  - `a_new_path_through_a_link_into_git_is_refused`: link `hooks` → `.git`; `"hooks/new"` is `PathIntoGit { path: "hooks/new" }`.
  - `a_new_path_in_folders_not_made_yet_is_no_such_file`: `"src/deep/er/new.rs"` is `NoSuchFile`.
- [ ] **Step 2:** Run `cargo test --test workspace_real_disk`. Expected: the first three FAIL with `NoSuchFile`; the fourth passes already.
- [ ] **Step 3: Implement.** `DiskFiles::spelling`: when `canonicalize` says `NotFound`, take the last part off and ask again for what is left, down to the root; then put the parts taken off back on the end of the answer. Something there that is not a folder is `Err("<path> is not a folder")`. `InMemoryFiles::spelling` always answers `Under(file.as_str().to_string())`. Drop `Spelling::Nothing` with its arm and its doc lines in `check_spelling`, `Spelling` and `refuse_another_spelling`.
- [ ] **Step 4:** Run the full check list. Expected: PASS, with `a_file_not_made_yet_is_no_such_file` unchanged.
- [ ] **Step 5:** Commit `Workspace: a path with nothing at it has a spelling`.

### Task 2: `create_file`, and a new file's save and discard

**Files:**
- Create: `src/workspace/commands/create_file.rs`, `src/workspace/internals/domain/{last_seen,node_line}.rs`, `tests/workspace_create.rs`
- Modify: `src/workspace/internals/domain/{open_file,author,refusal}.rs`, `src/workspace/internals/ports/files.rs`, both files adapters, `src/workspace/main.rs`, `src/workspace/queries/{file_now,nodes}.rs`, `src/workspace/commands/{save_file,discard_edits}.rs`, `src/workspace/mod.rs`; every user of `queries::nodes::NodeLine`; `src/protocol/{messages,commands/answer}.rs`, `src/cli/queries/reply_text.rs` and `src/tool_server/queries/tool_text.rs`, for the new variants only
- Test: `tests/workspace_create.rs`, `tests/workspace_real_disk.rs`, `tests/cli_replies.rs`

**Interfaces:**
- Consumes: `Spelling` of Task 1.
- Produces, in `workspace`:

```rust
// internals/domain/last_seen.rs; OpenFile::disk has this type in place of Option<Version>
pub enum LastSeen { Version(Version), NotThereYet, Gone }

// commands/create_file.rs
pub struct CreateFileRequest { pub file: FilePath, pub text: String, pub author: Author }
pub struct Created { pub file: NodeLine, pub events: Vec<Event> }   // `file` is node 0
pub fn create_file(workspace: &Workspace, request: &CreateFileRequest) -> Result<Created, Refusal>

// author.rs, added to Event
FileCreated { file: FilePath, version: Version, author: Author }
FileDeleted { file: FilePath, version: Version, author: Author }    // version: the one it held

// refusal.rs: "there is already a file at tests/system_clock.rs."
AlreadyThere { file: FilePath }

// node_line.rs, re-exported as workspace::NodeLine; and on OpenFile:
pub fn node_line(&self, position: u32) -> NodeLine

// ports/files.rs
pub enum WrittenNew { Written, PathTaken }
fn write_new(&self, file: &FilePath, bytes: &[u8]) -> Result<WrittenNew, String>;

// main.rs, on TestDisk: another program makes the file between the look and the write
pub fn appears_at_next_write_new(&self, path: &str, text: &str)
```

- `WireEvent::new` becomes `Option<String>`. `file_created` carries `new`; `file_deleted` carries `old` and no `new`. The wire reason is `already_there`.

**How it works:**

- `create_file`: spell-check the path; look at the disk. `Ok` or `NotUtf8` is `AlreadyThere`; `NoSuchFile` goes on, with the open files the look gave (a file open with nothing unsaved and gone from the disk is closed by that look, and may be made again); any other refusal is given as it is. Refuse a broken parse as `BreaksTheParse`. Then the file is open, `NotThereYet`, with steps starting at its version.
- `look_at_the_disk`, for a held file that is `NotThereYet`: nothing at the path is `DiskNow::AsLastSeen`, the file as held; the held text at the path makes it `Version` (today's rule); anything else is `Moved`; a spelling other than its own is `Moved` (Decision 5). It never becomes `Gone`.
- `save_file` uses `write_new` for `NotThereYet` and `write` otherwise. `PathTaken` is `ChangedOnDisk` when nothing was saved before it, else `SavedInPart` with the message `a file has appeared there`.
- `discard_edits` of a `NotThereYet` file closes it before any look at the disk and gives one `FileDeleted`.
- `DiskFiles::write_new` makes the missing folders, writes and syncs the temporary file, hard-links it to the target and removes the temporary file, on every path out. `AlreadyExists` from the link is `PathTaken`. On any other failure of the link it tries `File::create_new` on the target and writes there, removing the target if that write fails.

- [ ] **Step 1: Write the failing tests.** `tests/workspace_create.rs`, in memory, with `NEW = "src/new.rs"` and the text `"fn a() {}\n"` unless said otherwise:
  - `a_new_file_is_open_and_unsaved`: the reply's `file` has position 0, kind `file`, lines `(1, 1)`; `events == [FileCreated { .. }]` with that version and author; `disk.read(NEW)` is `None`; `unsaved_files` is that file with `disk_moved: false`; `nodes` lists `function_item`; `replace_node` on it is accepted; `close_workspace(Refuse)` is refused as `Unsaved`.
  - `save_writes_a_new_file`: `disk.read(NEW)` is the text; one `FileSaved`; nothing unsaved; a replace and a second save work.
  - `a_file_already_there_is_refused`: on the disk; open; created and unsaved; on the disk with bytes that are not UTF-8; open with unsaved edits and gone from the disk. Each is `AlreadyThere`, and the text held or on the disk is unchanged.
  - `a_file_gone_with_nothing_unsaved_can_be_made_again`.
  - `a_text_that_does_not_parse_is_refused`: `"fn a( {"` at `src/new.rs` is `BreaksTheParse` and nothing is open; the same text at `notes.txt` is accepted.
  - `the_text_is_taken_exactly`: `""`, `"\n\n"` and `"a\r\nb"` at `notes.txt` are saved byte for byte.
  - `save_refuses_a_path_taken_since`: `disk.write(NEW, "fn b() {}\n")` after the create: save is `ChangedOnDisk`, `disk.read(NEW)` is still `fn b() {}\n`, `disk_moved` is true. After `disk.delete(NEW)` the save goes through.
  - `save_never_writes_over_a_file_that_appears_meanwhile`: with `appears_at_next_write_new`, save is `ChangedOnDisk` and the disk holds the other program's text. With an earlier file (`src/a.rs`) also unsaved and `file: None`: `SavedInPart { saved: [src/a.rs], file: src/new.rs, message: "a file has appeared there" }`.
  - `the_same_text_appearing_is_a_save`: the disk is given the held text; nothing is unsaved.
  - `discard_drops_a_new_file`: `Ok([FileDeleted { .. }])`; `nodes` is then `NoSuchFile`; nothing unsaved; the disk is untouched. Again with another file at the path: the same reply, and `nodes` reads the disk's.
  - `a_created_file_gone_after_its_save_follows_the_old_rule`: create, save, replace, `disk.delete`: save is `ChangedOnDisk`.

  `tests/workspace_real_disk.rs`:
  - `a_new_file_s_folders_are_made`: `src/deep/er/new.rs`; no folder before the save; after it the text, and no other name in `er`.
  - `a_new_file_through_a_link_is_refused`: `linked/new.rs` is `another_spelling("linked/new.rs", "src/new.rs")`.
  - `a_link_that_leads_nowhere_is_not_written_through`: `src/new.rs` a link to `missing.rs`: the save is `ChangedOnDisk`, `missing.rs` does not exist, and no temporary file is left.
  - `two_new_files_that_are_one_file_on_the_disk` (returns early on a case-sensitive disk, as the existing case test does): create `src/new.rs` and `src/New.rs`, save the first; `unsaved_files` is `Ok` with the second as `disk_moved: true`; `save_file(None)` is `ChangedOnDisk`; its discard is `Ok`; `close_workspace(Refuse)` is `Ok`.

  `tests/cli_replies.rs`: `Discarded` with a `file_deleted` event reads `discarded src/new.rs, which was never saved`.
- [ ] **Step 2:** Run `cargo test --test workspace_create`. Expected: it does not compile, `create_file` being unknown.
- [ ] **Step 3: Implement.** First `LastSeen` in place of `Option<Version>`, with no change of behaviour and the old tests green. Then `NodeLine`'s move. Then `spellbook new command --set feature=workspace --set command=create_file --set "purpose=makes a new file, open and not yet on the disk."` and the rest.
- [ ] **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Workspace: create_file, unsaved until it is saved`.

### Task 3: `insert_node`

**Files:**
- Create: `src/workspace/commands/insert_node.rs`, `src/workspace/queries/file_after.rs`, `src/workspace/internals/domain/{line_facts,unit,insertion}.rs`, `tests/workspace_insert.rs`, `tests/support/clock.rs`, `tests/fixtures/{clock_a,clock_b,system_clock}.rs.txt`
- Modify: `src/workspace/internals/ports/parser.rs`, `src/workspace/internals/adapters/tree_sitter_parser.rs`, `src/workspace/commands/replace_node.rs`, `src/workspace/internals/domain/{held_node,refusal}.rs`, `src/workspace/mod.rs`, `src/protocol/commands/answer.rs`, `src/tool_server/queries/tool_text.rs`, `tests/support/mod.rs`

**Interfaces:**
- Consumes: `NodeLine`, `OpenFile::node_line` of Task 2; `Steps::followed_for_certain`.
- Produces, in `workspace`:

```rust
// commands/insert_node.rs
pub struct InsertNodeRequest { pub file: FilePath, pub beside: Beside, pub text: String, pub author: Author }
pub struct Inserted {
    pub lines: (usize, usize),   // the text's first and last lines, blank lines around it left out
    pub text: String,            // those lines as they landed, indent included, no final line end
    pub nodes: Vec<NodeLine>,    // the outermost new nodes
    pub events: Vec<Event>,
}
pub fn insert_node(workspace: &Workspace, request: &InsertNodeRequest) -> Result<Inserted, Refusal>

// held_node.rs, both re-exported
pub enum Beside { Before(HeldNode), After(HeldNode) }
pub fn short_id(id: &NodeId) -> String                       // "106@5613ed51.76887934"

// refusal.rs
SharesALine { around: NodeId }                               // wire reason: shares_a_line
NothingBesideTheRoot                                         // nothing_beside_the_root

// line_facts.rs, and the parser port
pub struct LineFacts {
    pub leading_kinds: &'static [&'static str],
    /// Starts of comments that belong to what is around them, so they lead nothing.
    pub inner_comment_starts: &'static [&'static str],
    pub separator: Option<char>,
}
fn line_facts(&self, file: &FilePath) -> LineFacts;

// unit.rs
pub struct Unit { pub first_line: usize, pub last_line: usize, pub indent: String }
pub fn unit_of(file: &OpenFile, position: u32, facts: &LineFacts) -> Result<Unit, Refusal>

// queries/file_after.rs: parse, refuse a broken parse, one more step, the events
pub(in crate::workspace) struct FileAfter { pub file: OpenFile, pub map: Option<Arc<Map>>, pub events: Vec<Event> }
pub(in crate::workspace) fn file_after(
    workspace: &Workspace, path: &FilePath, now: FileNow, applied: Applied, author: Author,
) -> Result<FileAfter, Refusal>
```

- `SharesALine` reads "the node shares its line with other code. Replace the node around it, 59@f5742195.64daec3f, instead."; `around` is the node's parent. `NothingBesideTheRoot` reads as in Decision 8. The agent's texts are the same: add both to the arm of `tool_text` that uses `refusal.text()`, where Task 2 put `AlreadyThere`. `tool_text`'s own `short_id` gives way to the one above.

**The rules:**

- `LineFacts` for `.rs`: kinds `attribute_item`, `line_comment`, `block_comment`; inner starts `//!`, `/*!`; separator `,`. Any other file: nothing, nothing, `None`. An inner attribute (`#![allow(…)]`) is of another kind already.
- `unit_of`: the root (Decision 2) is `NothingBesideTheRoot`. The lead is §5.2, over earlier nodes with the same parent, nearest first; use `OpenFile::lines`, which already counts a doc comment that ends with its line end on its own line. Then §5.3: only white space before the unit on its first line, and after the node on its last only white space and at most one separator, else `SharesALine`.
- The order of refusals: `NoSuchFile` and the like; the id (`followed_for_certain`); the root or a shared line; `EmptyText` when the text is empty once trimmed; `BreaksTheParse`.
- Blank lines, for `After`: let *above* be the blank lines directly above the unit, counted only if an earlier sibling ends above the unit's first line, and *below* the same on the other side. The gap is *above*, else *below*, else 0. For `Before` it is *below*, else *above*, else 0.
- The block is `indent` + the trimmed text. `After` puts `gap` line ends, the block, a line end at the start of the line below the unit. `Before` puts the block, a line end, `gap` line ends at the start of the unit's first line. When the unit's last line has no line end, `After` puts a line end, `gap` line ends and the block at the end of the text.
- The line end is the one the unit's last line has, else the one of the file's first line, else `\n`.
- One `Edit::Exact` with an empty range. The new nodes are those inside the inserted bytes whose parent is not.

- [ ] **Step 1: The fixtures.** `clock_a.rs.txt` is `tests/clock.rs` as it is. `clock_b.rs.txt` is it with the text of §2 step 1 put in by hand. `system_clock.rs.txt`, 538 bytes:

```rust
//! The system clock: the real time, read through the clock port.

use std::time::{Duration, SystemTime};

use sorcerer_ide::platform::adapters::system_clock::SystemClock;
use sorcerer_ide::platform::ports::clock::Clock;

/// 1 January 2026, 00:00 UTC, as seconds since the start of 1970.
const START_OF_2026: u64 = 1_767_225_600;

#[test]
fn the_system_clock_gives_a_time_after_this_code_was_written() {
    let clock: &dyn Clock = &SystemClock;

    assert!(clock.now() > SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026));
}
```

  `tests/support/clock.rs` has `CLOCK_PATH`, `CLOCK_A`, `CLOCK_B`, `SYSTEM_CLOCK_PATH`, `SYSTEM_CLOCK` and `AGREE_TEST` (the 274 bytes of §2 step 1, with no final line end).
- [ ] **Step 2: Write the failing tests** in `tests/workspace_insert.rs`. Nodes are given by their position in version A of the fixture.
  - `steps_1_and_2_of_the_example`: `AGREE_TEST` after 113 gives lines `(37, 43)`, `text == AGREE_TEST`, nodes `185@6710f452.0010e6bb attribute_item (37, 37)` and `188@6710f452.27c6dc82 function_item (38, 43)`, one `FileChanged` from `f5742195` to `6710f452` by the author; the file is `CLOCK_B`, 1,749 bytes, 258 nodes; node 234 is on lines 46 to 50 with hash `88cb94e6`. Then `create_file` of `SYSTEM_CLOCK` gives `0@6c751d0e.4671137c`, lines `(1, 16)`, 67 nodes.
  - `ids_after_an_insert`: after that insert, `replace_node` on `188@f5742195.88cb94e6` is accepted; on `0@f5742195…` it is `NodeChanged`.
  - `where_an_insert_lands`, a table of (file, node, side, text, whole file after). For `clock_a`, compare with the fixture plus the given bytes at the given offset:

| in | beside | bytes put in |
|---|---|---|
| `clock_a` | after 18, the third `use` | `use std::fmt;\n` at 264 |
| `clock_a` | after 8, the first `use` | `\nuse std::fmt;\n` at 208 |
| `clock_a` | before 8 | `use std::fmt;\n` at 188 |
| `clock_a` | before 188, above its `#[test]` | `fn x() {}\n\n` at 1,267 |
| `clock_a` | after 188, the last node | `\nfn x() {}\n` at 1,473 |

  and, written out whole, with `fn c() {}` as the text:

| file | beside | file after |
|---|---|---|
| `impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n` | after `a` | `impl D {\n    fn a() {}\n\n    fn c() {}\n\n    #[inline]\n    fn b() {}\n}\n` |
| the same | before `a` | `impl D {\n    fn c() {}\n\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n` |
| the same | before `b` | as after `a` |
| the same | after `b` | `impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n` |
| `impl D {\n    fn a() {}\n}\n` | after `a`, an only child | `impl D {\n    fn a() {}\n    fn c() {}\n}\n` |
| `fn a() {}\n// why\n\nfn b() {}\n` | before `b`: a blank line ends the lead | `fn a() {}\n// why\n\nfn c() {}\n\nfn b() {}\n` |

  - `a_variant_goes_in_with_its_comma`: `enum E {\n    /// One.\n    A,\n    B,\n}\n`, text `/// Three.\n    C { x: u8 },` after `B`, gives `…    B,\n    /// Three.\n    C { x: u8 },\n}\n`.
  - `a_comment_after_code_leads_nothing`: `fn a() {\n    let x = 1; // why\n    let y = 2;\n}\n`, `let z = 3;` before `let y`: it lands between the two lines. After `let x`: `SharesALine`.
  - `an_inner_doc_comment_is_not_a_lead`: `//! Doc.\nuse a::b;\n`, `use c::d;` before the `use` lands on line 2.
  - `after_a_doc_comment_keeps_its_id`: `fn x() {}` after node 2 of `clock_a` (a `//!` line): the A id of node 2 still reads as node 2 with the same hash (Decision 1).
  - `a_node_that_shares_its_line`: node 61 (`u64`) is `SharesALine` with `around` at 59, and the text of the refusal is the one above, word for word.
  - `nothing_beside_the_root`: nodes 0 and 1 of `clock_a`; node 0 of `notes.txt`; node 0 of a Rust file that does not parse.
  - `a_changed_node_is_still_a_place`: 113 replaced by a function of the same name with another body, then an insert after its A id: accepted, below the new body.
  - `a_node_gone_or_guessed_is_refused`: gone after its replace by two functions of other names; and, with a change of the file on the disk that leaves its bytes alone, `ReadAgain(ChangedOutside)`.
  - `text_that_is_refused`: `" \n "` is `EmptyText`; `fn (` is `BreaksTheParse`. The file, its version and `unsaved_files` are as before.
  - `white_space_at_the_ends_is_dropped`: `\n\n      fn c() {}\n\n` lands as `fn c() {}` does.
  - `the_reply_shows_the_text_as_it_landed`: `fn c() {\n    1\n}` after `a` of the first `impl`: `text == "    fn c() {\n    1\n}"`, lines `(4, 6)`.
  - `after_the_last_node_of_a_file_with_no_final_line_end`: `fn a() {}\n\nfn b() {}` becomes `fn a() {}\n\nfn b() {}\n\nfn c() {}`.
  - `a_file_with_crlf_gets_crlf`: `fn a() {}\r\n\r\nfn b() {}\r\n`, after `b`, becomes that plus `\r\nfn c() {}\r\n`.
  - `a_disk_change_comes_first_in_the_events`: a file listed again after a change on the disk while open: two events, the disk's first.
  - `beside_every_node_of_a_real_file`: for `clock_a` and `VERSION_A`, every position and both sides, each on a fresh workspace, text `// marker`: it is `SharesALine`, `NothingBesideTheRoot`, or `Ok`, and then taking the inserted lines and the blank lines put with them out again gives the file back, and the node's first id still reads with the same hash. At least 40 of `clock_a`'s inserts are `Ok`, so the test cannot pass by refusing everything.
- [ ] **Step 3:** Run `cargo test --test workspace_insert`. Expected: it does not compile, `insert_node` being unknown.
- [ ] **Step 4: Implement.** First take `file_after` out of `replace_node.rs`, with the old tests green (`spellbook new query`, then narrow it to `pub(in crate::workspace)` as `file_now` is). Then the port, the domain files and the command (`spellbook new command … --set command=insert_node --set "purpose=puts new code beside a node, on lines of its own."`).
- [ ] **Step 5:** Run the full check list. Expected: PASS.
- [ ] **Step 6:** Commit `Workspace: insert_node, beside a node and its lead`.

### Task 4: The protocol and the command line

**Files:**
- Modify: `src/protocol/{messages,commands/answer}.rs`, `src/cli/queries/{request_of_arguments,reply_text}.rs`, `src/main.rs`
- Test: `tests/protocol_answer.rs`, `tests/cli_requests.rs`, `tests/cli_replies.rs`, `tests/program.rs`

**Interfaces:**
- Consumes: `create_file`, `insert_node`, `Beside`.
- Produces:

```rust
// messages.rs, snake_case as the rest
Request::InsertNode { file: String, beside: WireBeside, text: String }
Request::CreateFile { file: String, text: String }
pub enum WireBeside { Before(WireNode), After(WireNode) }     // {"after":{"position":113,…}}
Answer::Inserted { lines: (usize, usize), text: String, nodes: Vec<WireNodeLine>, events: Vec<WireEvent> }
Answer::Created { file: WireNodeLine, events: Vec<WireEvent> }

// request_of_arguments.rs: main.rs reads standard input and asks this for the request to send
pub fn request_with_input(request: Request, input: &str) -> Request
```

- `request_with_input` puts the input in the request's `text`: through `new_text_of_standard_input` for `ReplaceNode`, exactly for `InsertNode` and `CreateFile` (Decision 10); any other request is given back as it is. `with_new_text` in `main.rs` is left with the reading.
- The commands, with the help an agent or a person sees:
  - `insert <file> (--before <node> | --after <node>)`: `Put the standard input beside a node, on lines of its own.` Exactly one of the two, by a required clap group.
  - `create <file>`: `Make a new file from the standard input; it is not on the disk until it is saved.`
- The replies, in the same words as the tools' (Task 5):

```
inserted at lines 37-43, not saved. The new nodes:
185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]
188@6710f452.27c6dc82  function_item  lines 38-43  fn two_fixed_clocks_set_to_one_time_agree() {
as it landed:
#[test]
fn two_fixed_clocks_set_to_one_time_agree() {
…
```

```
created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)
```

  With no new nodes the first line ends at `not saved.` One line is `(1 line)`.

- [ ] **Step 1: Write the failing tests:**
  - `protocol_answer`: `insert_node_reaches_insert_node` and `create_file_reaches_create_file` (each reply's fields, the author `person`, and that `SaveFile` then writes it); `the_three_new_refusals` (`already_there`, `shares_a_line`, `nothing_beside_the_root`, with the workspace's texts); both requests and a `WireBeside` through JSON and back; a `bad_node` in `beside`.
  - `cli_requests`: `insert_after_a_node`, `insert_before_a_node`, `insert_needs_one_place` (neither and both are usage errors), `create_a_file` (from `/r/src`, `new.rs` is `src/new.rs`), all with `stdin_needed: true`; `each_request_takes_its_input` (`"x\n"` gives `x` for a replace, `x\n` for the other two).
  - `cli_replies`: the two replies above, whole; one with no nodes; `(1 line)`.
  - `program`: `a_file_made_and_added_to_at_the_command_line`: in a temporary repository `create`, `status`, `insert --after`, `save`, then the bytes on the disk.
- [ ] **Step 2:** Run the four test files. Expected: they do not compile.
- [ ] **Step 3:** Implement. **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Protocol and command line: insert and create`.

### Task 5: The two tools

**Files:**
- Modify: `src/tool_server/internals/domain/tool.rs`, `src/tool_server/commands/{call_tool,answer_message,serve_tools}.rs`, `src/tool_server/queries/{tool_text,tools_of_session}.rs`
- Test: `tests/tool_server_calls.rs`, `tests/tool_server_messages.rs`, `tests/tool_server_sessions.rs`

**Interfaces:**
- Consumes: as Task 4.
- Produces: `Tool::InsertNode` (`insert_node`: `file`, `before`, `after`, `text`; `file` and `text` required) and `Tool::CreateFile` (`create_file`: `file`, `text`, both required). `Tool::ALL` has seven, in the order `nodes`, `read_node`, `replace_node`, `insert_node`, `create_file`, `save_file`, `unsaved_files`. `ToolOutcome::{Inserted(Inserted), Created { file: FilePath, created: Created }}`. `ArgumentFault::NotOnePlace`. `argument_description` becomes a method, `fn argument_description(self, argument: &str) -> &'static str`, since `text` now means a different thing in each tool.

The words, exactly:

- `insert_node`: "Put new code beside a node, on lines of its own: give the id of the node as `after` or `before`. A node's doc comment and attributes count as part of it. The first line is indented for you; every other line stands as given. The change is not on the disk until `save_file`."
- `create_file`: "Make a new file with `text`, exactly as given. It is refused if a file is already there. The file is not on the disk until `save_file`, which makes any missing folders."
- `before`: "The whole id of the node to put the text above, as `nodes` gives it. Give this or `after`, not both." `after`: the same with "below" and "`before`".
- `text`, for `insert_node`: "The new code. Where the lines around it end with a comma, end it with one too." For `create_file`: "The file's whole text. It may be empty." For `replace_node`: as today.
- `file`, for `create_file`: "The new file's path from the repository's root, such as src/new.rs."
- `NotOnePlace`: "`insert_node` needs one place: give either `before` or `after`."
- The instructions: after the `replace_node` line, a line "New code goes in with `insert_node`, beside a node whose id you read, or with `create_file`."; and the line that starts "A change" becomes "A change, or a new file, is not on the disk until `save_file`. Save before you run anything that reads the file, and before you change it with another tool."

- [ ] **Step 1: Write the failing tests:**
  - `tool_server_calls`: `steps_1_and_2_through_the_tools` (both replies whole, as in Task 4; the events by `session 1`; then `save_file` on each and the disk's bytes); `one_place_is_needed` (neither, both); `null_beside_a_real_place_is_absent`; `a_place_that_is_not_an_id` (`NotANodeId`'s text); `the_new_refusals_in_words` (the three texts); the empty text of Decision 9. `ALL_FIVE` becomes `ALL_TOOLS`, with seven names, here and in the two other files.
  - `tool_server_messages`: the instructions and descriptions above, word for word; the schema of `insert_node` with its four descriptions and `"required": ["file", "text"]`.
- [ ] **Step 2:** Run the three test files. Expected: they do not compile.
- [ ] **Step 3:** Implement: `Given::node()` and the two places share one reader of an id. **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Tool server: insert_node and create_file`.

### Task 6: The repository in step, the measurement, the hand run

**Files:**
- Create: `docs/measurements/2026-12-24-missing-edits.md`, `docs/reports/2026-12-24-missing-edits-1.md`
- Modify: `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`, `docs/architecture.md`, `.sorcerer/scry.toml` where they name the tools or what the core cannot do; the spec
- Test: `tests/program.rs`

- [ ] **Step 1:** `an_agent_makes_a_file_and_adds_a_test`, in `tests/program.rs`: serve a temporary repository that holds `CLOCK_A` at `tests/clock.rs`; through `sorcerer-ide tools`, steps 1 and 2 of the example and two saves; the disk holds `CLOCK_B` and `SYSTEM_CLOCK`. Run it 20 times in a row; all PASS.
- [ ] **Step 2: The documents.** `CLAUDE.md`: new functions and new files now go through the core; the ordinary file tools are left for deleting, renaming, and changing files that are not Rust; an agent does not run `insert` or `create` from a shell. `docs/architecture.md`: the seven tools; what the workspace last saw on the disk, as three states; a unit and its lead; how a new file is written. The spec: part 1 built, and Decisions 2 to 9 written into the sections they touch.
- [ ] **Step 3: The measurement** (§7): release build; the core serving a clone of this repository; a throwaway script starts `sorcerer-ide tools` and times 100 `insert_node` calls on `src/kernel/kept.rs` (1,172 lines, 6,320 nodes), each putting `// marker` after the same function by the id first read, from the line written to the line read. Record p50, p90, p99, the machine and the build. There is no budget. Part 2 adds `delete_node` to the page.
- [ ] **Step 4: A dry run**, by the builder: the installed Claude Code in print mode (`--model haiku`) on a clone in a folder made by `mktemp -d` (it does not read a project's `CLAUDE.md` from its own scratchpad folder), asked for steps 1 and 2 of the example. Put right whatever stops it.
- [ ] **Step 5: The report:** what was built, the dry run, the measurement, each Decision the build changed, any new gap in spellbook's generators.
- [ ] **Step 6:** The full check list. Commit `Missing edits, part 1: the repository in step`.
- [ ] **Step 7: CHECKPOINT: the hand run, by the maintainer**, one command to a line:
  1. `cargo install --path .`
  2. in one terminal, `sorcerer-ide serve`;
  3. in another, `claude`, and ask: "With the sorcerer tools only: in tests/clock.rs, add a test after the second one that two fixed clocks set to one time agree. Then make tests/system_clock.rs with a copy of the system clock's test. Save both.";
  4. `cargo test --test clock --test system_clock`: 4 and 1 pass;
  5. `sorcerer-ide stop`, `git checkout -- tests/clock.rs`, `rm tests/system_clock.rs`; `git status` is clean.

  Write what was seen into the report. Then the whole-branch review.

---

## Self-review notes

- **Spec coverage, part 1:** §5.2, §5.3 (inserting) and §5.4 → Task 3; §5.6 → 2; §5.9 (`spelling`) → 1, (`write_new`, three states, folders) → 2, (`remove`, `rename`) → part 2; §5.10 → 2 and 3; §5.12 → 4 and 5; §7 → each task's tests, the measurement in 6; §8's hand run → 6. §5.2's rows for other languages come with their grammars, in part 3.
- **The property test of §7** deletes and puts back, so it waits for part 2. `beside_every_node_of_a_real_file` stands in for it here.
- **Not covered by a test:** the fallback for a disk without hard links (Decision 7).
