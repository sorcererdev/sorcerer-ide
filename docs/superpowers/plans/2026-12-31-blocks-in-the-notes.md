# Blocks in the notes: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** the document `notes` is a list of blocks, each the whole of a small file of its own. A question, a task and an answer are
blocks with a role, and no mark is in any text.

**Architecture:** `notes` stays the feature that knows what the buffer is for. It makes the file of a block and has `documents` show
it with a role (step 1). What became of a task is a role (`set_role`) and a block for the answer. The view draws the header from
the role, and asks the core for what the keys do.

**Spec:** [One buffer of blocks for work with agents](../specs/2026-12-31-buffer-of-blocks-design.md), sections 3, 5, 6, 9, 11, 12, and
step 2 of section 13.

## Not in this step

The depth is not drawn, and `space x` takes out one block without its run (step 3). The star does not blink (step 4). A question
below another begins a conversation of its own, and is told what stands above (step 5). The header of a task has no count of
what it changed (step 6).

## What the spec leaves open, and what is done

| Question | Ruling |
|---|---|
| A crash in the middle of the conversion | `notes.md` is renamed last, and the conversion runs while it is there. So a text can be there twice, and is never missing. |
| The old block of `notes.md`, which the store has | One new command of `documents`, `lay_out_blocks`, gives a document its blocks anew, with no history. |
| When a question was answered that is in old notes | Nobody knows. The time of `Done` and `Failed` is an `Option`, and the header leaves it out. |
| Is an answer a step of the history? | No. `u` takes back what the person did last, and not what came by itself. `space x` takes the answer out. So is a block that is made here from the code buffer. |
| `space q` on an empty block that nobody was asked about | That block becomes the question: no empty note is left above. |
| Two windows, or a window and the thread of the tasks, at once | `notes` gets one lock. It is taken before all others. Under it a block is opened, made, given and answered. |
| The question was taken out as its answer came | The end waits. It is written after the undo that shows the question, and dropped once a save has forgotten it. |
| Number of a file | One above the highest that the document has, and the next one where a file is there. |
| The time when files that no list names are moved | When a window opens the buffer. Until then an undo can show them. |
| The last block is taken out | The buffer is empty, and `space o`, `space q` and `space t` work in it. The next opening makes an empty note. |
| A person who never looked at the notes asks in the code | As today: no folder is made, and the answer is with the task. |

## Global constraints

- The rules of `CLAUDE.md` hold. A command asks a block for its role, and never the document for its name.
- No text is ever lost: no file of a block is deleted, and each new one is on the disk before a list names it.
- No cursor moves and no key is taken as an answer comes.
- The older side is refused in words: `open_notes` is refused by this core, and the new requests by an older one.
- Each commit builds, and its tests pass.

## Review focus

1. Old notes with every mark, with Windows line ends, with no last line end, and with a text that only looks like a mark (task 2).
2. `enter` twice at once, and a task that is over before its block says so: one agent, and one answer (task 3).
3. A question is given again after it failed: the end of the first task is not written for the second (task 3).
4. The core ends at each point of the conversion, and is started again (task 2).
5. Typing goes on in a block while an answer comes above it (task 5).

## Task 1: `documents` lays out a list, and says what is in it

**Files:** create `src/documents/commands/lay_out_blocks.rs`, `src/documents/queries/every_block.rs`, `tests/documents_laid_out.rs`.
Modify `make_block.rs`, `role.rs`, the store's `json_role.rs`, `wire_role`, `tests/documents_roles.rs`, `tests/protocol_roles.rs`.

**Produces:**

```rust
pub struct LaidOut { pub file: FilePath, pub role: Role }
pub struct LayOutBlocksRequest { pub document: DocumentName, pub blocks: Vec<LaidOut> }
/// The document shows these whole files, in this order, and nothing else. It has no history then.
pub fn lay_out_blocks(&Documents, &LayOutBlocksRequest) -> Result<(), DocumentsRefusal>

pub struct BlockListed { pub number: BlockNumber, pub file: FilePath, pub role: Option<Role>, pub is: ShownOrAway }
/// Shown and away, in the document's order. It reads no text.
pub fn every_block(&Documents, &DocumentName) -> Vec<BlockListed>

pub enum MadeBy { ThePerson, Itself }        // MakeBlockRequest gets `made_by`; `Itself` is no step
Done { at: Option<SystemTime> }, Failed { at: Option<SystemTime>, why: String }
```

- [ ] Tests, each seen to fail: a layout shows the files in order with their roles; the blocks from before are gone, and an undo does
  not bring one; the next numbers go on; the layout is in the store; a file that is not there refuses all of it.
  `every_block` gives an away block as away, and not one that a save forgot. A block made by itself is no step: what was typed is
  undone first, and what was undone can still be redone. A role with no time goes through the store and the wire.
- [ ] Build, `cargo test -p sorcerer-ide --test documents_laid_out --test documents_roles --test documents_kept --test protocol_roles`,
  commit.

## Task 2: The notes are opened, and converted once

**Files:** create in `src/notes/internals/domain/` `old_notes.rs` (the marks, read only, from `kernel/note_line.rs`) and
`block_files.rs`; create `src/notes/commands/open_blocks.rs`, `tests/notes_opened.rs`, `tests/notes_old.rs`. Modify `notes/main.rs`.

**Produces:**

