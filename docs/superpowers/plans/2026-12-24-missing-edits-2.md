# Missing Edits, Part 2: `delete_node`, `delete_file` and `rename_file` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person or a coding agent can delete a node, delete a file and rename a file through the core, so the whole example of the spec (§2) works.

**Architecture:** Three new commands of `workspace`, each one request of `protocol`, one command of `cli` and one tool of `tool_server`. A delete is one exact edit over whole lines, worked out by a pure function in the domain from the same `Unit` that `insert_node` uses. The `files` port learns to remove a file and to rename one without ever replacing another. The kernel does not change.

**Tech Stack:** Rust 1.100 (edition 2024). No dependency added.

**Spec:** `docs/superpowers/specs/2026-12-24-missing-edits-design.md`, part 2 of section 8. Read it first; "§" numbers below refer to it. Part 1 is built: [its report](../../reports/2026-12-24-missing-edits-1.md) says where it differs from its plan.

## Global Constraints

- Read `CLAUDE.md` first. "How the code reads" applies to every function; doc comments need a worked example; British spelling, plain words. `mod.rs` files hold declarations only.
- New commands are made with `spellbook new command --set feature=workspace --set command=… --set "purpose=…"`, then filled in. Module lines in regions are written by `spellbook sync`, never typed.
- Every commit passes `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `spellbook check` and `spellbook sync --check` ("the full check list" below), and is signed off (`git commit -s`). Stage files by name.
- No I/O outside adapters and `src/main.rs`. No rule about code in `tool_server`, `protocol` or `cli`.
- **The kernel does not change.** If it seems to need to, stop and ask the maintainer (§5.1).
- Only `tests/*_real_disk.rs`, `tests/*_unix_socket*.rs`, `tests/core_sockets.rs` and `tests/program.rs` touch the disk, each test in its own `tempfile::TempDir`. No test sleeps or calls a model.
- `tests/clock.rs` must not change: the hand run uses its ids.
- The code must still build and pass on Windows.
- Nothing private in the repository: no local paths, no personal names.
- Where a number here disagrees with what the code produces, stop and report it. The ids, lines, byte counts and "file after" results of Tasks 1 and 2 were produced by a throwaway program on commit `df998bc`.

## Review Focus

1. **An agent deletes the file with an id from before its own edits.** `0@…` names an older text, so the delete is refused as changed, and the file stays. Test in Task 3 (`an_id_from_before_an_edit_is_refused`).
2. **A rename that changes only the case of a folder** (`src/Deep/a.rs` to `src/deep/a.rs`) on a disk that ignores case. The system reports success and changes nothing, so the core must refuse. Test in Task 4 (`a_folder_s_case_is_not_changed`).
3. **A rename onto a link that leads to the file itself.** It must not count as a change of case. Test in Task 4 (`a_link_to_the_file_is_taken`).
4. **A delete or rename the disk refuses** (a folder that may not be written). The file stays open under its old name with its unsaved edits. Tests in Tasks 3 and 4.
5. **A rename to a name of another language**, such as `notes.txt` to `notes.rs`, when the text is not Rust. It is allowed, and the file then has one node. Test in Task 4 (`a_name_of_another_language_is_parsed_again`).

## Decisions this plan makes (open to overrule)

1. **A comment after a node on its last line belongs to the node's unit.** Part 1 left this to be settled here. `a: u8, // why` was refused on both sides as sharing its line; now a delete takes the comment too, and an insert after `a` goes below the line. One comment only, on one line, with at most the separator before it: `let x = 1; /* b */ // c` and a comment that runs on to the next line are still `SharesALine`. The comment is not checked by id, as a lead is not; the reply shows it. An attribute there never counts, since it applies to the next item. The kinds that trail are one more fact from the parser port.
2. **A delete whose id is of a node inside the file is a fourth new refusal in `delete_file`**, `NodeInsideTheFile`. §5.7 takes "the file's own node" and does not say what another id gives. Without the refusal, an agent that mixes up `delete_node` and `delete_file` loses the file.
3. **A rename holds the new name with an empty file, then renames over that** (`File::create_new`, then `rename`). `create_new` fails when anything is there, so nothing is ever replaced. It is one way for every disk, with no fallback. The cost is that a crash between the two leaves an empty file at the new name; the old file is whole.
   *Overruled during the build (ruling R7): a rename links the file to its new name and then removes the old one, and this way stays only as the fallback. See [the report](../../reports/2026-12-24-missing-edits-2.md).*
4. **A change of case is only for the file's own name, with the same folders.** A new path whose folders differ in case is refused as `AnotherSpelling`, as every command does.
5. **The steps are kept when the text gives the same nodes under the new name**, worked out by parsing it again. So no port has to say whether two names share a grammar. The cost is one parse for each rename of an open file.
6. **A file that is not UTF-8 cannot be renamed**, open or not: files that are not text are a non-goal (§3).
7. **A deleted last line leaves the file with a line end**, even if the file had none: whole lines are removed, each with its line end, and the one above keeps its own.
8. **Texts.** "The new text would leave the file with a parse error" becomes "the change would leave…", since a delete has no new text. To an agent, "changed on disk since it was opened, so it was not saved" becomes "…, so nothing was done". `NothingBesideTheRoot` gets the words about deleting, naming `delete_file` to an agent and `delete-file` at the command line.
9. **Open issues #2, #5 and #9 are not touched.** `rename_file` does not free a file stuck by #2, as the old name is refused before the rename is looked at.

