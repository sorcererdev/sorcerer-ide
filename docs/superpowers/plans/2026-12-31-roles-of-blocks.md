# Roles of blocks: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** a block of a document can have a role (its kind, its depth and the facts of its header), which the core keeps, undoes,
stores and tells. Nothing is seen in the window yet.

**Architecture:** the role is a value on a block of `documents`, beside who brought it (`Brought`), and goes the same way: into
`BlockNow`, the store and `WireBlock`. Two commands change it: `make_block` adds lines as a block with a role, as one step of
the history, and `set_role` gives a block another role, which is no step.

**Spec:** [One buffer of blocks for work with agents](../specs/2026-12-31-buffer-of-blocks-design.md), sections 4, 9, 11 and 12, and
step 1 of section 13.

## What is in this step, and what is not

The measure is what step 2, the switch, needs from `documents`. Each thing below comes with the step that is the first to use it:

| Not here | Comes with |
|---|---|
| The run of a block, and "at most one deeper than the block above" | step 2, which places a block below an exchange |
| Folded, and the undo step "blocks were moved" | step 3 |
| The conversation, and the files that an agent changed | steps 5 and 6 |
| A request of the window that makes a block or sets a role | step 2: it is the notes that ask, and an older core refuses it |

- **The depth is kept as it was given.** "At most one deeper" is a rule for whoever reads the list, and not a check at the add. So
  a block that is taken out and comes back changes no other block, and no depth is ever to be repaired.
- **A new fact is a new format of the store.** That costs one number, and an older core leaves a newer store alone already.
- **For step 2:** `view/src/copy.rs` takes the label alone from a pushed block whose text is older than the one that it has
  (`labeled_as`), and the state alone from one with no text (`text_kept`). Both have to take the role too.

## Global constraints

- The rules of `CLAUDE.md` hold: changes through the `mcp__sorcerer__` tools, new commands with `spellbook new command`, module
  lists with `spellbook sync`, one signed-off commit for each task, each with the documents that it makes untrue.
- A block of the code buffer has no role, and nothing changes for it: not its history, not its line on the wire.
- A command asks a block for its role, and never the document for its name.
- `documents` reads no clock. Whoever sets a state gives its time.
- Tests: `cargo test -p sorcerer-ide --test <file>` while working. Before the last commit the core and the view, clippy for the
  workspace, `cargo fmt --all --check`, `spellbook check` and `spellbook sync --check`.

## Review focus

1. An agent ends while its question is taken out. The new state is kept, and the undo shows the block with it (task 2).
2. The core ends, or is killed, while a question is at work. The next core has it open, as no program outlives it (task 3).
3. The store of today, format 2, is read with every block. Nobody loses their document at the update (task 3).
4. `make_block` of lines that a block shows already: that block keeps the role it has, and no step is made (task 1).
5. Blocks that went for the new one come back by the undo that takes it out, so no text is hidden (task 1).

## Task 1: A block is made with a role

**Files:**
- Create: `src/documents/internals/domain/role.rs`, `src/documents/commands/make_block.rs` (generator), `tests/documents_roles.rs`
- Modify: `src/documents/mod.rs`; in `src/documents/internals/domain/` `block.rs`, `adding.rs`, `blocks_turned.rs`, `found_again.rs`,
  `groups.rs`, `own_changes.rs`; in `src/documents/commands/` `add_block.rs`, `undo.rs`; `docs/architecture.md`

**Produces** (all re-exported by `documents`):

```rust
pub struct Role { pub kind: RoleKind, pub depth: usize }
pub enum RoleKind { Note, Question(Asking), Task(Asking), Answer, Code }
pub struct Asking { pub state: AskingState, pub place: Option<PlaceAsked> }
pub enum AskingState {
    Open,
    AtWork { since: SystemTime },
    Done { at: SystemTime },
    Failed { at: SystemTime, why: String },
}
/// Where in the code it was asked, as the file was then.
pub struct PlaceAsked { pub file: FilePath, pub lines: (usize, usize) }

pub struct MakeBlockRequest { pub add: AddBlockRequest, pub role: Role }
pub fn make_block(documents: &Documents, request: &MakeBlockRequest) -> Result<Added, DocumentsRefusal>

// BlockNow gets `pub role: Option<Role>`, Block `with_role(self, Role) -> Block` and `role(&self) -> Option<&Role>`,
// Document `with_role(self, BlockNumber, &Role) -> Document`, Step the variant `Made`, and
// Groups `made_block(self, block: BlockNumber, went: Vec<BlockNumber>) -> Groups`.
```

`Step::Made` is turned as an agent's add is: the block is in `away.brought`, and those that went for it in `away.once_made`.
Everywhere else it goes with `Step::TookOut`. `add_block` and `make_block` share `with_the_lines`, which takes the role as an
`Option<&Role>`.

- [ ] `a_block_is_made_with_its_role`: a question at depth 1, made below a note: `Added.block` and `document_text` both have the
  role, and the list that is told has the block in full with it.
- [ ] `a_block_that_is_added_has_no_role`, and the add is still no step: `undo` is refused as `NothingToUndo`.
- [ ] `one_undo_takes_a_made_block_out_and_a_redo_shows_it_again`, with its role, at its place, twice over; also for an empty file.
- [ ] `what_was_typed_in_a_made_block_is_undone_before_it`: type, undo (the text goes, the block stays), undo (the block goes),
  and two redos have all of it again.
- [ ] `lines_that_are_shown_already_make_no_block`: `was_there`, the role as it was, and no step.
- [ ] `the_blocks_that_a_made_one_took_the_place_of_come_back_with_its_undo`: blocks 1 and 2 of a file, then the whole file with a
  role; the undo shows 1 and 2, and the redo the whole file alone.