```rust
pub fn blocks_of_old_notes(text: &str) -> Vec<OldBlock>            // { role: Role, text: String }
pub fn open_blocks(notes: &Notes) -> Result<(), NotesRefusal>      // the document `notes` is ready then
pub(super) fn make_file(notes: &Notes, text: &str, author: Author) -> Result<FilePath, NotesRefusal>
```

`open_blocks`, in order: the `.gitignore`; old notes, if there are any, become blocks above those that are there; the files that no
list names go to `removed/`, or come back as notes where the document has no block; an empty note where there is none.

- [ ] Tests of the conversion: each of the eight marks; what belongs to an open line is part of its text, and what is below a done one
  is its answer; the reason of a failed one; the place leaves the text; plain text around marks is one note for each stretch.
- [ ] Tests of the opening: nothing there; twice; old notes with the old block in the store; a crash before the rename; `removed/`
  with a name that is taken; an away block keeps its file; no store.
- [ ] Build, run both, commit.

## Task 3: A block is made, given and answered

**Files:** create `src/notes/internals/domain/list.rs` (the run, the exchange, what stands above), and in `src/notes/commands/`
`make_here.rs`, `give_block.rs`, `write_answers.rs`, `ask_from_code.rs`; `tests/notes_blocks.rs`, `tests/notes_list.rs`. Modify
`tasks`: `Noted::{No, In(BlockNumber), Written(BlockNumber)}`, `say_it_is_noted(tasks, task, block)`, and `take_the_end(tasks, task)`.

**Produces:**

```rust
pub enum ToMake { ANote, AQuestion, ATask }
pub struct MakeHereRequest { pub document: DocumentName, pub at: Option<BlockNumber>, pub what: ToMake }
pub fn make_here(&Notes, &MakeHereRequest) -> Result<Added, NotesRefusal>
pub struct GiveBlockRequest { pub document: DocumentName, pub block: BlockNumber }
pub fn give_block(&Notes, &GiveBlockRequest) -> Result<Task, NotesRefusal>
pub fn ask_from_code(&Notes, &GiveTaskRequest) -> Result<Task, TasksRefusal>
pub fn write_answers(&Notes)
```

- [ ] The list, by hand and by chance: a run ends at the next block that is not deeper; a question on a note goes below its run, one
  deeper; on a question or an answer it goes below the exchange, at its depth; a depth is read as at most one more than above.
- [ ] What is told: the nearest first until 8 KiB are full, in the order of reading, each under its kind; code by its place alone.
- [ ] Giving: the tools by kind, the state and its time, the refusals (a note, at work, done, empty), a second press, given again after
  a failure, the block saved. The text is the same before and after.
- [ ] The end: an answer below the run and one deeper; no words, no block; failed; stopped is open; taken out and brought back;
  forgotten; asked from the code, with the place; no notes, no block; two threads write one answer.
- [ ] Build, run, commit.

## Task 4: The header by role

**Files:** create `view/src/role_header.rs`, `view/tests/role_header.rs`. Modify `view/src/layout.rs`, `view/src/copy.rs`.

| Kind and state | Header |
|---|---|
| note, answer | `note`, `answer` |
| open | `○ question`, `□ task` |
| at work | `✦ question  since 15:40` |
| done | `● question  answered 15:31`, `■ task  done 15:52` |
| failed | `✗ task  failed 15:52: claude ended with no answer` |
| asked in the code | the place behind the kind: `● question  src/clock.rs:35  answered 15:31` |

Behind it comes `unsaved` or why the text is out of date, as in the code. A kind that the window does not know is its word.

- [ ] Tests: the table; a state that changes changes the header and not the rows; the role of a push is taken with an older text
  (`labeled_as`) and with none (`text_kept`). Build, run, commit.

## Task 5: The switch

**Files:** `src/protocol/messages.rs`, `answer.rs`, a new command `tell_the_ends.rs` of `protocol`; `src/main.rs`,
`view/src/link/in_process_core.rs`; `view/src/opening.rs`, `exchange.rs`, `review_step.rs`, `view/noting.rs`, `actions/*`,
`keys/vim.toml`; `view/tests/notes.rs` and what else has the notes.

**On the wire:** `open_note_blocks`; `make_block_here {document, at, what}`, answered with `block_added`; `give_block {document, block}`,
answered with `task_given`. `open_notes` is refused as `older_window`. `give_line` is gone. A task has `in_block`.

- [ ] The keys of section 5 in the notes: `space q`, `space t`, `space o`, `enter`, `space x`, and `backspace` in an empty block.
- [ ] `enter` on a done one from the code goes to its place, on a done task to what it changed.
- [ ] Any keys by chance in three blocks: no block has the text of another, and each has that of its file.
- [ ] The old commands, `kernel/note_line.rs`, `mark_a_line` and their tests go. Build, run core and view, commit.

## Task 6: What leaves the files of blocks out

- [ ] `files` for a window has none of the editor's own, and `review` follows none and restores none. Tests first. Commit.

## Task 7: 500 blocks, the rules, and the end

- [ ] A benchmark `benches/notes.rs`: 500 blocks; a key, `space q`, one round after a change on the disk, the opening. Should a key
  take over 2 ms at the 99th percentile, or a round keep a key waiting, only the files of some blocks are held open.
- [ ] `CLAUDE.md`, `.sorcerer/scry.toml`, `rules.toml` if needed, `docs/architecture.md`.
- [ ] All checks, one review of the whole branch, and its findings.
