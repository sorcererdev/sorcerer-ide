# The rules of the notes, and level start pages: design and implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Status:** approved by the person on 2027-01-01 after they tried step 7 in the window. Built in one session, with one review
at the end. The live progress of an agent comes after this, in a plan of its own.

**Goal:** nothing in the notes looks as if it can be changed when a change would do nothing, what was asked and answered is one
thing, the notes can be cleared at any time, and the two start pages are level.

**Architecture:** whether a block can be typed in is one fact of its role (`RoleKind::is_kept_as_it_is`). The core refuses an
edit by it and passes over an undo by it. The view asks the same of the role that it was sent, refuses without asking the core,
and gives the mapping a context, `text`, so that the keys that begin to type make a note there. What goes with a block that is
taken out is worked out in the core alone, so no message changes.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window`.

## What was decided

1. **A question or a task is kept as it is from when it is sent, and an answer always.** One that failed or was stopped can be
   changed and sent again. Code under it can be changed: it is the code itself. Else: only the answer is kept.
2. **`i`, `a`, `I`, `A`, `o` and `O` there make an empty note below the whole exchange,** as deep as it and not under it. So
   the note stays when the exchange goes. Any other key that would change the text says why it does not. Else: the note is
   under the answer.
3. **`space x` on a question, a task or an answer takes out all of the exchange, and what goes on from it.** A note between them
   stays, and so does a follow-up that an agent is at work on. One undo brings all back. Else: the follow-ups stay.
4. **`space X` clears the notes.** What an agent is at work on stays, with what it is under and all that is under it, so that no
   agent changes code out of sight and an undo finds each block its place. One undo brings all back.
5. **The cursor is hollow where nothing can be typed.** It says so at the place where the person looks, and without a word.
6. **Both start pages have the same rows:** a drawing of 6, an empty one, a greeting, a purpose, an empty one and 6 keys. Each
   part is in the middle of the page. The notes have a spellbook that sparks climb out of. Else: a hat on both sides.

## Global constraints

- No text is lost: what goes is brought back by one undo, and its files stay on the disk as before.
- No key waits longer than it did. No message and no store changes.
- No file of `view/src/` or `window/src/` names a mode.
- A page is 40 columns wide at most with the keys of the built-in mapping.

## Review focus

- `u` after a question was sent: it changes no word of the question, and takes back what was done before it. (Task 1)
- `backspace` at the beginning of a note below an answer: the answer stays as it is. (Task 2)
- A selection that reaches from a note into an answer, and `d`: nothing goes, and the reason is said. (Task 2)
- `space X` with one agent at work: its question stays, with what it is under, and nothing else. (Task 1)
- A person's own mapping with a longer key: the two pages stay level. (Task 3)

### Task 1: the core

**Files:** `src/documents/internals/domain/role.rs`, `runs.rs`, `refusal.rs`; `src/documents/commands/type_in_blocks.rs`,
`undo.rs`, `remove_block.rs`, `remove_all_blocks.rs`; `src/protocol/commands/answer.rs`; test `tests/notes_rules.rs`.

**Produces:** `RoleKind::is_kept_as_it_is(&self) -> bool`; `Document::goes_with(BlockNumber) -> Vec<BlockNumber>`;
`Document::all_but_those_at_work() -> Vec<BlockNumber>`; `DocumentsRefusal::KeptAsItIs { block }`, on the wire `kept_as_it_is`.

- [ ] Tests: an edit in a sent question, a done one and an answer is refused; in a failed one and in a note it is made; an undo
  leaves a sent question alone; taking out an answer takes the question, the follow-up and the code, and leaves a note; one undo
  brings all back; clearing leaves the one at work.
- [ ] They fail, then the code, then they pass: `cargo test -p sorcerer-ide --test notes_rules`.

### Task 2: the view and the cursor

**Files:** `view/src/role_header.rs`, `context.rs`, `keys/built_in.rs`, `keys/key_state.rs`, `keys/vim.toml`, `frame.rs`,
`actions/run.rs`, `view/from_core.rs`, `view/the_view.rs`, `view/for_actions.rs`; `window/src/theme.rs`, `frame_element.rs`; test
`view/tests/notes_rules.rs`.

**Consumes:** the role on the wire. **Produces:** the context `text` with the values `to_change` and `to_read`;
`CursorShape::Hollow`.

- [ ] Tests: each key that begins to type makes a note below the exchange; `d d`, `x` and `p` change nothing and say why;
  `space q` still goes on from it; `space X` clears the notes and `u` brings them back; the cursor is hollow there only.
- [ ] They fail, then the code, then they pass: `cargo test -p sorcerer-ide-view`.
- [ ] Commit tasks 1 and 2 with the documents that say how the notes work.

### Task 3: the start pages

**Files:** `view/src/start_page.rs`; tests `view/tests/start_page.rs`, `view/tests/notes_page.rs`, `window/tests/start_page.rs`.

- [ ] Tests: both pictures as they are in the design; the same rows for both; each part in the middle; the sparks climb; a low
  window has no drawing on either side.
- [ ] They fail, then the code, then they pass: `cargo test -p sorcerer-ide-view --test start_page --test notes_page` and
  `cargo test -p sorcerer-ide-window --test start_page`.
- [ ] Commit.
