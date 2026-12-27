# Window, part 3, the view's half: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The window edits: typing, `d` and `c`, paste, undo, redo, repeat and save, with an agent's
change appearing while a person watches.

**Architecture:** The view stays a value that takes input and says what to send. An action that edits
gives a request, and its row pauses until the reply; keys queue meanwhile. The copy and the
selections follow numbered changes, from replies and from pushes. The link gives messages and
connects again by itself; the window reads it on a thread, waits up to 4 ms for an echo, and holds the
system's input handler. Two small core tasks make a panic in the event thread and a refused undo
recoverable.

**Tech Stack:** Rust (core 1.90, view and window 1.100), GPUI 0.3.0. One new direct dependency, on
macOS only: `async-channel` 2.5, already in `Cargo.lock` through GPUI.

**Spec:** [the design of part 3](../specs/2026-12-26-window-3-edits-design.md), sections 2, 5.2 to
5.9, 6, 8 and 9; [the window design](../specs/2026-12-25-window-design.md), sections 5.6, 5.7 and 7;
and ["For the window's half"](../../reports/2026-12-26-window-3-core.md#for-the-windows-half). Read all
three before a task.

## Global Constraints

- The rules of `CLAUDE.md` hold for every task, and the ten rules of "How the code reads".
- Every change to a file's text goes through the `mcp__sorcerer__` tools, and a file is saved before
  `cargo` or `git` reads it. No `sed` on a repository path, not even to read. The one exception is
  `view/tests/neovim/expected.json`, which only `record.lua` writes.
- A new module is a new file and then `spellbook sync`. The generators are for the core's features.
- No Git worktree. Tasks run one after another on the branch `window-3-view`.
- `view/` does no I/O outside `view/src/link/` and names no toolkit type. No file of `view/src/` or
  `window/src/` names a mode (`normal`, `visual`, `insert`) in code; `vim.toml` does.
- No key is handled outside the mapping. An unbound typed character is the only default.
- No text is painted that the core has not confirmed, but for a composition that is still open.
- Every module file of `window/src/` starts with `#![cfg(target_os = "macos")]`, and
  `cargo build --workspace` passes on every system.
- Tests do not sleep, touch the network or share state. A test that needs a late reply holds it back
  by hand.
- Every new action has its sentence in `view/src/actions/registry.rs`, its text form in `action.rs`,
  and an arm in each function of `run.rs` that asks a question of an action.
- The numbers of the design are the tests' numbers: `fixed_clock.rs` version A is 1,046 bytes and
  starts `5613ed51`; B (after `(` at 1037) starts `769010e9`; C (after `)` at 1038) starts `f7dc094e`.
  Line 36 is bytes 1020 to 1037; `self` starts at 1028 and `time` is 1033 to 1037.
- Every task ends with: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo test --workspace --no-fail-fast`, `spellbook check`, `spellbook sync --check`, then
  one signed-off commit (`git commit -s`), in a command of its own. Below, "the closing commands".
- Plain words, short sentences and British spelling in every comment and document.

## Calls this plan makes, open to overrule

**1 needs the maintainer's ruling before Task 4.** The rest are the author's.

1. **A second `u` goes past a group that cannot be undone** (Task 4). Today an undo refused as
   `changed_since` stays the newest and blocks every older one. Planned: the first `u` says why; if
   nothing was typed since, a second `u` tries once more, and if it is still refused forgets that
   group and undoes the one before. The price is that the forgotten group can no longer be undone.
   To keep today's behaviour, strike Task 4: no other task leans on it.
2. **A gap in the numbers is closed by reading the document again**, not by waiting for the push that
   fills it, as the core's report proposes. Both end in the same text, and this cannot wait for ever.
   The pushes that come later are skipped by their numbers.
3. **`c w` is not `move next_word_end`**, as section 5.2 of the design writes it. Tried in Neovim: `c w`
   on the last letter of `one` changes that letter alone, and on three blanks the blanks alone, where
   `e` would go on to the next word. So there is a target `end_of_the_run`: the end of the word or of
   the blanks the head is in. The design's example gives the same bytes.
4. **`escape` while typing is `["move left", "set mode normal"]`**, the other way round than section
   5.5. Setting the mode first rests the head on the last character, and `move left` would then go one
   too far: after `c w now escape` the cursor has to be on the `w`.
5. **The rows into typing set the mode first**, but for `o` and `O`: `rests = "anywhere"` is then in
   force, so `a` and `A` can pass the last character. A `cancel` after it drops the count.
6. **An operator is recorded when it acts**, not when it waits: `c` and `w` are two rows and one
   change. A record has one count and one register, those that waited when its first edit was made.
7. **The indent that `c c` keeps is an indent nobody typed**, as after `enter` and `o`: `c c escape` on
   `  b` leaves an empty line in Neovim.
8. **An empty block that is shown has one empty line**, so that there is somewhere to type after `d d`
   on the only line. A block that is lost or behind has none, as today.
9. **A line the view makes at the very end of a text with no last line end gets a line end of its
   own**: `enter` at the end of `a` gives `a\n\n`. A last line end has no line after it here, so the
   cursor would have nowhere to stand.
10. **`tab` while typing puts in a tab character**, as Neovim does. The design does not name the key. A
    person's mapping can bind it to spaces.
11. **While the connection is gone, moving works and editing says so.** An edit in flight when it closes
    is never sent again: it may have landed. The status row asks to look at the last thing typed.
12. **`P` over a selection does as `p`**: the register then holds what was there. Neovim keeps the
    register for `P`; the Neovim file marks it.

## Review Focus

Each line names where its test lives.

1. **The connection closes with an edit in flight**: the key is not made twice, nothing hangs, and
   typing works once connected again. (Task 13.)
2. **An agent changes the text above while an operator waits, or while a composition is open**: the
   operator and the composition act on the text the cursor was on. (Tasks 9 and 14.)
3. **A file with `\r\n` line ends** under `enter`, `o`, `d d`, `p` and backspace at a line's start: no
   line is left with half a line end. (Tasks 7, 9, 10 and 11.)
4. **The last line of a file with no line end, and an empty file**: `d d`, `o`, `p` and typing leave the
   cursor on a line that exists. (Tasks 7, 9, 10 and 11.)
5. **A refusal in the middle of a row with keys queued behind it**: the row ends, the queued keys still
   run once each, in order. (Task 7.)

## Files

| File | Holds |
|---|---|
| `view/src/keys/key_state.rs` (new) | The mapping, the contexts, what waits, the keys so far, the prompt |
| `view/src/selections/whole_lines.rs` (new) | The whole lines from here to there |
| `view/src/selections/following.rs` (new) | A byte, a selection and a landing followed through edits |
| `view/src/copy.rs` | The copy, now also from numbered changes |
| `view/src/exchange.rs` (new) | What is to be sent, what is awaited, the paused row, the queue |
| `view/src/actions/row.rs` (new) | A row of actions that can stop and go on |
| `view/src/actions/edits.rs` (new) | The edits of one action, and where they leave the heads |
| `view/src/actions/typing.rs` (new) | The edits of `insert_text`, `delete_back`, `break_line`, `open_line` |
| `view/src/actions/pasting.rs` (new) | The edits of `paste` |
| `view/src/changes.rs` (new) | The open change, its group, its given indents, and the record for repeat |
| `view/src/composition.rs` (new) | A composition that is open |
| `view/src/link/reading.rs` (new) | Reading messages for as long as the window runs, and connecting again |
| `window/src/messages.rs` (new) | Messages from the reading thread to the window, and the wait for the echo |
| `window/src/text_input.rs` (new) | The system's input handler |

---

### Task 1: The state of the keys leaves `view.rs`

**Files:**
- Create: `view/src/keys/key_state.rs`
- Modify: `view/src/view.rs`, `view/src/actions/run.rs`
- Test: `view/tests/keys.rs`, and every test of the view as it stands

**Interfaces:**
- Produces:
  ```rust
  /// The mapping and all that the keys pressed so far have left. `waiting` and `prompt` are always
  /// in step with the contexts of the same names.
  pub struct KeyState { /* mapping, context, waiting, keys_so_far, prompt: private */ }
  impl KeyState {
      pub fn at_the_start(mapping: Mapping) -> KeyState;
      pub fn mapping(&self) -> &Mapping;
      pub fn context(&self) -> &Context;
      pub fn waiting(&self) -> &Waiting;
      pub fn prompt(&self) -> Option<&Prompt>;
      pub fn keys_so_far(&self) -> Option<&KeysSoFar>;
      pub fn settings_in_force(&self) -> InForce;
      pub fn wait_for(&mut self, waiting: Waiting);
      pub fn set_prompt(&mut self, prompt: Option<Prompt>);
      pub fn set_context(&mut self, name: &str, value: &str);
      pub fn keep_the_keys(&mut self, keys: Option<KeysSoFar>);
  }
  ```

No behaviour changes.

- [ ] **Step 1: Write the failing test** `what_waits_and_the_prompt_are_always_in_the_contexts` in
  `view/tests/keys.rs`: on a `KeyState` of the built-in mapping, `wait_for` a waiting copy gives
  `waiting` = `operator`; `wait_for(Waiting::default())` gives `nothing`; `set_prompt(Some(..))` gives
  `prompt` = `open`, and `None` gives `closed`.
- [ ] **Step 2: Run** `cargo test -p sorcerer-ide-view --test keys` and see it fail to compile.
- [ ] **Step 3: Write `KeyState`** and have `View` hold one in place of its five fields. The view's
  public methods keep their names and answers.
- [ ] **Step 4: Run** `cargo test -p sorcerer-ide-view`. Expected: every test passes, none changed.
- [ ] **Step 5: The closing commands, and commit** `View: the state of the keys is one value`.

### Task 2: One home for whole lines

**Files:**
- Create: `view/src/selections/whole_lines.rs`
- Modify: `view/src/selections/{objects,targets,selection,pair_objects}.rs`
- Test: `view/tests/waiting.rs`, `view/tests/neovim/cases.toml`

**Interfaces:**
- Produces:
  ```rust
  /// The whole lines `first` to `last` of the document, counted from 0, line ends included. `None`
  /// where there is no such line.
  pub(crate) fn whole_lines(first: usize, last: usize, text: &DocumentText) -> Option<Covered>;
  /// The same for the lines that hold `from` and `to`, given in any order.
  pub(crate) fn whole_lines_between(from: Position, to: Position, text: &DocumentText) -> Option<Covered>;
  ```

- [ ] **Step 1: Write the failing test** `a_selection_to_the_line_end_takes_the_line_end` in
  `view/tests/waiting.rs`. In `one\ntwo\n`: `v $` covers `0..4`; `v $ y` puts `one\n` in the register
  as characters. In `one\r\ntwo\r\n`, `v $` covers `0..5`. On the last line of `one\ntwo`, `v $` covers
  `4..7`. If all pass already, say so in the report; the test stays as the guard `v $ d` leans on.
- [ ] **Step 2: Write the module** and have the four places call it: `lines` in `objects.rs`,
  `whole_lines` in `targets.rs`, `covered` for `Covers::WholeLines` in `selection.rs`, and the lines
  between brackets in `inside_brackets`. None of them keeps arithmetic of its own on line starts.
- [ ] **Step 3: Repair `with_its_ends`** if step 1 failed: a head on a line end covers that line end
  whole, one byte or two.
- [ ] **Step 4: Run** `cargo test -p sorcerer-ide-view`. Expected: pass, with the 339 Neovim cases.
- [ ] **Step 5: The closing commands, and commit** `View: whole lines are worked out in one place`.

### Task 3: The core recovers what a panic in its event thread missed

**Files:**
- Create: `src/documents/commands/catch_up.rs` (`spellbook new command`), `src/protocol/commands/close_watching.rs` (the same)
- Modify: `src/documents/internals/domain/{block,document,held_documents}.rs`,
  `src/protocol/internals/ports/link.rs`, its two adapters and `watchers.rs`, `src/main.rs`
- Test: `tests/documents_following.rs` or the file that holds the tests of `follow_changes`,
  `tests/protocol_pushes.rs`

**Interfaces:**
- Produces:
  ```rust
  /// Takes the blocks of every document through each change to their files that they have not followed.
  /// Nothing is told of those: a later `follow_changes` with one of them gives nothing.
  pub fn catch_up(documents: &Documents);
  /// Closes every connection that watches a document. Each client can read what was in line, and then
  /// gets `LinkError::NoCore`; it may watch again at once.
  pub fn close_watching(protocol: &Protocol);
  // on the port `Link`:
  fn close_the_watching(&self);
  ```

- [ ] **Step 1: Write the failing tests.**
  - `blocks_catch_up_with_what_was_never_followed`: a document with the block of `now` of version A;
    `at` is renamed and its event thrown away; `catch_up`; then `(` is typed in `now` and its event
    followed. The one `BlockChanged` told is that of `(`, with `51..51 "("`.
  - `what_was_caught_up_with_is_not_told_later`: the thrown-away event passed to `follow_changes` after
    `catch_up` gives nothing.
  - `closed_watchers_can_watch_again`, over both links: a watcher asked for its next message after
    `close_watching` gets `NoCore`; a second `watch` gets the document; a push after that arrives.
- [ ] **Step 2: Run them** and see them fail to compile.
- [ ] **Step 3: Write the two commands.** `catch_up` reads with `text_and_changes`, as `document_text`
  does, and marks the changes as told.
- [ ] **Step 4: In `src/main.rs`**, when `tell_of` panics: report, then `catch_up`, then
  `close_watching`, in that order, each under the same guard. A connection made between the two has a
  document that is caught up; the other way round, a change could be missed. The report's text no
  longer asks to close the window: it says that open windows connect again.
- [ ] **Step 5: Run the tests**, the closing commands, and commit `Core: windows start again after a
  panic in the event thread`.

### Task 4: A second undo goes past a group that is refused

**Strike this task if call 1 is overruled.**

**Files:**
- Modify: `src/documents/internals/domain/groups.rs`, `src/documents/commands/undo.rs`
- Test: `tests/documents_typing.rs`

**Interfaces:**
- Produces: no new public name. `Groups` remembers the group last refused as `ChangedSince`, and which
  way. Typing, a turned group and `without_edits_in` forget that memory.

- [ ] **Step 1: Write the failing tests** on version A as a whole-file block. Group 1 types `// a` at
  byte 0; group 2 types `x` at 1037; an agent's `replace_node` rewrites `now` whole, so that group 2 is
  refused as `changed_since`.
  - `the_first_undo_says_why_and_the_second_goes_on`: undo is refused as `changed_since`, and nothing
    changes; undo again gives `group: 1`, and `// a` is gone while the agent's text stays.
  - `typing_between_the_two_asks_again`: undo (refused); group 3 types `y` at 0; undo takes group 3
    back; undo is refused as `changed_since`.
  - `a_group_that_can_be_undone_by_then_is_undone`: undo (refused); the agent puts back the text it
    replaced, so that the undo is possible again; undo takes group 2 back. If the core still refuses
    that undo, keep the test with a change that does make it possible, and say so in the report.
  - `two_refused_groups_take_two_more_undos`: with groups 1 and 2 both refused, undo three times gives
    the refusal of 2, the refusal of 1, and then `nothing_to_undo`.
  - The first test again for `redo`.
- [ ] **Step 2: Run them** and see the second undo refused.
- [ ] **Step 3: Implement** in `after_the_refusal` and `taken_back`: try the newest; if it is refused as
  `ChangedSince` and was the one refused last that way, forget it and try the next, once.
- [ ] **Step 4: Run** `cargo test --test documents_typing`, put the rule in the doc comments of `undo`
  and `Groups::after_the_refusal`, the closing commands, and commit `Documents: a second undo goes past
  a group that is refused`.

### Task 5: The link gives messages, and tests keep their core

**Files:**
- Modify: `view/src/link/{core_link,in_process_core,in_process_core_link,socket_core_link,settle}.rs`,
  `view/src/input.rs`, `view/src/view.rs`
- Modify: `view/tests/support/{core,keys,recording_link,documents}.rs`, `view/tests/neovim.rs`,
  `view/tests/neovim/{record.lua,cases.toml,expected.json}`
- Test: `view/tests/opening.rs`, `view/tests/neovim.rs`

**Interfaces:**
- Produces:
  ```rust
  // CoreLink
  fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError>;
  // Input
  FromCore(Message),
  // InProcessCore: serves, and on a second thread follows, pushes and settles, as src/main.rs does
  pub struct InProcessParts {
      pub protocol: Arc<Protocol>, pub workspace: Arc<Workspace>,
      pub documents: Arc<Documents>, pub announced: Announced,
  }
  pub fn serving(parts: InProcessParts) -> Result<InProcessCore, LinkError>;

  // view/tests/support/keys.rs
  /// A view with its core and its link: each key is pressed and the exchange settled after it.
  pub struct Desk { pub view: View, pub link: RecordingLink, pub core: TestCore }
  impl Desk {
      pub fn on_version_a() -> Desk;
      pub fn on_text(text: &str) -> Desk;
      pub fn with_mapping(toml: &str, text: &str) -> Desk;
      pub fn at(self, byte: usize) -> Desk;
      pub fn press(&mut self, keys: &str);
      /// Gives the view the pushes that have come, up to change `number` of the first block's file.
      pub fn take_pushes_up_to(&mut self, number: u64);
      /// Presses keys and sends what the view asks, without taking a reply.
      pub fn press_with_the_reply_held(&mut self, keys: &str);
      pub fn let_the_reply_come(&mut self);
      pub fn text(&self) -> String;
  }
  // TestCore
  pub fn agent_replaces(&self, file: &str, first_line: &str, text: &str);
  ```

The view ignores a push until Task 6. The window compiles with the new `Input` and does as before.

- [ ] **Step 1: Write the failing tests** in `view/tests/opening.rs`:
  `a_push_comes_over_the_in_process_link` (a second client types `(` at 1037; the link's next message is
  `Push::BlockChanged` with number 1 and the edit `1037..1037 "("`), and
  `settling_takes_a_push_between_two_replies` (a push in line before a reply does not end `settle`).
- [ ] **Step 2: Change the link and the core in memory** (`Workspace::in_memory_announcing()`, and
  `Announced::end` when it is dropped, so that its thread ends). Write `Desk`.
- [ ] **Step 3: Have the Neovim files hold the text.** `record.lua` gives `text`, the buffer's lines
  joined by `\n`, and sets the buffer up so that no undo takes the text itself away: `undolevels` is -1
  around `nvim_buf_set_lines` and 1000 after. `NAMED_KEYS` gains `backspace` `<BS>`, `enter` `<CR>`,
  `ctrl-r` `<C-r>` and `tab` `<Tab>`. `Outcome` gains `text`, compared without one last line end on either
  side, and `gives` ends with it, quoted. The header of `cases.toml` says so, and that a case that
  begins typing ends with `escape`, as the script leaves typing by itself at the end.
- [ ] **Step 4: Run the script and read the difference.** Expected: every case gains its `text`, equal to
  the text it began with, and nothing else changes. The five cases marked `differs` gain it in `gives`.
- [ ] **Step 5: Run** `cargo test --workspace`, the closing commands, and commit `View: the link gives
  pushes too, and the Neovim files hold the text`.

### Task 6: The copy and the selections follow changes

**Files:**
- Create: `view/src/selections/following.rs`
- Modify: `view/src/copy.rs`, `view/src/shown_document.rs`, `view/src/view.rs`,
  `view/src/selections/{selection,selection_set}.rs`, `view/src/input.rs`
- Test: `view/tests/following.rs` (new)

**Interfaces:**
- Produces:
  ```rust
  /// Where text put exactly at a place leaves it.
  pub enum TextAtThePlace { GoesAfterIt, GoesBeforeIt }
  /// `byte` after `edits`, each measured in what the one before left. Inside removed text it goes to
  /// where that text was; `GoesBeforeIt` then also puts it past what came in its place.
  pub fn byte_after(byte: usize, edits: &[WireEdit], at_it: TextAtThePlace) -> usize;

  // DocumentCopy
  /// The copy with `changes` applied, in the order of their numbers, and what was applied.
  pub fn after_changes(self, changes: &[WireBlockChange]) -> (DocumentCopy, Applied);
  pub struct Applied { pub changes: Vec<WireBlockChange>, pub left: Left }
  /// Whether the copy is in step with all it was told.
  pub enum Left { Nothing, ToReadAgain }

  // Input
  /// A moment has passed since the view asked for one (`View::wants_a_moment`).
  AMomentPassed,
  // View
  pub fn wants_a_moment(&self) -> bool;
  ```

The rules:

- For a block at change `n` and version `v`: a change numbered `n` or less is skipped; `n + 1` whose
  `old` is `v` is applied, and moves version, number and lines on even with no edits; anything else
  leaves `ToReadAgain`, and the copy is not touched by it.
- `ToReadAgain`, a push for a block that is `behind`, and `AMomentPassed` while a block is `behind` make
  the view ask for `DocumentText`, once at a time and never while another request is in flight.
- `unsaved`: the copy keeps the version on the disk where it knows it (from a block that came with
  `unsaved: false`, and from `FileSaved`). A block is unsaved when its version is another. Where the
  version on the disk is not known, and after a change whose author is `disk`, an undo or a redo leaves
  the mark as it is and the document is read again.
- A push moves the selections with `GoesAfterIt` and then rests them. It does not touch what waits, the
  keys so far, the notice or the status. A head that was in the window stays in it; one that was not does
  not move the window.
- When a document read again has another text than the copy, the heads go to the nearest place, as in
  part 2.

- [ ] **Step 1: Write the failing tests.** `byte_after`, on the edit `10..14` → `xy`:

  | Byte | `GoesAfterIt` | `GoesBeforeIt` |
  |---|---|---|
  | 9 | 9 | 9 |
  | 10 | 10 | 12 |
  | 12 | 10 | 12 |
  | 14 | 12 | 12 |
  | 20 | 18 | 18 |

  and on the insert `10..10` → `ab`: 10 gives 10 and 12.

  On version A, with a second client:
  - `an_agents_edit_above_moves_the_head`: head at 1033; the agent renames `at` to `at_time`, 5 bytes
    longer; the head is at 1038, on the `t` of `time`.
  - `text_at_the_head_goes_after_it`: head at 1037, `rests = "anywhere"`; another window types `(`
    at 1037; the head stays at 1037.
  - `a_change_had_already_is_skipped`: the same push twice changes the text once.
  - `a_gap_is_closed_by_reading_again`: changes 1 and 3 are given; the view asks for `DocumentText`,
    and shows the core's text after its reply; change 2 then changes nothing.
  - `a_change_elsewhere_moves_the_version_on`: a block of `now` alone, `at` renamed: the text is the
    same, the version and `last_change` are not.
  - `an_undo_back_to_the_saved_text_clears_the_mark`, `a_save_elsewhere_clears_the_mark`.
  - `a_push_moves_no_window`: the window at the top, the head on line 36 out of sight; a push at line 1
    leaves the top row where it was.
  - `a_push_leaves_what_waits`: `3 y`, a push, `j`: the copy is of four lines.
  - `a_block_that_is_behind_is_read_again_after_a_moment`.
- [ ] **Step 2: Run them** and see them fail.
- [ ] **Step 3: Implement.** The laying out again of a changed block stays whole, as today.
- [ ] **Step 4: Run** `cargo test -p sorcerer-ide-view`, the closing commands, and commit `View: the copy
  and the selections follow changes`.

### Task 7: A row that pauses, and typing

**Files:**
- Create: `view/src/exchange.rs`, `view/src/actions/{row,edits,typing}.rs`
- Modify: `view/src/view.rs`, `view/src/actions/{action,registry,run}.rs`, `view/src/selections/text.rs`,
  `view/src/keys/{mapping,settings_in_force,read_mapping,lookup,built_in}.rs`, `view/src/keys/vim.toml`
- Test: `view/tests/typing.rs` (new), `view/tests/mapping.rs`, `view/tests/neovim/cases.toml`

**Interfaces:**
- Consumes: `KeyState` (1), `Desk` (5), `byte_after` and `DocumentCopy::after_changes` (6).
- Produces:
  ```rust
  // mapping.rs: the fifth setting, `typed = "nowhere"` (the start) or `"into_the_text"`
  pub enum Typed { Nowhere, IntoTheText }

  // edits.rs
  /// The edits of one action, and where each selection is left once they are made.
  pub(crate) struct PlannedEdits { pub edits: Vec<WireBlockEdit>, pub landings: Vec<Landing> }
  /// Where a selection is empty after an edit: `at`, a place in the text before it, followed through
  /// the reply with text at it going before it, then `back` bytes to the left, then `then`.
  pub(crate) struct Landing { pub at: Position, pub back: usize, pub then: OnItsLine }
  pub(crate) enum OnItsLine { Stays, GoesToTheFirstNonBlank }

  // row.rs
  /// Whether a row goes on after an action, or waits for an answer first.
  pub(crate) enum Ran { GoesOn, Pauses }
  pub(crate) struct Row { /* the actions left, the first next */ }

  // exchange.rs
  /// What the answer awaited is to.
  pub(crate) enum Asked { Typed(PlannedEdits), DocumentAgain }
  pub(crate) struct Exchange { /* the request to send, what is awaited, the paused row, the queue */ }

  // Action
  DeleteBack,            // `delete_back`
  ```

The rules, beside sections 5.3 and 5.5 of the design:

- `View::take` puts a key, a click or a drag in the queue while a row is paused. A message, the wheel, a
  resize and `AMomentPassed` are taken at once.
- `View::settled` is: the opening is done, no request is to be sent, and no reply is awaited.
- An action with no edit to make (`delete_back` at a block's start) sends nothing and does not pause.
- Edits of one block that overlap or touch are joined, as the core refuses edits that overlap. Each edit
  names the copy's version and last change.
- A refusal `group_closed` sends the same edits once more with `group` left out; the row stays paused.
  Any other refusal ends the row and shows its text.
- A `DocumentText` that is needed while a row is paused goes out when the reply has come, and the row
  waits for that too.
- An unbound typed character is `insert_text` with the prompt open or `typed = "into_the_text"` in force,
  and `cancel` otherwise.
- `insert_text \t` reads back as a tab.

`vim.toml`:

```toml
context.mode = ["normal", "insert", "visual", "visual_line"]

# The layer that held for every mode now leaves out the one that types. So does the one of `0`.
[[layer]]
when = "mode != insert and prompt == closed"

# New: what the visual modes do not have.
[[layer]]
when = "mode == normal and prompt == closed"
keys."i" = ["set mode insert", "cancel"]

[[layer]]
when = "mode == insert"
cursor = "bar"
rests = "anywhere"
typed = "into_the_text"

[[layer]]
when = "mode == insert and prompt == closed"
keys."escape" = ["move left", "set mode normal"]
keys."backspace" = "delete_back"
keys."tab" = "insert_text \t"
click = "place_cursor"
drag = ["drag_selection", "set mode visual"]
```


The two layers with `mode != normal` become `mode != normal and mode != insert`. The layer of `f1` stays
as it is.

- [ ] **Step 1: Write the failing tests** in `view/tests/typing.rs`:
  - `typing_goes_into_the_text`: at 1033 in A, `i n o w` gives `self.nowtime`, the head is at 1036, and
    the frame's cursor is a bar; `escape` leaves the head at 1035 and a block.
  - `each_character_is_one_request`: `i a b` asks for two `TypeInBlocks`, the second with the version
    and the last change of the first's reply.
  - `keys_wait_for_the_reply_and_run_in_order`: with the reply to `i a` held, `b`, `c` and `escape` are
    pressed; the text is unchanged and one request has been sent. Once the replies come the text holds
    `abc` and the mode is `normal`.
  - `the_wheel_does_not_wait`: with a reply held, a turn of the wheel moves the window.
  - `a_refusal_ends_the_row_and_not_the_queue`: a mapping binds `z` to `["insert_text x",
    "insert_text y"]`. The first edit's reply is held; behind it `i` and `q` are pressed; the reply given
    is a refusal with the text `no.`. Then the text holds `q` and neither `x` nor `y`. With nothing
    queued, the status is `no.`.
  - `a_closed_group_is_asked_again`: the first reply given is the refusal `group_closed`; the next
    request has the same edits and no group, and the row goes on after its reply.
  - `backspace_takes_a_character_or_a_line_end`: in `é\r\nb`, from `b`: one backspace gives `éb`, two
    give `b`, three send nothing.
  - `typing_in_an_empty_block`: text of no bytes, `i x`: the text is `x`. The frame before it has the
    header and one empty row with a cursor on it.
  - `an_unbound_character_types_only_where_it_may`: `q` in the normal mode sends nothing; with the prompt
    open while typing, `q` goes to the prompt.
  - `a_typing_layer_with_no_mode`: a mapping with no `mode` and one layer with `typed = "into_the_text"`
    types `ab`.
  - `an_agents_change_while_a_key_is_in_flight`: `(` is sent at 1037 with its reply held, and the agent
    renames `at` first. After the reply the text has both, once each, and the head is after the `(`.
  - In `view/tests/mapping.rs`: `typed = "somewhere"` is a fault that names the two values.
- [ ] **Step 2: Run them** and see them fail.
- [ ] **Step 3: Write `Exchange`, `Row` and `PlannedEdits`**, and have `run_in_order` take a `Row` and
  give back one that pauses. Then the setting, the actions and the rows of the mapping.
- [ ] **Step 4: Give a shown block with no text its one empty line** in `text.rs`, and correct the doc
  comments and tests that say it has none.
- [ ] **Step 5: Add Neovim cases** and record them: `i` at the start, in the middle and at the end of a
  line, on an empty line, with `escape` at the line's start; backspace over a character and over a line
  end; `3 i x escape`, which `differs` (a count on an insert is dropped).
- [ ] **Step 6: Run** `cargo test -p sorcerer-ide-view`, the closing commands, and commit `View: typing,
  and a row that waits for the core`.

### Task 8: One change: undo, redo and save

**Files:**
- Create: `view/src/changes.rs`
- Modify: `view/src/{view,exchange}.rs`, `view/src/actions/{action,registry,run,row}.rs`,
  `view/src/keys/vim.toml`
- Test: `view/tests/changes.rs` (new), `view/tests/neovim/cases.toml`

**Interfaces:**
- Consumes: `Exchange`, `Asked`, `Row` (7).
- Produces:
  ```rust
  /// The change that is open, if one is.
  pub(crate) struct Changes { /* open: Option<OpenChange> */ }
  impl Changes {
      /// The group the next edit names; `None` asks for a new one.
      pub fn group(&self) -> Option<u64>;
      pub fn edited(self, group: u64) -> Changes;
      pub fn after_a_row(self, row: &RowDone) -> Changes;
      pub fn closed(self) -> Changes;
  }
  /// What a row did, as far as a change needs to know.
  pub(crate) struct RowDone { pub edited: bool, pub moved_a_head: bool,
                              pub typed_before: Typed, pub typed_after: Typed }
  // Asked gains
  Turned, Saved,
  // Action gains
  Undo, Redo, Save,      // `undo`, `redo`, `save`
  ```

After `undo` or `redo` the cursor goes to the start of the first edit of the first change by a `person`
that the copy had not had, followed through the edits after it with `GoesAfterIt`.

The status after `save`, one part for each file, joined by `; `: `fixed_clock.rs saved` (the path as the
block has it), or the path, a colon and the refusal's text. With no file in the reply it is
`nothing to save`.

`vim.toml`: `keys."u" = "undo"` and `keys."ctrl-r" = "redo"` beside `i`, in the layer of the normal
mode; `names.w = "save"`.


- [ ] **Step 1: Write the failing tests** in `view/tests/changes.rs`:
  - `what_is_typed_until_escape_is_one_undo`: at 1033, `i n o w escape u` gives version A, `5613ed51`,
    and the head at 1033. `ctrl-r` gives `nowtime` again.

  - `two_changes_are_two_undos`: `i a escape i b escape`; the first `u` takes `b` and the second `a`, and
    the text is `5613ed51`.

  - `a_click_while_typing_begins_another_change`: `i a`, a click elsewhere, `b escape`; one `u` takes `b`
    alone.
  - `a_push_does_not_close_a_change`: `i a`, an agent's push, `b escape u`: `a` and `b` are gone, the
    agent's text stays.
  - `typing_nothing_is_no_change`: `i a escape i escape u` takes `a` back.
  - `an_undo_while_typing_closes_the_change`: with `ctrl-z` bound to `undo` in the typing layer, `i a
    ctrl-z b escape u` leaves neither letter, in two undos.
  - `an_undo_that_is_refused_says_why`: with nothing typed the status is `nothing to undo.`.
  - `save_says_what_happened`: after an edit, `: w enter` gives `… saved`, the disk holds the text, and
    the header row has no unsaved mark; `: w enter` again gives `nothing to save`; with the disk changed
    under an edit the status holds the core's own refusal.
- [ ] **Step 2: Run them**, implement, and run them again.
- [ ] **Step 3: Add Neovim cases** for `u`, `u u`, `3 u` and `ctrl-r` after typing, on the first line, on
  a later one, and with nothing to undo. `3 u` takes three back: the count is that of the action, and the
  row stops at the first refusal.
- [ ] **Step 4: The closing commands, and commit** `View: undo, redo and save`.

### Task 9: `delete`, `change`, and an operator that carries its row

**Files:**
- Modify: `view/src/waiting.rs`, `view/src/actions/{action,registry,run,row,operators,edits}.rs`,
  `view/src/selections/targets.rs`, `view/src/keys/{built_in.rs,vim.toml}`
- Test: `view/tests/operators.rs` (new), `view/tests/{waiting,pointer,prompt,mapping,other_mappings}.rs`,
  `view/tests/neovim/cases.toml`

**Interfaces:**
- Consumes: `Row`, `PlannedEdits`, `Landing` (7), `whole_lines_between` (2).
- Produces:
  ```rust
  pub enum OperatorName { Copy, Delete, Change }
  /// An operator that waits, and the steps of its row that wait with it.
  pub struct WaitingOperator { pub name: OperatorName, pub carried: Vec<Action> }
  // Waiting is Clone and no longer Copy
  pub fn with_operator(self, operator: WaitingOperator) -> Waiting;
  pub fn operator(&self) -> Option<&WaitingOperator>;
  // Target
  EndOfTheRun,           // `end_of_the_run`
  // Action
  Delete, Change,        // `delete`, `change`
  /// What `operator` does to `covered`: the edits, and where they leave the heads.
  pub(crate) fn edits_of(operator: OperatorName, covered: &[Covered], text: &DocumentText) -> PlannedEdits;
  ```

The rules, beside section 5.2 of the design:

- `waiting` is `nothing`, `copy`, `delete` or `change`.
- The steps an operator carries run after it has acted, and then what is left of the row that gave it
  its motion.
- A motion that is found and goes over nothing (`$` on an empty line) counts as acted on, as an empty
  object does. One that is not found gives the operator up.
- `end_of_the_run`, on a word's character or a mark: the end of this run, and with a count that of the
  last of so many words. On a blank: the end of the blanks on this line. On an empty line it stays.
- `delete` of whole lines whose last has no line end takes the line end before them instead. In `a\r\nb`
  that is two bytes.
- `change` of whole lines removes from the first line's first non-blank to the last line's last
  character.
- When it takes something, the register is filled, and with `+` the clipboard, before the request is
  sent. When it takes nothing, neither is touched.

`vim.toml` gets the rows and the four layers of section 5.2, with `keys."w" = "move end_of_the_run"` for
`change`; the layer of `waiting == operator` becomes `waiting != nothing`. In the visual modes:

```toml
# mode == visual
keys."d" = ["delete", "set mode normal"]
keys."x" = ["delete", "set mode normal"]
keys."c" = ["change", "set mode insert"]
# mode == visual_line: the same
```

As for `y` there, the layer of both visual modes binds the four for a selection with nothing in it.

- [ ] **Step 1: Write the failing tests** in `view/tests/operators.rs`:
  - `the_example_of_the_design`, on A from 1033, row by row up to `redo`:

    | Keys | Text of line 36 | Head | `waiting`, mode |
    |---|---|---|---|
    | `c` | unchanged | 1033 | `change`, `normal` |
    | `w` | `        self.` | 1033 | `nothing`, `insert`; the register is `time` |
    | `n o w escape` | `        self.now` | 1035 | `nothing`, `normal` |
    | `u` | version A, `5613ed51` | 1033 | |
    | `ctrl-r` | `        self.now` | 1033 | |

  - `d_y_deletes_nothing`: no request is sent and nothing waits.
  - `c_f_x_with_no_x`: the text, the mode and the register are as before.
  - `an_empty_object_is_acted_on`: `c i (` on `f()` types between the brackets.
  - `a_row_of_an_operator_and_its_motion`: `x` on `time` leaves `ime`; `D` and `C` on it.
  - `an_agent_edits_above_while_an_operator_waits`: `d` at 1033, the agent renames `at`, `w`: `time` is
    what goes.
  - `whole_lines_with_their_line_ends`: `d d` on line 2 of `a\r\nb\r\nc` leaves `a\r\nc`; on line 3 it
    leaves `a\r\nb`; on `only` it leaves no text and a cursor, and `i x` then gives `x`.
  - `three_selections_are_one_request`: `edits_of` for `delete` on three ranges, two of which touch, gives
    two edits; one row sends one request.
  - `a_selection_across_two_blocks`: `delete` gives one edit in each block, in one request.
  - In `other_mappings.rs`, `delete_a_word_three_ways`: `["select inside_word", "delete"]`, `["extend
    next_word_end", "delete"]` with `selection = "with_its_ends"`, and `d e` in the built-in mapping
    leave the same text and the same register from the start of `time`.
- [ ] **Step 2: Run them** and see them fail.
- [ ] **Step 3: Implement**, and repair the tests that name the value `operator` of `waiting`.
- [ ] **Step 4: Add Neovim cases** for `d`, `c`, `x`, `D` and `C`, and record them. Each operator with
  every motion and object that the cases of `y` have; doubled, with counts, on the first, a middle, the
  last and the only line; `v $ d`; `V j d`; `V j c`. Those tried by hand already, as Neovim gives them:

  | Text, start, keys | Gives |
  |---|---|
  | `one two` 1:2 `c w X escape` | `onX two` 1:2, `"e"` |
  | `one   two` 1:3 `c w X escape` | `oneXtwo` 1:3, `"   "` |
  | `one two three` 1:0 `2 c w X escape` | `X three` 1:0, `"one two"` |
  | an empty line, `C X escape` | `X`, the register untouched |
  | `a`, `  b`, `c` 2:2 `c c X escape` | `  X` on line 2, 2:2, `"  b\n"` |
  | `a`, `  b` 2:2 `d d` | `a` 1:0 |
  | `abc` 1:2 `x` | `ab` 1:1 |
  | `one`, `two` 1:0 `v $ d` | `two` 1:0, `"one\n"` as characters |

  Where a case needs a target or an object of its own, name it for what it does. Mark a case `differs`
  only with a reason that is about this editor.
- [ ] **Step 5: The closing commands, and commit** `View: delete and change, and an operator that carries
  its row`.

### Task 10: New lines

**Files:**
- Modify: `view/src/actions/{action,registry,run,row,typing}.rs`, `view/src/changes.rs`,
  `view/src/selections/targets.rs`, `view/src/keys/vim.toml`
- Test: `view/tests/typing.rs`, `view/tests/neovim/cases.toml`

**Interfaces:**
- Consumes: `Changes` (8), `PlannedEdits` (7).
- Produces:
  ```rust
  pub enum Side { Below, Above }
  // Action
  BreakLine, OpenLine(Side),    // `break_line`, `open_line below`, `open_line above`
  // Target
  PastTheCharacter,             // `past_the_character`: an empty line has none, and the head stays
  /// Blanks the editor put at the start of a line, while nobody has typed after them.
  pub(crate) struct GivenIndent { pub block: u64, pub bytes: Range<usize> }
  // Changes
  pub fn given_indents(&self) -> &[GivenIndent];
  ```

The rules, beside section 5.7 of the design:

- `break_line`, `open_line` and `change` of whole lines give an indent. `insert_text`, `delete_back` and
  `paste` on that line end it being given. Given indents follow edits as places do.
- At the end of a row, a given indent whose line holds nothing else is taken out when the head is on
  another line or the change is about to close. That is a request like any other, in the change's group:
  the row pauses once more, and closes the change after its reply. It is not one of the row's actions.
- `break_line` on a line that holds only its given indent takes it out in the same edit, and gives it to
  the new line.
- `open_line` uses up the count that waits and makes one line.

`vim.toml`:

```toml
# In the layer of `mode == normal and prompt == closed`, beside `i`.
keys."a" = ["set mode insert", "cancel", "move past_the_character"]
keys."I" = ["set mode insert", "cancel", "move first_non_blank"]
keys."A" = ["set mode insert", "cancel", "move line_end"]
keys."o" = ["open_line below", "set mode insert"]
keys."O" = ["open_line above", "set mode insert"]
# In the layer of the mode that types.
keys."enter" = "break_line"
```


In a visual mode the five stay unbound, so that none of them is half a Vim key.


- [ ] **Step 1: Write the failing tests** in `view/tests/typing.rs`:
  - `the_run_at_the_end`: `3 6 G A ( ) escape` on A gives `f7dc094e`, one `u` gives `5613ed51`.
  - `a_new_line_has_the_indent_and_line_end_of_its_own`: in `\ta\r\nb`, `A enter x escape` gives
    `\ta\r\n\tx\r\nb`; `o x escape` gives the same.
  - `an_indent_nobody_typed_after_goes`: in `  a`, `A enter enter x escape` gives `  a\n\n  x`, with
    the line end of call 9; `o escape` leaves an empty line; `c c escape` leaves an empty line.
  - `and_one_somebody_typed_after_stays`: `o x backspace escape` leaves the two blanks.
  - `the_indent_goes_with_its_change`: `o escape u` gives the first text, in one undo.
  - `a_line_below_the_last`: `o` on the last line of `a`, and of `a\n`, then `escape`: both give `a\n\n`
    with the cursor on line 2.
  - `an_agent_edits_above_a_given_indent`: the indent is still taken out, and nothing else.
- [ ] **Step 2: Run them**, implement, and run them again.
- [ ] **Step 3: Add Neovim cases** for `a I A o O` and `enter`, and record them: each on the first, the
  last, an empty and an indented line; `d A`, which only gives the operator up; `3 A x escape`, which
  `differs`. Tried by hand: `  a` 1:2 `o escape` gives an empty line 2, 2:0; `  ab` 1:3 `i enter escape`
  gives `  a`, `  b` 2:1.
- [ ] **Step 4: The closing commands, and commit** `View: new lines and their indent`.

### Task 11: Paste

**Files:**
- Create: `view/src/actions/pasting.rs`
- Modify: `view/src/{effect,input,exchange,register,view}.rs`, `view/src/actions/{action,registry,run}.rs`,
  `view/src/keys/vim.toml`
- Test: `view/tests/pasting.rs` (new), `view/tests/neovim/cases.toml`

**Interfaces:**
- Produces:
  ```rust
  pub enum Place { After, Before }
  Action::Paste(Place)                 // `paste after`, `paste before`
  Effect::ReadClipboard
  Input::Clipboard(Option<String>)     // `None` when it holds no text
  Asked::Clipboard
  impl Register { pub fn of_clipboard(text: String, last: Option<&Register>) -> Register }
  ```

The rules:

- `of_clipboard` is `last` when that has the same text, and otherwise lines when the text ends in a line
  end, and characters when not.
- Awaiting the clipboard pauses the row but leaves the view `settled`: no reply is awaited.
- A clipboard with no text ends the row with the notice `the clipboard holds no text`. A `Clipboard`
  that nobody asked for does nothing.

- Lines pasted below a last line with no line end put the line end before them and leave their own last
  one out.
- Where the head is left, as Neovim: characters on one line, on the last one pasted; characters over
  more lines, on the first one pasted; lines, on the first non-blank of the first one pasted.
- Over a selection, by what each is:

  | Selected | Register | Goes in |
  |---|---|---|
  | characters | characters | the text |
  | characters | lines | a line end, the lines |
  | whole lines | characters | the text, a line end |
  | whole lines | lines | the lines |

`vim.toml`: `p` and `P` are `paste after` and `paste before` in the normal mode, and in the visual modes
`["paste after", "set mode normal"]` for both.

- [ ] **Step 1: Write the failing tests** in `view/tests/pasting.rs`: a paste with an empty register
  `cannot run`; `" + p` gives the effect `ReadClipboard`, keys pressed before the answer run after it, and
  `Input::Clipboard(Some("x\n"))` pastes a line; the clipboard with the register's own characters `x\n`
  pastes characters; `None` gives the notice; `d d p` in `a\r\nb` gives `b\r\na`; `y y 2 p` is one
  request; an agent's push between `" + p` and the answer moves the place of the paste with its text.
- [ ] **Step 2: Run them**, implement, and run them again.
- [ ] **Step 3: Add Neovim cases** for `p` and `P` with characters and lines, counts, the four rows of the
  table and the last line, and record them. Tried by hand:

  | Text, start, keys | Gives |
  |---|---|
  | `abc` 1:0 `y l 3 p` | `aaaabc` 1:3 |
  | `a`, `b` 1:0 `y y 2 p` | `a`, `a`, `a`, `b` 2:0 |
  | `ab`, `cd` 1:1 `v j y p` | `abb`, `cd`, `cd` 1:2 |
  | `abc`, `def` 1:0 `y y j v i w p` | `abc`, an empty line, `abc`, an empty line 3:0, `"def"` |
  | `abc`, `def` 1:0 `y i w j V p` | `abc`, `abc` 2:0, `"def\n"` |

- [ ] **Step 4: The closing commands, and commit** `View: paste, and the clipboard read`.

### Task 12: Repeat

**Files:**
- Modify: `view/src/changes.rs`, `view/src/actions/{action,registry,run,row}.rs`, `view/src/keys/vim.toml`
- Test: `view/tests/repeating.rs` (new), `view/tests/neovim/cases.toml`

**Interfaces:**
- Consumes: `Changes`, `RowDone` (8), `Row` (7), `WaitingOperator` (9).
- Produces:
  ```rust
  /// A change as `repeat` runs it: never keys.
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct Record { pub actions: Vec<Action>, pub count: Option<usize>, pub register: Option<RegisterName> }
  // View
  pub fn recorded_change(&self) -> Option<&Record>;
  Action::Repeat                       // `repeat`
  ```

The rules, beside section 5.6 of the design:

- The actions of a row are held while it runs. They join the record when the row edits, turns typing on,
  or runs while a change is open; otherwise they are dropped. An action that asks nothing of the text
  (`count_digit`, `register`, `show_keys`, the prompt's, `scroll_with_wheel`) is never held.
- An operator that waited is put before the motion or object that it took.
- `insert_text` joins the one before it. `delete_back` takes the last character of an `insert_text` just
  before it, and is an action of its own when there is none.
- `repeat` runs the record as one row, with its count and register waiting at the start; a count typed
  before `.` takes the count's place. Nothing is recorded meanwhile. If the row is refused or cannot go
  on, it stops there, and the record is kept.
- `undo`, `redo`, `save` and `repeat` are in no record.

`vim.toml`: `keys."." = "repeat"` in the normal mode.

- [ ] **Step 1: Write the failing tests** in `view/tests/repeating.rs`:
  - `the_example_s_last_row`: after `c w n o w escape` on `time`, the record is `operator change`, `move
    end_of_the_run`, `set mode insert`, `insert_text now`, `move left`, `set mode normal`. `j .` runs it at
    the cursor, and one `u` takes the whole of it back.
  - `typed_text_is_one_run`: `i a b backspace c escape` records `insert_text ac`.
  - `a_count_replaces_the_recorded_one`: `d w`, then `2 .` takes two words, and `.` after that one.
  - `a_change_on_a_selection_is_not_recorded`: `x`, `v e d`, `.`: the `.` does `x`.
  - `after_a_click_while_typing`: `i a`, a click, `b escape`, and `.` puts `b` at the cursor, the mode
    unchanged.
  - `nothing_recorded`: `.` gives `repeat cannot run now`.
  - `a_repeat_of_a_new_line_takes_its_indent_out_again`: `o escape` in `  a`, then `.`: no line of blanks.
  - `a_push_while_it_runs`: an agent's edit above, between two edits of one repeat, leaves both in the
    right place.
- [ ] **Step 2: Run them**, implement, and run them again.
- [ ] **Step 3: Add Neovim cases** and record them: `.` after each of `x`, `d w`, `d d`, `c w`, `D`, `i`,
  `a`, `A`, `o`, `p`, with and without counts, and after `u`. `v d .` `differs`.
- [ ] **Step 4: The closing commands, and commit** `View: repeat`.

### Task 13: Reading for as long as the window runs, and connecting again

**Files:**
- Create: `view/src/link/reading.rs`
- Modify: `view/src/{input,view,opening,exchange}.rs`, `view/src/actions/run.rs`
- Test: `view/tests/connecting_again.rs` (new)

**Interfaces:**
- Consumes: `CoreLink::next` (5), `Exchange` (7).
- Produces:
  ```rust
  // reading.rs
  pub enum FromTheLink { Message(Message), Closed, Opened(Arc<dyn CoreLink>) }
  pub enum Reading { GoesOn, Ends }
  /// Reads `link` until `tell` says it ends. When the core closes the connection it tells `Closed`, and
  /// then calls `connect` until that gives a link, `pause` between two tries.
  pub fn read_for_ever(link: Arc<dyn CoreLink>, connect: impl Fn() -> Result<Arc<dyn CoreLink>, LinkError>,
                       pause: Duration, tell: impl Fn(FromTheLink) -> Reading);
  // Input
  LinkClosed, LinkOpened,
  ```

The rules:

- `LinkClosed` ends the paused row and whatever was awaited, and drops the queue. The status is `the core
  is not answering; trying again`, and with an edit in flight also `. Look at the last thing you typed`.
- Until `LinkOpened`, an action that asks the core for something cannot run and gives the same status.
  Every other action works on the copy.
- `LinkOpened` begins the opening exchange again, with the file the window was opened with. The first
  message of the new link is the document. A selection whose block is there, with the same number and
  file, stays, at the nearest place; the open change is closed, and the record is kept.
- A new core has none of the old one's groups: `u` then says `nothing to undo.`.

- [ ] **Step 1: Write the failing tests:**
  - `an_edit_in_flight_is_not_sent_again`: `i a` with its reply held; the core's end is closed after it
    has made the edit; a new link is opened. The text holds one `a`, no `TypeInBlocks` was sent on the new
    link, and `i b escape` then types `b`.
  - The same with the connection closed before the core took the request: the text holds no `a`.
  - `moving_works_while_the_core_is_gone`: `j` moves; `x` sends nothing and gives the status.
  - `a_core_started_again_gets_the_file_again`: with a core that has no document, the block of the file is
    added as at the start.
  - `reading_tells_in_order`, with an in-process core, a `pause` of zero and a `connect` that fails twice:
    `Closed`, then `Opened` once, then the document.
- [ ] **Step 2: Run them**, implement, and run them again.
- [ ] **Step 3: The closing commands, and commit** `View: connects again when the core closes the
  connection`.

### Task 14: A composition in the view

**Files:**
- Create: `view/src/composition.rs`
- Modify: `view/src/{input,view,frame,layout}.rs`
- Test: `view/tests/composing.rs` (new)

**Interfaces:**
- Produces:
  ```rust
  // Input
  /// The text of the composition that is open now. Empty: it was given up.
  Composing(String),
  /// The composition has ended with this text.
  Composed(String),
  // Frame
  pub composition: Option<Composition>,
  /// Text drawn at the cursor and not yet in the document.
  pub struct Composition { pub text: String }
  // View
  /// Whether a typed character goes into the text or the prompt now: only then may one be composed.
  pub fn takes_typed_text(&self) -> bool;
  /// The text of the head's line, and the head's byte in it, for the system's input method.
  pub fn line_at_the_head(&self) -> Option<(String, usize)>;
  ```

A key that comes while a composition is open is dropped. A click or a drag gives the composition up and
is then taken. A message is taken as ever, and the composition goes with the head. `Composed` joins the
queue like a key, and is one `insert_text`, or goes to the prompt when that is open.

- [ ] **Step 1: Write the failing tests:** `a_composition_is_one_edit` (`Composing("´")`, then
  `Composed("é")`, sends one `TypeInBlocks` with `é`, and one `u` takes it back);
  `nothing_is_sent_while_it_is_open`, with the frame holding `´` and the copy unchanged;
  `a_key_meanwhile_does_nothing`; `an_agent_edits_above_meanwhile`: the `é` lands on the text the head was
  on; `it_goes_to_the_prompt`; `where_nothing_is_typed`: `takes_typed_text` is false in the normal mode
  and true while typing and in the prompt; `a_composition_is_repeated`: `.` types `é`.
- [ ] **Step 2: Run them**, implement, run them again, the closing commands, and commit `View: a
  composition is one edit`.

### Task 15: The window

**Files:**
- Create: `window/src/{messages,text_input}.rs`
- Modify: `window/src/{start,document_window,frame_element,listeners,painted_rows}.rs`,
  `window/Cargo.toml`, `Cargo.lock`
- Test: `window/tests/window.rs`

**Interfaces:**
- Consumes: `read_for_ever`, `FromTheLink` (13); `Input::{Composing, Composed, Clipboard, AMomentPassed}`;
  `Effect::ReadClipboard`; `View::{takes_typed_text, line_at_the_head, next_request, settled}`.
- Produces:
  ```rust
  impl DocumentWindow {
      pub fn new(view: View, link: Arc<dyn CoreLink>, messages: async_channel::Receiver<FromTheLink>,
                 repository: &str, window: &mut Window, cx: &mut Context<DocumentWindow>) -> DocumentWindow;
  }
  /// How long a frame waits for the reply to what was just typed.
  const ECHO_WAIT: Duration = Duration::from_millis(4);
  ```

How it works:

- A thread runs `read_for_ever` with a pause of 1 second and sends into an unbounded channel. One task of
  the window receives, gives each to the view, sends what the view asks, and notifies. Nothing waits for
  a frame: a covered window gets none.
- `take` gives the view an input, carries out the effects, and sends `next_request` on the link. When that
  sent something, it takes messages from the same channel until the view is settled or 4 ms have passed,
  with `ForegroundExecutor::block_with_timeout`. Then it notifies.
- `ReadClipboard` is answered at once with `Input::Clipboard(cx.read_from_clipboard()…text())`.
- While `View::wants_a_moment`, a timer of 250 ms gives `AMomentPassed`.
- `DocumentWindow` implements `EntityInputHandler`, and the element calls `window.handle_input` in paint.
  The text it speaks of is the head's line with the composition put in, in UTF-16; the ranges are turned
  to bytes in `text_input.rs` alone. `replace_and_mark_text_in_range` is `Composing`,
  `replace_text_in_range` is `Composed`, and `unmark_text` is `Composed` with the text that was open.
  `accepts_text_input` is `View::takes_typed_text`: otherwise an input method would take `d` and `j`.
- The composition's text is drawn at the cursor, underlined, over the text after it.
- Plain keys go on through the listener, which stops them. A key pressed while a composition is open goes
  to the input handler first, by GPUI's own order.

- [ ] **Step 1: Check the licence** of `async-channel` 2.5 and of what it brings with it, as
  `CONTRIBUTING.md` asks (its own is Apache-2.0 or MIT), and add it for macOS.

- [ ] **Step 2: Write the failing tests** in `window/tests/window.rs`, with an in-process core:
  - `a_key_is_in_the_next_frame`: `i x` is in the rows last painted.
  - `an_agent_s_change_is_painted_with_no_key`: the core's end changes `now`; once the push is received the
    painted rows hold it.
  - `a_late_reply_does_not_hold_the_window`: with a link that answers nothing, a key returns, and a frame
    is painted with the old text.
  - `a_composition_reaches_the_view_as_one_text`: `replace_and_mark_text_in_range("´")`, then
    `replace_text_in_range("é")`: one request, with `é`.
  - `utf16_ranges_are_bytes`: on the line `a€𝄞b`, UTF-16 `1..2` is bytes `1..4` and `2..4` is `4..8`.
  - `an_input_method_gets_no_command_keys`: `accepts_text_input` is false in the normal mode.
  - `the_clipboard_is_pasted`: the clipboard holds `x\n`; `" + p` puts the line in.
- [ ] **Step 3: Implement**, run `cargo test -p sorcerer-ide-window`, the closing commands, and commit
  `Window: typing, pushes, the echo and compositions`.

### Task 16: Measurements, documents and the report

**Files:**
- Create: `docs/measurements/2026-12-26-window-typing.md`, `docs/reports/2026-12-26-window-3-view.md`
- Modify: `CLAUDE.md`, `CONTRIBUTING.md`, `docs/architecture.md`, `.sorcerer/scry.toml`,
  `.sorcerer/spellbook/rules.toml`, and the window for the measurement

Dates in file names are those of the day they are written.

- [ ] **Step 1: Measure a key to the end of paint** in a real window, over the socket, on a file of 1,046
  bytes and on the longest file of the repository: alone, and with an agent that replaces a node ten times
  a second. 500 keys each, each at a random moment of the real gap between frames. For each key write down
  whether the window was active and visible. The switch that starts the run is a hidden argument of the
  program, and types into a scratch file of a scratch repository, never into this one. Give p50, p90, p99
  and the greatest, the share of keys whose text was in the first frame, and set the budgets from this
  run. `type_in_blocks` through the socket is measured already (`2026-12-26-typed-edit.md`).
- [ ] **Step 2: Bring the documents in step.**
  - `CLAUDE.md`, `scry.toml` and `architecture.md`: an unbound typed character is `insert_text` only with
    the prompt open or `typed = "into_the_text"` in force, and `cancel` otherwise; `typed` is among the
    settings; one request is in flight at a time, and only the core's text is shown; the window reads its
    link on a thread.
  - `CONTRIBUTING.md`: the window changes text; it shows changes as they are made and connects again;
    `typed`; **the example of a person's own layer has `mode == normal and prompt == closed`**, as one with
    `prompt == closed` alone would take its keys from typing; the new keys of the Neovim script.
  - `rules.toml`: what a match cannot say of the new rules is noted as a gap.
- [ ] **Step 3: Write the report**: what was built, each call above and what became of it, the differences
  from Neovim that are marked, the known limits, what is left for part 4, and the hand run of section 9 of
  the design as a list with a place for each result. Say that it needs the new core installed and serving,
  and that the hand runs of parts 2 and 3's core half are not written down either.
- [ ] **Step 4: The closing commands, and commit** `Docs: part 3 of the window`.

---

## After the last task

- [ ] One review of the whole branch by a fresh reviewer on the most capable model, with this plan, the
  design and the report, and the five lines of Review Focus as its first questions. Repair what it finds,
  and have the repairs reviewed.
- [ ] Run the closing commands and `cargo bench -p sorcerer-ide` on macOS.
- [ ] Open a pull request from `window-3-view`. Merge on the three checks other than `test
  (macos-latest)`, with the local macOS run green.
- [ ] The maintainer does the hand run of the report.
