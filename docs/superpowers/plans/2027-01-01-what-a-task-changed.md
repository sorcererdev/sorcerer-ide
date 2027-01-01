# What a task changed, as code under it: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** once a task of the notes is over, its header counts what its agent changed, and the changed definitions are folded
blocks of code under it, where `space k` and `space b` decide.

**Architecture:** the end of a task is written only once every change before it was followed. The workspace counts what it
announces, a task keeps that count at its end, and the thread of the events tells `tasks` how far it is. `notes` then asks
`review` what the session changed, puts the count on the block, and has `documents` show the code in one change of the list.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window`.

**Spec:** `../specs/2026-12-31-buffer-of-blocks-design.md`, sections 7 and 13 (step 6), and the plan that the person approved on
2027-01-01. Where the two differ the approved plan holds: the code is folded under the answer, and not under the task.

## Global constraints

- Nobody waits for an end: no key, no push and no undo.
- The count is a fact on the block (`done 15:52 · 2 changed`). Keeping or taking back a change leaves it as it is.
- No text is shown twice in a document. A whole file or an `impl` takes no block of an earlier task away.
- No block with the cursor of a window in it is moved or folded away.
- None of it is a step of the history.
- The store of the documents becomes format 7. What an older core would do wrongly is a request of its own (`save_notes`).

## Review focus

- A task ends while its last change is not followed yet: the count has it, and nothing is written before.
- A person types all the while: the end is written all the same.
- The person takes the task out while it runs, and undoes that after its end: the count, the answer and the code are there.
- The cursor is in the block that a later task changed: the block stays, and no key goes elsewhere.
- The file is changed or deleted between the reading and the showing: counted, no block, and no panic.

### Task 1: an end waits until what came before it was followed

**Files:** `src/workspace/internals/domain/events_announced.rs` (new), `src/workspace/internals/ports/announcements.rs`,
`src/workspace/internals/adapters/queued_announcements.rs`, `src/workspace/main.rs`,
`src/workspace/queries/events_announced.rs` (new), `src/tasks/main.rs`, `src/tasks/commands/give_task.rs`,
`src/tasks/commands/changes_were_followed.rs` (new), `src/tasks/internals/domain/{held_tasks,task}.rs`, `src/main.rs`; tests
`tests/tasks.rs`, `tests/workspace_announcements.rs`, `tests/support/`.

**Interfaces:** `EventsAnnounced(pub u64)`; `events_announced(&Workspace) -> EventsAnnounced`; `Heard::up_to` and
`Announced::taken_up_to() -> EventsAnnounced`; `Tasks::real` and `in_memory` take the workspace first;
`changes_were_followed(&Tasks, EventsAnnounced)`; `Task::changes: Changes::{NotAllFollowed, Followed}`.

- [ ] Tests: `an_end_is_given_once_all_before_it_was_followed` (`take_the_end` is `None` before, and the task after);
  `what_is_changed_after_the_end_holds_nothing_up`; `it_is_news_that_the_changes_were_followed`;
  `what_is_announced_is_counted`.
- [ ] `HeldTasks` keeps how far was followed, and each task the count at its end. `take_the_end` gives nothing before that.
- [ ] `pass_events_on` calls `changes_were_followed` with `heard.up_to` once the review went through the events.
- [ ] `cargo test --test tasks --test workspace_announcements --test notes_blocks --test notes_going_on`; commit.

### Task 2: what a session changed

**Files:** `src/review/queries/changed_by.rs` (new), `src/review/internals/domain/row.rs`; test `tests/review_changed_by.rs` (new).

**Interfaces:** `changed_by(&Review, SessionNumber) -> ChangedBy { count: usize, code: Vec<CodeChanged> }`,
`CodeChanged { file: FilePath, node: Option<HeldNode> }`; `Row::node: Option<NodeId>`.

- [ ] Tests: two definitions count 2, in the order of the file; what a person kept or another session did is not counted; a new
  file is the whole file; a deleted and a renamed file count and give no code; an `impl` comes before the `fn` in it; a change in
  no definition gives the whole file only where that session changed nothing else there.
- [ ] `cargo test --test review_changed_by`; commit.

### Task 3: the count on the block

**Files:** `src/documents/internals/domain/role.rs`, `src/documents/internals/adapters/{json_role,json_document_store}.rs`,
`src/protocol/messages.rs`, `src/protocol/commands/answer.rs`; tests `tests/documents_kept.rs`, `tests/protocol_roles.rs`,
`tests/program.rs`.

**Interfaces:** `Asking::changed: usize`, 0 until an agent changed something; on the wire `changed`, left out where it is 0.

- [ ] Tests: the count is kept; a store of format 6 is read and written as 7; the role in JSON with and without it.
- [ ] `cargo test --test documents_kept --test documents_roles --test protocol_roles --test program`; commit.

### Task 4: code under a block

**Files:** `src/documents/commands/show_code_under.rs` (new), `src/documents/internals/domain/adding.rs`; test
`tests/documents_code_under.rs` (new).

**Interfaces:** `show_code_under(&Documents, &ShowCodeUnderRequest { document, under: BlockNumber, code: Vec<CodeToShow> }) ->
Result<(), DocumentsRefusal>`, `CodeToShow { file: FilePath, node: Option<HeldNode> }`.

- [ ] Tests: two definitions are `Code` one deeper, in order, and `under` is folded, with one list told; a block with the very
  same lines moves there with its run; it stays where a cursor is in it, or a window has not told; one inside a new `impl` keeps
  that away; one that shows more stays; nothing can be shown: nothing is told and nothing folded; what was under it already
  and has the cursor keeps it open; the next undo is of what was typed before.
- [ ] `cargo test --test documents_code_under --test documents_adding --test documents_moving`; commit.

### Task 5: the notes write it

**Files:** `src/notes/main.rs`, `src/notes/commands/{write_answers,give_block}.rs`, `src/protocol/main.rs`,
`tests/support/blocks_core.rs`; tests `tests/notes_code.rs` (new), `tests/protocol_notes.rs`.

**Interfaces:** `Notes::over(workspace, documents, tasks, review)`.

- [ ] Tests: a done task has `answer` and, folded under that, `code`, and counts 2; with no answer, failed or stopped the code
  is under the task; a later task that changes the same `fn` has its block; the next start has all of it; taken out and undone;
  a question counts nothing; giving again clears the count; a change that comes after the count was read is no panic.
- [ ] `write_the_end` asks `changed_by` once, sets the state and the count, writes the answer, and shows the code under that, or
  under the task where there is none.
- [ ] `cargo test --test notes_code --test notes_blocks --test notes_going_on --test protocol_notes`; commit.

### Task 6: leaving the notes saves the notes alone

**Files:** `src/notes/commands/save_notes.rs` (new), `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`,
`view/src/exchange.rs`, `view/src/view/going_over.rs`; tests `tests/protocol_notes.rs`, `view/tests/panes.rs`.

**Interfaces:** `save_notes(&Notes) -> Result<Vec<SavedFile>, NotesRefusal>`; `Request::SaveNotes`, answered by `DocumentSaved`.

- [ ] Tests: with a note and a source file unsaved in the notes, leaving saves the note alone, and the save key saves both;
  with only the source file unsaved, nothing is asked.
- [ ] `cargo test --test protocol_notes`, `cargo test -p sorcerer-ide-view --test panes`; commit.

### Task 7: the headers, and deciding on a new file

**Files:** `view/src/role_header.rs`, `view/src/layout.rs`, `view/src/view/deciding_here.rs`; tests `view/tests/role_header.rs`,
`view/tests/to_review.rs`.

- [ ] Tests: `■ task  done 12-31 15:52 · 2 changed`, and the same behind failed and open;
  `code  src/clock.rs  fn now(&self) -> SystemTime {`, and `code  src/clock.rs` for a whole file; `space k` on a new file that is
  shown whole keeps it; `space b` there asks `delete src/x.rs, 40 lines? y/n`, as no undo brings it back; shown in part, both
  say what they said.
- [ ] `cargo test -p sorcerer-ide-view -p sorcerer-ide-window`; commit.

### Task 8: the documents, and a run with the real agent

- [ ] `docs/architecture.md`, `CLAUDE.md`, `.sorcerer/scry.toml`, the spec's status; `cargo fmt --check`, clippy, the Windows
  lint, `spellbook check`, `spellbook sync --check`; commit.
- [ ] One task with the real `claude` in a trial repository, with `SORCERER_HISTORIES` set.
- [ ] One review of the whole branch by an Opus agent. The merge is the person's to decide.