**A known limit that a delete makes worse, for the maintainer to know.** A blank line ends the lead, also under an attribute (§5.2). With `#[test]`, a blank line, `fn a() {}` and then `fn b() {}`, deleting `a` leaves `#[test]` above `b`, which becomes a test. The file parses, and the reply shows only `a`. This plan builds the rule as it stands, with a test that states the case. rustfmt leaves such a blank line, and clippy's `empty_line_after_outer_attr` flags it.

**What the trial showed.** Deleting every node (or an even sample of about 400) of 156 Rust files of this repository: 4,882 deletes made, no id outside the edit lost, no blank line doubled or left at the start or end of a block. 74 were refused as breaking the parse, as they should be. 2,752 of the texts were put back beside a neighbour: 2,710 gave the same code in the same order and 42 were refused because the neighbour shares its line.

---

## File structure

```
src/workspace/
  commands/delete_node.rs            the delete_node command
  commands/delete_file.rs            the delete_file command
  commands/rename_file.rs            the rename_file command
  internals/domain/
    spacing.rs                       the blank lines beside a unit, moved out of insertion.rs
    deletion.rs                      the whole lines a delete removes
tests/
  workspace_delete.rs  workspace_delete_file.rs  workspace_rename.rs
  fixtures/{clock_c,clock_d}.rs.txt
```

Changed: `workspace`'s `unit.rs`, `insertion.rs`, `line_facts.rs`, `open_file.rs`, `file_path.rs`, `author.rs`, `refusal.rs`, both files adapters, the parser adapter, `main.rs`; `protocol/{messages,commands/answer}.rs`; both `cli` queries; `tool_server`'s `tool.rs`, `call_tool.rs`, `tool_text.rs`, `answer_message.rs`, `serve_tools.rs`.

**Before Task 1:** branch `missing-edits-2` from `main` once part 1 is merged (from `missing-edits-1` if it is not); commit this plan on it.

---

### Task 1: A comment after a node on its line belongs to its unit

**Files:**
- Create: `src/workspace/internals/domain/spacing.rs`
- Modify: `src/workspace/internals/domain/{unit,insertion,line_facts}.rs`, `src/workspace/internals/adapters/tree_sitter_parser.rs`, the spec (§5.2, §5.3)
- Test: `tests/workspace_insert.rs`

**Interfaces:**
- Produces:

```rust
// line_facts.rs: Rust has "line_comment" and "block_comment"; the default is none
pub trailing_kinds: &'static [&'static str],      // a new field of LineFacts

// unit.rs: a new field of Unit; last_line is the last line of this node
pub bottom: u32,                                  // the comment after the node, or the node itself

// spacing.rs, moved from insertion.rs and taking the unit alone
pub fn blank_lines_above(file: &OpenFile, unit: &Unit) -> Option<usize>   // None: no neighbour there
pub fn blank_lines_below(file: &OpenFile, unit: &Unit) -> Option<usize>
```

**The rule:** after the node on its last line stands nothing but white space and at most one separator, as today; or the next sibling is of a trailing kind, is on that one line only, has only white space and at most one separator between the node and it, and has only white space after it. Anything else is `SharesALine`. The neighbour below a unit is counted from `bottom`, so a node's own comment is not its neighbour. A `///` comment's bytes hold its line end, so the line's end can be the comment's own end.

- [ ] **Step 1: Change and add the tests** in `tests/workspace_insert.rs`:
  - `a_lead_of_a_node_that_shares_its_line_is_refused` becomes `a_lead_stands_for_its_node_with_the_comment_after_it`. In `fn a() {\n    // About b.\n    let b = 2; // why\n}\n`, `let c = 3;` before `// About b.` gives `fn a() {\n    let c = 3;\n    // About b.\n    let b = 2; // why\n}\n`; after it, `…    let b = 2; // why\n    let c = 3;\n}\n`.
  - `a_comment_after_code_leads_nothing`: the refused case at its end becomes `let z = 3;` after `let x = 1;` in the text with two comments (`/* b */ // c`), which is still `SharesALine`.
  - `a_comment_after_a_node_goes_with_it`, a table:

| file | text and place | file after |
|---|---|---|
| `struct S {\n    a: u8, // why\n    b: u8,\n}\n` | `c: u8,` after `a` | `struct S {\n    a: u8, // why\n    c: u8,\n    b: u8,\n}\n` |
| `fn a() {\n    let w = 0;\n\n    let x = 1; // why\n}\n` | `let v = 5;` before `let x` | `fn a() {\n    let w = 0;\n\n    let v = 5;\n\n    let x = 1; // why\n}\n` |
| the same | `let v = 5;` after `let x` | `fn a() {\n    let w = 0;\n\n    let x = 1; // why\n\n    let v = 5;\n}\n` |

  - `a_comment_that_runs_on_shares_the_line`: in `struct S {\n    a: u8, /* one\n    two */\n    b: u8,\n}\n`, after `a` is `SharesALine`.
  - `the_comment_after_a_node_is_not_a_place`: beside the `// why` of the first row is `SharesALine`.
