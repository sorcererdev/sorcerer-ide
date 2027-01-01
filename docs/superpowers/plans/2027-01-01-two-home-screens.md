# Two home screens: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** the window opens with the code and the notes side by side, and a pane with no blocks says what it is for.

**Architecture:** one rule for both pages: a pane whose document has no blocks shows its page. So the core makes no empty
note as it opens the notes. Which keys a page names comes from the mapping. `Buffers` alone decides on the panes.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window`.

**Spec:** `../specs/2026-12-31-buffer-of-blocks-design.md`, and the plan that the person approved on 2027-01-01.

## Global constraints

- Looking at the notes makes no file and no folder. The first note, question or task does, and so does asking in the code.
- A page is at most 40 columns wide with the built-in mapping.
- No key is handled outside the mapping. No notice at the start in a window under 82 columns.
- Old notes, kept lists and files that no list names are treated as before.

## Review focus

- Keys typed at once on the page of the notes (`i h e l l o`): every letter is in the first note.
- A question asked in the code while the notes are empty: it stands in the notes, and the page goes.
- The first note is undone: the page is back, and the file is not lost.
- The notes come late: the page is not shown for a moment before notes that are there.
- No second connection: one pane, no empty half of a window.

### Task 1: the core makes no note by itself

**Files:** `src/notes/commands/open_blocks.rs`, `src/notes/commands/ask_from_code.rs`; tests `tests/notes_opened.rs`,
`tests/notes_blocks.rs`, `tests/protocol_notes.rs`.

- [ ] Tests: `looking_at_the_notes_makes_nothing` (no block, no `.gitignore`, no `blocks/1.md`);
  `the_first_note_makes_the_folder_ignored` (`make_here` at no block: one note, `.gitignore` is `*\n`; one undo leaves no
  block); `notes_whose_last_block_was_taken_out_stay_empty`; `what_is_asked_in_the_code_begins_the_notes`.
- [ ] `open_blocks` leaves out `make_a_note_where_there_is_none`, and makes the `.gitignore` only where there is an old
  `notes.md`, a kept list or a file of a block. `ask_from_code` always makes its block: `AreThere` goes.
- [ ] `cargo test --test notes_opened --test notes_blocks --test notes_going_on --test notes_list --test protocol_notes`; commit.

### Task 2: the page of each pane

**Files:** `view/src/start_page.rs`, `view/src/view/starting.rs`, `view/src/view/the_view.rs`, `view/src/view/giving_a_task.rs`,
`view/src/buffers.rs`, `view/src/frame.rs`, `window/src/start_page.rs`; tests `view/tests/start_page.rs`, `view/tests/notes_page.rs`.

**Interfaces:** `StartPart::{Purpose, PurposeAside}`; `View::say_whether_it_has_a_neighbor(bool)`, which picks
`to_the_notes` or `to_the_code` with two panes and `other_buffer` with one for the row that goes over.

- [ ] Tests: the picture of each page, both at most 40 wide; the row that goes over names `ctrl-l` and `ctrl-h` side by side
  and `space p` alone; no page before the notes have come; the purpose of the pane without the keys is `PurposeAside`.
- [ ] `cargo test -p sorcerer-ide-view --test start_page --test notes_page`; commit.

### Task 3: `i`, `a` and `o` begin the first note

**Files:** `view/src/actions/action.rs`, `registry.rs`, `run.rs`, `view/src/view/noting.rs`, `view/src/keys/vim.toml`; test
`view/tests/notes_page.rs`.

**Interfaces:** the action `first_note` (`AgentAction::FirstNote`), which can run only while the notes show no block.

- [ ] Tests: `i h e l l o` at once gives `0 note: hello`; `u` twice brings the page back; with a block there, `i`, `a` and `o`
  do what they did.
- [ ] `cargo test -p sorcerer-ide-view`; commit.

### Task 4: both panes at the start

**Files:** `view/src/buffers.rs`, `window/src/document_window.rs`, `window/src/start.rs`; tests `view/tests/panes.rs`,
`window/tests/panes.rs`.

**Interfaces:** `Buffers::open_with_both()`, `Wanted::BothWhereTheyFit`; `DocumentWindow::take_in_the_notes` calls nothing new,
`start.rs` calls `DocumentWindow::open_with_both_panes`.

- [ ] Tests: 121 columns give `Panes::Both { left: 59 }` and the keys in the code; 81 give one pane, no notice, and two at 82;
  `space v` in the narrow one says why; with no notes there is one pane; `space v` closes the second pane.
- [ ] `cargo test -p sorcerer-ide-view -p sorcerer-ide-window`; commit.

### Task 5: the documents

- [ ] `docs/architecture.md`, `CLAUDE.md`, `.sorcerer/scry.toml`, `README.md`, `CONTRIBUTING.md`; `spellbook check`, clippy, the
  Windows lint; commit. Then one review of the whole branch.
