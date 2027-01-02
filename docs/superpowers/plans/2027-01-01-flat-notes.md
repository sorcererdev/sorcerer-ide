# Flat notes: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** the notes are one flat list in which only an exchange (a question or a task, its answer, the code that it changed) belongs
together, and an agent that the editor started offers code in place of showing it.

**Architecture:** the depth on a role is replaced by one link, `of`, on an answer and on code. `documents`' domain reads exchanges
from that link and keeps each in one piece wherever an order of blocks is made. Closing is of one block and no run. What an agent
offers is held in `documents` by its session until the end of its task is written, as `review` holds what it changed.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window`.

**Spec:** `../specs/2027-01-01-flat-notes-design.md`, approved on 2027-01-01.

## Global constraints

- Nothing says or draws a relationship but those of an exchange, to a person or to an agent.
- No text is lost, whichever block goes, moves or is read from an old store.
- No key waits for an agent, and nothing that arrives moves or closes a block that has a cursor in it.
- The store of the documents becomes format 9 and reads 1 to 9. The kind `note` is `text` everywhere: code, messages, store, screen.
- Code is changed through the `mcp__sorcerer__` tools, and saved before `cargo`. Commits are signed off.
- Each task ends with its tests, `cargo clippy --workspace --all-targets` and `spellbook check` passing, and a commit. A task that
  changes a rule in `CLAUDE.md`, `docs/architecture.md`, `.sorcerer/scry.toml` or `rules.toml` changes that text with it.

## Review focus

- `space x` on a question, its answer arrives while it is away, then `u`: the question, the answer and the code come back in one
  piece (Task 2).
- A later task takes a piece of code from an earlier exchange, then the move of the earlier one is undone: both are in one piece,
  and the code stays with the later (Task 4).
- `gg`, `G`, `V` over a closed block, `dd` on it, paste beside it and a search for a word that only it has: nothing in it changes,
  nothing of it is copied, and no cursor is lost (Task 7).
- The file of a closed piece of code is changed on the disk or deleted: the header says so, and opening it shows the text as it is
  (Task 7).
- An agent offers a place twice, a file that Git ignores, or 21 places: each once, never the ignored one, and the reply says what
  was left out (Task 5).

### Task 1: the link, beside the depth

**Files:** `src/documents/internals/domain/role.rs`, new `src/documents/internals/domain/exchanges.rs`,
`src/documents/internals/adapters/json_role.rs`, `json_document_store.rs`, new `adapters/old_depths.rs`; tests new
`tests/documents_exchanges.rs`, `tests/documents_kept.rs`.

**Interfaces:**

- `RoleKind::{Text, Question(Asking), Task(Asking), Answer { of: Option<BlockNumber> }, Code { of: Option<BlockNumber> }}`. `of` is
  `None` for code that a person put there, and for an answer whose question is long gone.
- `Begins::{Anew, From(BlockNumber)}`. `Role::depth` stays until Task 6.
- `Document::exchange_of(&self, BlockNumber) -> Vec<BlockNumber>`: the shown blocks of its exchange, head first, or it alone.
- `Document::in_one_piece(self) -> Document`: behind each head its answer and then its code, each in the order it had. What stood
  between comes behind the exchange. One whose head is not in the document stays where it is. Away blocks follow the same rule.
- `old_depths::flat(Vec<KeptBlock with its depth>) -> Vec<KeptBlock>`, the one place that reads depths. `kernel/nesting.rs`
  moves into it in Task 6.

- [ ] Tests of `exchange_of` and `in_one_piece`: text, question, text, answer `of` 2 gives question, answer, text, text; two
  exchanges with their blocks mixed; an answer with no head; a second call changes nothing.
- [ ] Tests of the store, one each: format 8 with the nested notes of the spec's part 2 opens flat, in one piece, every block there
  once; an answer under a question is `of` it; code right under an answer, or under a task that is not open, is `of` the task and
  closed; code under a text or an open question is `of` nothing; `from_above` is the nearest question or task above, as deep and
  under the same block, done or not, else `Anew`; each block that was folded away is closed, and the block that they were
  folded under is open; written again it is format 9 and reads the same.
- [ ] `cargo test --test documents_exchanges --test documents_kept --test documents_roles`; commit.

### Task 2: moving, taking out and undoing by exchanges

**Files:** `src/documents/internals/domain/{moving,runs,blocks_turned,adding,document,groups}.rs`,
`src/documents/commands/{move_block,remove_block,remove_all_blocks,make_block}.rs`; tests `tests/documents_moving.rs`,
`documents_runs.rs`, `documents_laid_out.rs`.

**Interfaces:**

- `Direction::{Up, Down}`. `Moved { block, from: Spot, to: Spot }`, `Stood { block, at: Spot }`, `Spot { behind: Option<BlockNumber> }`,
  where `behind` names the first block of what stands above, and `None` is the top.
- `Place::LastUnder` goes. `Place::Behind(n)` is below the exchange of `n`. `Document::with_order(self, Vec<Block>) -> Document` is the
  only function that gives a document another order or another set of blocks, and it ends with `in_one_piece`.
- `goes_with(n)`: the exchange for a question, a task or an answer, and `n` alone for a text and for code.
  `all_but_those_at_work()` leaves the exchanges at work.

- [ ] Tests: in text, question, answer, question, answer, text each block goes to both ends by `Up` and `Down`, one step for each
  exchange or text it passes, and the undos bring back the first order; at an end it is `NowhereToMove`; moving the answer moves the
  question; `goes_with` of a question leaves its follow-up, and of a piece of code is that piece; clearing keeps an exchange at
  work; the first line of the review focus.
- [ ] A test over made-up orders, with a fixed seed: 1,000 runs of 30 steps (make, move, take out, undo, redo, an answer that
  comes, clear). After each step every exchange is in one piece and no block is there twice.
- [ ] Runs, `with_it_last_under`, `depth_at` and what follows go. `cargo test -p sorcerer-ide --test documents_moving --test
  documents_runs --test documents_laid_out --test documents_exchanges`; commit.

### Task 3: closing one block

**Files:** `src/documents/internals/domain/folding.rs` (to `closing.rs`), `src/documents/commands/fold_block.rs` (to
`close_block.rs`), `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`; tests `tests/documents_folding.rs` (to
`documents_closing.rs`), `tests/protocol_notes.rs`.

**Interfaces:** `Shut::{Open, Closed}` in place of `Fold`; `close_block(&Documents, &CloseBlockRequest { document, block, shut })`;
on the wire the request `{"ask":"close_block","document":"notes","block":3,"closed":true}` and `WireRole::closed`. In the store the
field is `closed`, and `folded` is read from format 5 to 8.

- [ ] Tests: a closed block is in every list, with its text; closing is no step, and an undo passes over it; an undo or a redo that
  changes the text of a closed block opens it; one that only moves it or brings it back leaves it closed; any block with a role can
  be closed, and one with none is refused as `has_no_role`.
- [ ] `in_sight`, `topmost_of` and `nothing_under_it` go. Run the two test files; commit.

### Task 4: the notes by the link

**Files:** `src/notes/internals/domain/{list,seen,old_notes}.rs`,
`src/notes/commands/{write_answers,make_here,put_code,ask_from_code,give_block,open_blocks}.rs`,
`src/documents/commands/show_code_under.rs` (to `show_code_of.rs`); tests `tests/notes_{list,blocks,going_on,code,seen,putting_code,opened}.rs`,
`tests/documents_code_under.rs` (to `documents_code_of.rs`).

**Interfaces:**

- `NotesList::place_for(at) -> Place`, the same for all that is made and for code: behind what `at` is in, or the bottom.
- `NotesList::begins_at(at) -> Begins`: `From` the head where `at` is in an exchange and not a piece of code, else `Anew`.
- `NotesList::goes_on_from(n) -> Option<&ConversationId>`: that of the block it begins from where that one is done and has one; else what
  that one went on from, and so on; `None` once one is not there.
- `show_code_of(&Documents, &ShowCodeOfRequest { document, of: BlockNumber, code: Vec<CodeToShow> })`.

- [ ] Tests: a question that is made in a text begins anew and right below it; one made in an exchange goes on from it after both
  were moved; where that one failed it goes on from the one before; an answer comes right behind its question though a text was made
  there meanwhile; code of a task comes closed, behind the answer, and behind the task where there is none; a later task takes the
  same lines, but not with a cursor in them, nor code that a person put there; code put in with the cursor in an exchange is below
  it and `of` nothing; the second line of the review focus.
- [ ] Tests of `seen`: no line has blanks before it; the headings are `text:`, `question:`, `answer to the question above:`, `code that the task
  above changed, src/clock.rs, lines 35 to 37:`, and a follow-up says nothing of what it goes on from. The one that is asked says
  so, as now.
- [ ] `cargo test` of these files; commit.

### Task 5: agents offer

**Files:** new `src/documents/internals/domain/offers.rs`, `src/documents/commands/{offer_blocks,show_offered}.rs`,
`src/documents/queries/offered_by.rs`, `src/agents/queries/was_started_here.rs`, `src/notes/commands/show_offered_here.rs`;
`src/tool_server/commands/call_buffer_tool.rs`, `src/tool_server/queries/buffer_text.rs`, `src/tasks/internals/domain/instruction.rs`,
`src/notes/commands/write_answers.rs`, `src/protocol/`; tests new `tests/documents_offers.rs`, `tests/notes_offers.rs`,
`tests/tool_server_buffer.rs`, `tests/protocol_notes.rs`.

**Interfaces:**

- `Offered { file: FilePath, mark: Option<NodeMark>, lines: (usize, usize), by: String, why: Why }`. `None` is the whole file. The mark finds the node
  again after an edit, as for a kept block.
- `offer_blocks(&Documents, SessionNumber, Vec<Offered>)`, held in memory; `offered_by(&Documents, SessionNumber) -> Vec<Offered>`.
  `write_answers` puts them on the block (`Asking::offered`), which is in the store, and forgets them in memory.
- `was_started_here(&Agents, SessionNumber) -> bool`: the session was claimed with a ticket.
- `show_offered_here(&Notes, BlockNumber) -> OfferedShown { first: Option<BlockNumber>, gone: usize }`, and `Step::ShowedOffered`, which one undo of
  `main` takes back. The blocks are `Brought` by the agent. A place that is shown already is gone to and not added.
- On the wire: `WireRole::offered: usize` on the question or the task, and the request
  `{"ask":"show_offered","block":4}` with the reply `offered_shown`.

- [ ] Tests: `add_blocks` of a started session leaves `main` as it is and replies `offered: the person sees them when they want to`;
  its `remove_blocks` is refused as `only_the_person`; a session without a ticket does both as before; the places are on the
  block after the end, also of a task that failed, and after a new start of the core; an edit above a place does not lose it; one that
  is deleted is counted in `gone`; one undo takes them out; the last line of the review focus.
- [ ] The instruction says: `` `add_blocks` offers code to the person, and shows nothing by itself. Use it where code says more than words. ``
- [ ] `cargo test` of these files and `--test tasks`; commit.

### Task 6: the depth goes

**Files:** `role.rs`, `json_role.rs`, `src/protocol/messages.rs`, `answer.rs`, `src/kernel/nesting.rs` (into
`adapters/old_depths.rs`), `view/src/layout.rs`, `view/src/selections/row_starts.rs`, `view/src/view/{noting,kept_as_it_is}.rs`,
`view/src/older_core.rs`; tests: `tests/kernel_nesting.rs` and `view/tests/depth.rs` go, `tests/protocol_{roles,notes}.rs`,
`view/tests/{notes_tree,indentation}.rs`.

**Interfaces:** `Role { kind }`; `WireRole::{kind, of, closed, state, …}` with `of` left out where there is none; the request `open_flat_notes` in place of
`open_note_blocks`, which is refused as `older_window` from now on, as `open_notes` is.

- [ ] Tests: no block is drawn with blanks before it; `open_note_blocks` is refused, and the code of such a window still works; a
  new window with a core that does not know `open_flat_notes` shows `the core is older than this window and cannot do that: restart it` in the
  notes, and its code works.
- [ ] `inset_of`, `Row::inset`, `nesting_of` and the exceptions for `kernel/nesting.rs` in the rules go.
  `grep -rn 'depth' src/documents src/notes src/protocol` finds `old_depths.rs` alone.
- [ ] `cargo test --workspace`; commit.

### Task 7: the keys and the closed block in the view

**Files:** `view/src/keys/vim.toml`, `view/src/actions/action.rs`, `view/src/arrange_step.rs`, `view/src/view/{noting,kept_as_it_is,operators}.rs`,
`view/src/layout.rs`, `view/src/role_header.rs`; tests `view/tests/{notes,notes_rules,notes_tree,role_header,random_keys}.rs`, new
`view/tests/closed_block.rs`.

**Interfaces:** to all that reads positions a closed block is **an empty text with one row, which is its header row**:
`DocumentText` gives it no byte but 0. So operators, selections, copies and searches have nothing of it, with no case of their own.
The layout alone knows that its row is the header's. The copy keeps the whole text.

- [ ] Tests: `tab` closes the block with the cursor, which is on the header then, and opens it with the cursor on its first line;
  `j` and `k` pass it as one row; `enter` opens it and gives nothing; `i`, `a` and `o` open it first, and where nobody types they make a
  text below the exchange; `space x`, `alt-j` and `alt-k` work on it; the third and the fourth line of the review focus.
- [ ] Tests of the keys: `alt-j` with the `∆` that a Mac types with it moves the block and types nothing; `alt-h` and `alt-l` are
  not bound; the cursor stays on its character through a move; `backspace` in an empty text leaves it, whatever is beside it.
- [ ] Tests of `enter`: with `offered` on a question it asks `show_offered` from the question and from its answer, goes to the code
  and says `2 of them are gone` where some are; on a task that is done places come before its first change; with none all is as now.
- [ ] Headers: `text`, `answer · 3 places`, and `■ task  done 12-31 15:52 · 2 changed · 3 places` where there is no answer; one place is
  `1 place`. The list of keys names what each does: `show or hide this block`, `move this, and its answer, down`.
- [ ] `cargo test -p sorcerer-ide-view`; commit.

### Task 8: the whole

- [ ] `CLAUDE.md`, `docs/architecture.md`, `.sorcerer/scry.toml` and `rules.toml` read through against the code: the paragraphs on blocks
  that go with what is under them, on follow-ups, on code under an answer and on who shows code. The status of the spec.
- [ ] `cargo test --workspace`, clippy for Windows too, `spellbook check`, `spellbook sync --check`.
- [ ] A trial core and window on a copy of this repository with its real notes of format 8: the order, the texts and the closed blocks
  are compared with those before. `SORCERER_HISTORIES` is set to a folder of its own.
- [ ] One review of the whole branch by the most capable model, with the spec and the review focus. Fix, and merge once CI passes.
- [ ] Ask the person about installing it. Before that the store and `.sorcerer-ide/blocks/` are copied, as an older core
  cannot read format 9.