- [ ] **Step 2:** Run `cargo test --test workspace_insert`. Expected: the first and third FAIL with `SharesALine`; the others PASS.
- [ ] **Step 3: Implement**, moving the two blank-line functions with `is_blank` first, the old tests green.
- [ ] **Step 4:** Write the rule into §5.2 (the table gains the kinds that trail) and §5.3.
- [ ] **Step 5:** Run the full check list. Expected: PASS.
- [ ] **Step 6:** Commit `Workspace: a comment after a node belongs to its unit`.

### Task 2: `delete_node`

**Files:**
- Create: `src/workspace/commands/delete_node.rs`, `src/workspace/internals/domain/deletion.rs`, `tests/workspace_delete.rs`, `tests/fixtures/{clock_c,clock_d}.rs.txt`
- Modify: `src/workspace/internals/domain/{open_file,refusal}.rs`, `src/workspace/commands/replace_node.rs`, `src/tool_server/queries/tool_text.rs`, `tests/support/{clock,mod}.rs`, and the tests that hold the old texts of Decision 8 (`protocol_answer`, `workspace_insert`, `tool_server_calls`)
- Test: `tests/workspace_delete.rs`

**Interfaces:**
- Consumes: `Unit`, `unit_of`, `blank_lines_above`, `blank_lines_below` of Task 1; `file_after`; `Steps::check`.
- Produces:

```rust
// commands/delete_node.rs
pub struct DeleteNodeRequest { pub file: FilePath, pub node: HeldNode, pub author: Author }
pub struct Deleted {
    pub lines: (usize, usize),   // the unit's lines, in the version before; blank lines left out
    pub text: String,            // those lines as they stood, indent included, no final line end
    pub events: Vec<Event>,
}
pub fn delete_node(workspace: &Workspace, request: &DeleteNodeRequest) -> Result<Deleted, Refusal>

// deletion.rs
pub struct Deletion { pub lines: (usize, usize), pub text: String, /* and the byte range to remove */ }
impl Deletion {
    pub fn of(file: &OpenFile, unit: &Unit) -> Deletion
    pub fn applied_to(&self, text: &Text) -> Applied      // one Edit::Exact with an empty text
}

// open_file.rs, on OpenFile, shared with replace_node: the position of the node `held` names when
// Steps::check says Same; NodeChanged with the node now when it says Changed; else its refusal
pub fn unchanged_node(&self, held: &HeldNode) -> Result<u32, Refusal>
```

**The rules:**

- The order of refusals: the look's own (`NoSuchFile` and the like); the id (gone, changed, read again); the root or a shared line; `BreaksTheParse`.
- `unit_of` is asked about the node named, not `node_led_by`: an attribute or a comment that leads can be deleted alone.
- The blank lines that go too. Let *up* and *down* be the blank lines directly above and below the unit, whatever is beyond them, and a *neighbour* be as `spacing.rs` has it. *Up* go when there is no neighbour below, or when there are neighbours on both sides and *down* is not 0. *Down* go when there is no neighbour above. So an only child takes both.
- Texts (Decision 8), whole:
  - `Refusal::text` for `NothingBesideTheRoot`: "nothing can be put beside a file's root, or deleted in its place. Give a node inside it; to change the whole file, replace the file's own node; to delete the file, use `delete-file`." An agent reads the same with `delete_file`, so `tool_text` gets an arm of its own for it.
  - `BreaksTheParse`: "the change would leave the file with a parse error." An agent reads that and " Nothing was changed."

- [ ] **Step 1: The fixtures.** `clock_c.rs.txt` is `clock_b.rs.txt` without lines 44 to 50; `clock_d.rs.txt` is that without line 9. In `tests/support/clock.rs`: `CLOCK_C`, `CLOCK_D`.
- [ ] **Step 2: Write the failing tests** in `tests/workspace_delete.rs`, with the helpers of `workspace_insert.rs` that they need:
  - `steps_3_and_4_of_the_example`: `AGREE_TEST` put after 113; then `188@f5742195.88cb94e6` deleted gives lines `(45, 50)`, the 6 lines of §2 step 3 as `text`, and one `FileChanged` from `6710f452` to `21a77f4e` by the author. The file is `CLOCK_C`: 43 lines, 1,542 bytes, 231 nodes. Then `36@f5742195.92a6b6e9` gives lines `(9, 9)` and the `use` line; the file is `CLOCK_D`, version `9b0ae4ec`: 42 lines, 1,477 bytes, 221 nodes, and the second test is `103@9b0ae4ec.5ba67b5e`. Nothing is on the disk.
  - `what_a_delete_leaves`, a table. `D` is `impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n`.