- [ ] `a_block_that_takes_the_place_of_another_has_its_role`, where a person opens the whole file by `add_block`; and
  `each_part_of_a_divided_block_has_its_role`.
- [ ] Run `cargo test -p sorcerer-ide --test documents_roles`: it does not compile. Write the code. Run it with
  `--test documents_away --test documents_agents --test documents_adding --test documents_finding`: all pass.
- [ ] `docs/architecture.md`, at the commands of `documents`: the role, `make_block` and its step. Commit.

## Task 2: A block gets another role

**Files:** create `src/documents/commands/set_role.rs` (generator); modify `docs/architecture.md`; test `tests/documents_roles.rs`.

**Consumes:** `Role`, `Document::with_role`, `Document::shown_or_away`. **Produces:**

```rust
pub struct SetRoleRequest { pub document: DocumentName, pub block: BlockNumber, pub role: Role }
pub fn set_role(documents: &Documents, request: &SetRoleRequest) -> Result<(), DocumentsRefusal>
```

It changes no text and is no step, as a state is a fact of the core and no undo makes an agent not have ended. One
`BlocksChanged` with the block in full is put in line, and the documents are kept.

- [ ] `a_note_becomes_a_question_and_then_is_done`: the block has each role in turn, and each is told once.
- [ ] `another_role_is_no_step`: type in the block, set a role, undo: the typed text goes, and the role stays. What was undone
  before a role was set can still be redone.
- [ ] `a_block_that_is_away_gets_its_role_and_nobody_is_told`: take the question out, set `Done`, undo: it is shown as done.
- [ ] `the_same_role_again_tells_nothing`. `a_block_that_never_was_is_refused`, as `NoSuchBlock`.
- [ ] `a_lost_block_gets_its_role`: its file is gone; the block that is told is lost and has the role.
- [ ] Run, write, run `--test documents_roles`. `docs/architecture.md`. Commit.

## Task 3: The store keeps the roles

**Files:** modify `src/documents/internals/domain/role.rs`, `kept_document.rs`, `src/documents/internals/adapters/json_document_store.rs`,
`docs/architecture.md`; test `tests/documents_kept.rs`.

**Produces:** `KeptBlock.role: Option<Role>`, and `Role::after_a_restart(self) -> Role`, which has what was `AtWork` be `Open`.

The format is 3, and the oldest that is read stays 1. A role is there only where a block has one. Times are whole seconds since
1970, and a time that is none is a fault of the store. Kinds and states that are not known are faults, as unknown names are:

```json
"role": {"depth": 1, "kind": {"question": {"state": {"done": {"at": 1798571100}}, "place": {"file": "src/a.rs", "lines": [35, 37]}}}}
"role": {"depth": 0, "kind": "note"}
```

- [ ] `a_store_with_roles_reads_as_it_is_written`: that JSON, word for word, and each kind and state is the same in the next core.
- [ ] `what_was_at_work_is_open_after_a_restart`, and the place stays. That start writes once, and the next one not at all.
- [ ] `another_role_is_worth_a_write`, and the same role again is not.
- [ ] `a_store_of_format_2_is_read_and_written_as_3_at_the_next_change`, with `brought`; the one for format 1 says 3 now; the test
  of a later format uses 4. `a_store_with_a_role_that_is_not_known_is_set_aside`.
- [ ] `every_command_that_may_change_the_documents_keeps_them` has `make_block` and `set_role` too.
- [ ] Run, write, run `--test documents_kept`. `docs/architecture.md`, at the store. Commit.

## Task 4: The messages have the roles, and the rules are written down

**Files:** modify `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`, `docs/architecture.md`, `CLAUDE.md`,
`.sorcerer/scry.toml`; the tests that name every field of a `WireBlock`; create `tests/protocol_roles.rs`.

**Produces:** `WireBlock.role: Option<Box<WireRole>>`, left out where there is none:

```rust
pub struct WireRole {
    /// `note`, `question`, `task`, `answer` or `code`.
    pub kind: String,
    pub depth: usize,
    /// `open`, `at_work`, `done` or `failed`, for a question and a task only.
    pub state: Option<String>,
    /// When that state began, in whole seconds since the start of 1970, UTC. Not for `open`.
    pub at: Option<u64>,
    /// For `failed` only.
    pub why: Option<String>,
    pub place: Option<WirePlaceAsked>,
}
pub struct WirePlaceAsked { pub file: String, pub lines: (usize, usize) }
```

Each `Option` is left out of the JSON where it is `None`. Kinds and states are words, as `WireBlock.state` is, so that a window
reads a list that has one from a newer core.

- [ ] `a_role_on_the_wire`: a failed question with a place at depth 1 is
  `"role":{"kind":"question","depth":1,"state":"failed","at":1798571100,"why":"…","place":{"file":"src/a.rs","lines":[35,37]}}`, and a
  note `"role":{"kind":"note","depth":0}`; each reads back the same. All four states are checked in a table.
- [ ] `a_block_with_no_role_says_nothing_of_it`, and a line without the field is read.
- [ ] `a_window_is_told_of_another_role`: `set_role`, then `pass_told_on`: the push has the block with it.
- [ ] `CLAUDE.md` and `scry.toml` get one rule, **A role is a fact on the block**: it is in no text and no other place; a command
  asks the block and never the document's name; making a block with one is a step, another role is none; an end is set on a block
  that is away too; what was at work is open after a restart.
- [ ] Run every check of the global constraints. Commit. Then one fresh review of the whole branch, and its mends.