| file | deleted | file after |
|---|---|---|
| `D` | `fn a` | `impl D {\n    #[inline]\n    fn b() {}\n\n    fn c() {}\n}\n` |
| `D` | `fn b` | `impl D {\n    fn a() {}\n\n    fn c() {}\n}\n` |
| `D` | `fn c` | `impl D {\n    fn a() {}\n\n    #[inline]\n    fn b() {}\n}\n` |
| `D` | `#[inline]`, alone | `impl D {\n    fn a() {}\n\n    fn b() {}\n\n    fn c() {}\n}\n` |
| `impl D {\n\n    fn a() {}\n\n}\n` | `fn a`, an only child | `impl D {\n}\n` |
| `use a;\nuse b;\n\nfn c() {}\n` | `use b;` | `use a;\n\nfn c() {}\n` |
| `use a;\n\nfn c() {}\n` | `use a;` | `fn c() {}\n` |
| `//! Doc.\n\nuse a;\n\nfn c() {}\n` | `use a;` | `//! Doc.\n\nfn c() {}\n` |
| `fn a() {}\n\n\n\nfn b() {}\n\n\nfn c() {}\n` | `fn b` | `fn a() {}\n\n\nfn c() {}\n` |
| `fn a() {}\n\nfn b() {}` | `fn b` | `fn a() {}\n` |
| `fn a() {}\r\n\r\nfn b() {}\r\n\r\nfn c() {}\r\n` | `fn b` | `fn a() {}\r\n\r\nfn c() {}\r\n` |
| `fn a() {}\n` | `fn a` | the empty text |
| `enum E {\n    /// One.\n    A,\n    B,\n}\n` | `A` | `enum E {\n    B,\n}\n` |
| `struct S {\n    a: u8, // why\n    b: u8,\n}\n` | `a: u8` | `struct S {\n    b: u8,\n}\n` |
| `#[test]\n\nfn a() {}\n\nfn b() {}\n` | `fn a` (the known limit) | `#[test]\n\nfn b() {}\n` |

  - `the_reply_shows_all_that_went`: for the `struct S` row, `text == "    a: u8, // why"` and lines `(2, 2)`; for `A` of `enum E`, `"    /// One.\n    A,"` and `(2, 3)`.
  - `a_node_that_shares_its_line_is_refused`: node 61 of `clock_a` (`u64`), naming 59; `fn a() {} fn b() {}`; the `// why` after a field.
  - `the_root_is_refused`: nodes 0 and 1 of `clock_a`; node 0 of `notes.txt`; the text of the refusal, word for word.
  - `a_delete_that_breaks_the_parse_is_refused`: the `2` of `fn a() -> u8 {\n    1 +\n        2\n}\n`.
  - `a_changed_gone_or_guessed_node_is_refused`: `NodeChanged` after a replace inside it, with the node as it is now; `NodeGone` when the same id is sent twice; `ReadAgain(ChangedOutside)` after a change on the disk that leaves its bytes alone.
  - `a_refused_delete_changes_nothing`: after each refusal above, the text, the version and `unsaved_files` are as before.
  - `ids_after_a_delete`: with 113 deleted from `clock_a`, `replace_node` by the A id of 188 is accepted, and by `0@f5742195…` is `NodeChanged`.
  - `every_node_of_a_real_file_deleted_and_put_back`: for `clock_a` and `VERSION_A`, each node in a fresh workspace. It is `SharesALine`, `NothingBesideTheRoot` or `Ok`, with 28 `Ok` in each file. After an `Ok`: every node on lines outside the deleted ones still reads by its first id with the same hash; no blank line is doubled, and none is at the start or end of the file or of a `{}` block. Then, unless the node is of a leading kind, its text goes back `after` the nearest sibling above it, or `before` the nearest below: the lines, trimmed and without the blank ones, are those of the first file. The parents come from a parse with `tree_sitter` in the test.
  - `a_random_unit_deleted_and_put_back`, with `proptest`: the same check for a random node of `include_str!("../src/workspace/internals/domain/refusal.rs")`; the put-back may be refused as `SharesALine`, and the delete as `BreaksTheParse`.
- [ ] **Step 3:** Run `cargo test --test workspace_delete`. Expected: it does not compile, `delete_node` being unknown.
- [ ] **Step 4: Implement.** First `unchanged_node`, taken out of `replace_node.rs` with the old tests green. Purpose for the generator: `removes a node, with its lead and the lines they stand on.`
- [ ] **Step 5:** Run the full check list. Expected: PASS.
- [ ] **Step 6:** Commit `Workspace: delete_node, with its lead and its lines`.

### Task 3: `delete_file`

**Files:**
- Create: `src/workspace/commands/delete_file.rs`, `tests/workspace_delete_file.rs`
- Modify: `src/workspace/internals/ports/files.rs`, both files adapters, `src/workspace/internals/domain/{author,refusal}.rs`, `src/protocol/commands/answer.rs`, `src/tool_server/queries/tool_text.rs`
- Test: `tests/workspace_delete_file.rs`, `tests/workspace_real_disk.rs`

**Interfaces:**
- Consumes: `unchanged_node` of Task 2; `Event::FileDeleted`, `OpenFiles::without`.
- Produces:

```rust
// commands/delete_file.rs
pub struct DeleteFileRequest { pub file: FilePath, pub node: HeldNode, pub author: Author }
pub fn delete_file(workspace: &Workspace, request: &DeleteFileRequest) -> Result<Vec<Event>, Refusal>

// ports/files.rs: a file already gone is Ok; a link is taken away itself, never what it leads to
fn remove(&self, file: &FilePath) -> Result<(), String>;

// refusal.rs; wire reason: node_inside_the_file
NodeInsideTheFile { file: FilePath }
```

- `NodeInsideTheFile` reads, at the command line: "the node is inside {file}. To delete the node, use `delete`; to delete the file, give its own node, which `nodes {file} --kind file` lists." To an agent: "that node is inside {file}. To delete the node, use `delete_node`; to delete the file, give its own node: call `nodes` with kind `file`."

**How it works:** look at the disk; refuse `ChangedOnDisk` when `now.disk` is not `AsLastSeen`; then a position other than 0; then the id, with `unchanged_node`. Remove the file from the disk, unless it is not there yet. A disk that refuses is `Disk`, and the file stays open. Then close it. The events are the change taken in by the look, if any, then one `FileDeleted` with the version held.

- [ ] **Step 1: Write the failing tests.** `tests/workspace_delete_file.rs`, in memory:
  - `a_file_is_deleted_at_once`: a file on the disk, not open: `disk.read` is then `None`, the events are one `FileDeleted` with its version and author, `nodes` is `NoSuchFile`, nothing is unsaved.
  - `unsaved_edits_do_not_stop_it`: after a replace, with the id `0@…` of the text now.
  - `an_id_from_before_an_edit_is_refused`: `NodeChanged`; the disk and the text held are as before.
  - `a_file_never_saved_is_only_closed`: `create_file`, then `delete_file` with the id its reply gave (`0@6c751d0e.4671137c` for `SYSTEM_CLOCK`): `FileDeleted`, nothing unsaved, and the file can be made again.
  - `a_node_inside_the_file_is_refused`: node 1 and node 113 of `clock_a` are `NodeInsideTheFile`; the file is there.
  - `a_disk_that_moved_is_for_the_person`: under unsaved edits, the disk rewritten, then deleted; and a new file whose path is taken. Each is `ChangedOnDisk`, and nothing changes.
  - `a_disk_change_comes_first_in_the_events`: a file open and saved, changed on the disk, listed again, deleted by the new id: two events, the disk's first.
  - `no_such_file_and_not_utf8`: `NoSuchFile`; `NotUtf8` for bytes that are not text.
  - `a_file_that_does_not_parse_can_be_deleted`: its one node is node 0.

  `tests/workspace_real_disk.rs`:
  - `a_deleted_file_leaves_its_folder`: `src/a.rs` is gone and `src` is there.
  - `a_file_in_a_folder_that_may_not_be_written_stays`: the folder at `0o555`: `Disk`; the file is on the disk, and open with its unsaved edit.
  - `a_file_deleted_through_a_link_is_refused`: `linked/a.rs` is `another_spelling("linked/a.rs", "src/a.rs")` and `src/a.rs` is there.
- [ ] **Step 2:** Run `cargo test --test workspace_delete_file`. Expected: it does not compile.
- [ ] **Step 3:** Implement. Purpose for the generator: `takes a file away, from the disk and from the open files.` The doc comment of `FileDeleted` says that both a delete and a discard give it.
- [ ] **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Workspace: delete_file, on the disk at once`.

### Task 4: `rename_file`

**Files:**
- Create: `src/workspace/commands/rename_file.rs`, `tests/workspace_rename.rs`
- Modify: `src/workspace/internals/ports/files.rs`, both files adapters, `src/workspace/internals/domain/{author,file_path}.rs`, `src/workspace/main.rs`, `src/workspace/commands/save_file.rs`, `src/protocol/{messages,commands/answer}.rs`, `tests/workspace_create.rs`
- Test: `tests/workspace_rename.rs`, `tests/workspace_real_disk.rs`

**Interfaces:**
- Consumes: `look_at_the_disk`, `tree_of`, `LastSeen`; `refuse_a_file_already_there` of `create_file.rs`, which moves to `queries/file_now.rs` for the two commands.
- Produces:

```rust
// commands/rename_file.rs
pub struct RenameFileRequest { pub file: FilePath, pub to: FilePath, pub author: Author }
pub fn rename_file(workspace: &Workspace, request: &RenameFileRequest) -> Result<Vec<Event>, Refusal>

// author.rs, added to Event; on the wire "file_renamed" with file = from, to, author
FileRenamed { from: FilePath, to: FilePath, author: Author }
// messages.rs, a new field of WireEvent, None for every other event
pub to: Option<String>,

// ports/files.rs
pub enum Renamed { Renamed, PathTaken, NotInAFolder }
/// Makes missing folders. Never replaces anything; a change of case of the file's own name is a rename.
fn rename(&self, from: &FilePath, to: &FilePath) -> Result<Renamed, String>;

// file_path.rs: the same folders, and names equal but for case: src/readme.md and src/README.md
pub fn is_a_change_of_case_of(&self, other: &FilePath) -> bool

// main.rs, on TestDisk: appears_at_next_write_new gets this name, as a rename meets it too
pub fn appears_at_next_new_file(&self, path: &str, text: &str)
```

**How it works:**

1. Look at `file`; the look's refusals are given as they are. `ChangedOnDisk` when `now.disk` is not `AsLastSeen`.
2. Look at `to`, with the open files the first look gave. It must find nothing, as in `create_file` (`AlreadyThere` otherwise; `to` the same as `file` is `AlreadyThere` too). One answer more goes on: `AnotherSpelling` whose `spelling` is `file`, when `to` is a change of case of `file`.
3. Rename on the disk, unless the file is not there yet. `PathTaken` is `AlreadyThere`; `NotInAFolder` is `Disk` at `to` with "part of its path is not a folder".
4. If the file is open, keep it at `to` and not at `file`: its text, its `disk` state, and the tree its text gives under the new name. Its steps are kept when that tree has the same nodes and kinds as the old one, else they start again at the text's version. A file that is not open is not opened.
5. The events: the change taken in, if any, then one `FileRenamed`.

`DiskFiles::rename`: make the folders (as `write_new` does); `File::create_new(to)`, closed at once; then `std::fs::rename(from, to)`, taking the empty file away if that fails. When `create_new` says `AlreadyExists`, it is a change of case only if `to` is not itself a link (`symlink_metadata`) and `canonicalize` gives the same path for both: then `std::fs::rename` alone; else `PathTaken`. This was tried on a macOS disk: a change of case works, and a file, a folder, a link to the file itself, a link that leads nowhere and a hard link to the same file are all taken.

- [ ] **Step 1: Write the failing tests.** `tests/workspace_rename.rs`, in memory:
  - `step_5_of_the_example`: `CLOCK_D` at `tests/clock.rs`, reached by steps 1 to 4 and saved; renamed to `tests/fixed_clock.rs`. One `FileRenamed`; the disk has the text at the new path only; `103@9b0ae4ec.5ba67b5e` reads there; the A id of node 113 reads there too; `nodes` of the old path is `NoSuchFile`; nothing is unsaved.
  - `unsaved_edits_stay_unsaved`: after a replace and a rename, the disk holds the old text at the new path, `unsaved_files` lists the new path with `disk_moved: false`, and a save writes the new text there.
  - `a_file_never_saved_is_renamed_in_the_core`: the disk holds nothing; a save writes the new path.
  - `a_file_not_open_is_not_opened`: after the rename, the disk rewritten and the file listed: the ids are of the new text, and a replace by them gives one event, with no change taken in from the disk.
  - `something_at_the_new_path_is_refused`: a file on the disk; an open new file; one that is not UTF-8; the same path. Each is `AlreadyThere`; both files are as before.
  - `a_file_that_appears_meanwhile_is_not_replaced`: with `appears_at_next_new_file`: `AlreadyThere`; both texts are on the disk.
  - `a_path_beneath_a_file_is_refused`: `src/a.rs` to `src/a.rs/b.rs` is `Disk` with "src/a.rs is not a folder".
  - `a_disk_that_moved_is_for_the_person`: `ChangedOnDisk` when the disk is rewritten, and when it is deleted, under unsaved edits.
  - `no_such_file_and_not_utf8`.
  - `a_name_of_another_language_is_parsed_again`: `notes.txt` with `not rust` to `notes.rs`: allowed, and one node. `a.txt`, edited to `fn a() {}\n` and not saved, to `a.rs`: `nodes` then lists the function, the file is still unsaved, its `0@…` id of the text now still works, and one from before the edit is `ReadAgain(VersionNotKept)`, as the steps started again.
  - `a_change_of_case`: `readme.md` to `README.md`.

  `tests/workspace_real_disk.rs`:
  - `a_rename_makes_the_missing_folders`: `src/a.rs` to `src/deep/er/b.rs`; no other name is left in `er`; the file's permissions are kept.
  - `a_rename_never_replaces_a_file`: another file, a folder, and a link that leads nowhere at the new path; all are as they were. The folder gives `Disk` with "it is a folder", the other two `AlreadyThere`.
  - `a_rename_of_case_alone`: `src/a.rs` to `src/A.rs`: the folder lists `A.rs` alone, and the file open with an unsaved edit saves there. It must pass on either kind of disk.
  - `a_folder_s_case_is_not_changed` (returns early on a disk that minds case): `src/Deep/a.rs` to `src/deep/a.rs` is `another_spelling("src/deep/a.rs", "src/Deep/a.rs")`.
  - `a_link_to_the_file_is_taken`: `src/b.rs` a link to `a.rs`: `src/a.rs` to `src/b.rs` is `another_spelling("src/b.rs", "src/a.rs")`, and both are there. On a disk that minds case, with `src/A.rs` a link to `a.rs`: `src/a.rs` to `src/A.rs` is `AlreadyThere`.
  - `a_rename_through_a_link_is_refused`: to `linked/b.rs` is `another_spelling("linked/b.rs", "src/b.rs")`; to `out/b.rs` is `PathOutsideTheRoot`; to `hooks/b` (a link to `.git`) is `PathIntoGit`.
  - `a_rename_the_disk_refuses_changes_nothing`: the new folder at `0o555`: `Disk`; the file is open under its old name with its unsaved edit, and nothing is left at the new path.
- [ ] **Step 2:** Run `cargo test --test workspace_rename`. Expected: it does not compile.
- [ ] **Step 3:** Implement. Purpose for the generator: `gives a file a new path, on the disk at once, never in place of another file.` `files_saved` in `save_file.rs` names the new event.
- [ ] **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Workspace: rename_file, never over another file`.

### Task 5: The protocol and the command line

**Files:**
- Modify: `src/protocol/{messages,commands/answer}.rs`, `src/cli/queries/{request_of_arguments,reply_text}.rs`
- Test: `tests/protocol_answer.rs`, `tests/cli_requests.rs`, `tests/cli_replies.rs`, `tests/program.rs`

**Interfaces:**
- Consumes: the three commands.
- Produces:

```rust
Request::DeleteNode { file: String, node: WireNode }
Request::DeleteFile { file: String, node: WireNode }
Request::RenameFile { file: String, to: String }
Answer::Deleted { lines: (usize, usize), text: String, events: Vec<WireEvent> }
Answer::FileDeleted { events: Vec<WireEvent> }
Answer::Renamed { events: Vec<WireEvent> }
```

- The commands and their help: `delete <file> <node>`: `Delete a node, with its doc comment and attributes.` `delete-file <file> <node>`: `Delete a file from the disk, at once; the node is the file's own.` `rename <file> <to>`: `Give a file a new path, on the disk at once.` None reads standard input. Both paths of a rename are read from where the person stands.
- The replies, in the same words as the tools' (Task 6). One line is `line 9`, more are `lines 45-50`. The paths of the last two come from the events:

```
deleted lines 45-50, not saved:
#[test]
fn the_system_clock_gives_a_time_after_this_code_was_written() {
…
```

```
deleted tests/system_clock.rs
```

```
renamed tests/clock.rs to tests/fixed_clock.rs
```

- [ ] **Step 1: Write the failing tests:**
  - `protocol_answer`: `delete_node_reaches_delete_node`, `delete_file_reaches_delete_file`, `rename_file_reaches_rename_file` (each reply's fields, the author `person`, the disk after); `node_inside_the_file` as a reason with its text; each request and `file_renamed` through JSON and back; a `bad_node` in each delete.
  - `cli_requests`: `delete_a_node`, `delete_a_file`, `rename_a_file` (from `/r/src`, `a.rs` and `../b.rs` are `src/a.rs` and `b.rs`), all with `stdin_needed: false`; a missing argument of each is a usage error.
  - `cli_replies`: the three replies above, whole; one with `line 9`.
  - `program`: `a_file_cut_down_renamed_and_deleted_at_the_command_line`: `delete`, `save`, `rename`, `delete-file`, with the disk's bytes after each.
- [ ] **Step 2:** Run the four test files. Expected: they do not compile.
- [ ] **Step 3:** Implement. **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Protocol and command line: delete, delete-file and rename`.

### Task 6: The three tools

**Files:**
- Modify: `src/tool_server/internals/domain/tool.rs`, `src/tool_server/commands/{call_tool,answer_message,serve_tools}.rs`, `src/tool_server/queries/tool_text.rs`
- Test: `tests/tool_server_calls.rs`, `tests/tool_server_messages.rs`, `tests/tool_server_sessions.rs`

**Interfaces:**
- Produces: `Tool::{DeleteNode, DeleteFile, RenameFile}`: `delete_node` and `delete_file` take `file` and `node`, `rename_file` takes `file` and `to`; all are required. `Tool::ALL` has ten, in the order `nodes`, `read_node`, `replace_node`, `insert_node`, `delete_node`, `create_file`, `delete_file`, `rename_file`, `save_file`, `unsaved_files`. `ToolOutcome::{Deleted { lines, text, events }, FileDeleted { file, events }, Renamed { file, to, events }}`. Every "seven" becomes "ten".

The words, exactly:

- `delete_node`: "Delete a node, with its doc comment, its attributes and a comment after it on its line. Give the id you read; it is refused if the node changed since. The answer shows every line that went. The change is not on the disk until `save_file`."
- `delete_file`: "Delete a file. It goes from the disk at once, with any unsaved changes. Give the id of the file's own node, which `nodes` lists as kind `file`; it is refused if the file changed since."
- `rename_file`: "Give a file a new path. It is renamed on the disk at once, and missing folders are made. It is refused if something is already there. Unsaved changes stay unsaved under the new name, and the ids you hold go on working."
- `node`, for `delete_file`: "The whole id of the file's own node, as `nodes` gives it for kind `file`, such as 0@6c751d0e.4671137c." `to`: "The file's new path from the repository's root, such as src/new_name.rs."
- `insert_node`'s second sentence becomes "A node's doc comment, its attributes and a comment after it on its line count as part of it."
- `ChangedOnDisk`: "{file} changed on disk since it was opened, so nothing was done. Only the person can settle this, with `sorcerer-ide discard {file}`."
- The instructions, after the line on new code: "Delete a node with `delete_node`, by the id you read. `delete_file` and `rename_file` act on the disk at once."

- [ ] **Step 1: Write the failing tests:**
  - `tool_server_calls`: `the_whole_example_through_the_tools` (steps 1 to 5 of §2: every reply whole, the events by `session 1`, the disk after); `the_file_made_by_mistake_is_deleted` (the last paragraph of §2); `deletes_and_renames_refused_in_words` (`NodeInsideTheFile`, `NothingBesideTheRoot`, `SharesALine`, `AlreadyThere`, `ChangedOnDisk`, a changed node with its text now).
  - `tool_server_messages`: the instructions and descriptions above, word for word; the schemas of the three.
  - `ALL_TOOLS` has ten names here and in the two other files; `a_session_may_call_all_ten_tools`.
- [ ] **Step 2:** Run the three test files. Expected: they do not compile.
- [ ] **Step 3:** Implement. **Step 4:** Run the full check list. Expected: PASS.
- [ ] **Step 5:** Commit `Tool server: delete_node, delete_file and rename_file`.

### Task 7: The repository in step, the measurement, the hand run

**Files:**
- Create: `docs/reports/2026-12-24-missing-edits-2.md`
- Modify: `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`, `docs/architecture.md`, `docs/measurements/2026-12-24-missing-edits.md`, the spec
- Test: `tests/program.rs`

- [ ] **Step 1:** `an_agent_does_the_whole_example`, in `tests/program.rs`, in place of `an_agent_makes_a_file_and_adds_a_test`: steps 1 to 5 through `sorcerer-ide tools`; the disk holds `CLOCK_D` at `tests/fixed_clock.rs`, `SYSTEM_CLOCK` at `tests/system_clock.rs`, and nothing at `tests/clock.rs`. Run it 20 times in a row; all PASS.
- [ ] **Step 2: The documents.** `CLAUDE.md`: the ten tools; Rust code is deleted, and any file is deleted or renamed, through the core; the ordinary file tools are left for changing files that are not Rust; a delete or rename of a file is on the disk at once; an agent does not run `delete`, `delete-file` or `rename` from a shell. `CONTRIBUTING.md` and `README.md`: what the core can do now. `docs/architecture.md`: the ten tools; the comment after a node in "A unit and its lead"; how a delete picks its blank lines; how a rename never replaces a file; the open question on switching the file tools off, which now waits only for files that are not Rust. The spec: part 2 built, and Decisions 2 to 8 in the sections they touch.
- [ ] **Step 3: The measurement** (§7), on the page part 1 made, with the same setup: 100 `delete_node` calls on `src/kernel/kept.rs`, each deleting a `// marker` comment that an `insert_node` before it, not timed, put after `3296@cab3f8f2.e8e055bf`. A marker stands above a blank line, so it leads nothing. Record p50, p90 and p99. There is no budget.
- [ ] **Step 4: A dry run**, by the builder: the installed Claude Code in print mode (`--model haiku`, at most $0.50) on a clone in a folder made by `mktemp -d`, with the ten tools, Read and Grep allowed, and the prompt of Step 7. Put right whatever stops it.
- [ ] **Step 5: The report:** what was built, the dry run, the measurement, each Decision the build changed, any new gap in spellbook's generators.
- [ ] **Step 6:** The full check list. Commit `Missing edits, part 2: the repository in step`. Then the whole-branch review.
- [ ] **Step 7: CHECKPOINT: the hand run, by the maintainer**, one command to a line:
  1. `cargo install --path .`
  2. in one terminal, `sorcerer-ide serve`;
  3. in another, `claude`, and ask: "With the sorcerer tools only: in tests/clock.rs, add a test after the second one that two fixed clocks set to one time agree. Move the system clock's test into a new file, tests/system_clock.rs, and take out what tests/clock.rs no longer needs. Save both, then rename tests/clock.rs to tests/fixed_clock.rs.";
  4. `cargo test --test fixed_clock --test system_clock`: 3 and 1 pass;
  5. `sorcerer-ide stop`
  6. `git checkout -- tests/clock.rs`
  7. `rm tests/fixed_clock.rs tests/system_clock.rs`; `git status` is clean.

  Write what was seen into the report.

---

## Self-review notes

- **Spec coverage, part 2:** §5.3 (deleting) and §5.5 → Task 2; §5.7 → 3; §5.8 → 4; §5.9 (`remove`, `rename`) → 3 and 4; §5.10 → 2, 3 and 4; §5.12 → 5 and 6; §7's property test → 2, the measurement → 7; §8's hand run → 7.
- **Waits for part 3:** the last member of a JSON object (§5.3), as JSON has no nodes yet. `BreaksTheParse` stands in for it with a Rust case.
- **Not covered by a test:** a crash between the two steps of a rename (Decision 3).
