# Part 4 of the window, the view: Implementation Plan

The building departed from this plan in places; [the report](../../reports/2026-12-29-window-4-view.md) says where.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A person adds blocks from a list in the window, takes one out with a key, and goes on
typing while the core divides, joins, loses and finds blocks under the cursor.

**Architecture:** The list of a document's blocks gets a number, so that a window can tell what it
has already. The view's copy takes `blocks_changed` as it comes, with no reading, and every place
the view holds is carried as a place in a file: its line and column. The list to add from is the
prompt with rows under it, so its keys, its composition and `j k` are the prompt's.

**Tech Stack:** Rust (core 1.90, view and window 1.100). No new dependency.

**Spec:** [the design](../specs/2026-12-28-window-4-pieces-design.md), section 5.6, with 5.4, 5.5
and the view's tests of section 6. [The core's report](../../reports/2026-12-29-window-4-core.md)
says what the core does now and what it leaves for this plan. Read both before a task.

## Global Constraints

- The rules of `CLAUDE.md` hold for every task. Every change to a file's text goes through the
  `mcp__sorcerer__` tools, saved before `cargo` or `git`. No `sed` on a repository path. Module
  lines come from `spellbook sync`.
- No Git worktree. Tasks run one after another on one branch, on top of the core's half. Commits are
  signed off, one or a few for each task.
- After every task `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast`, `spellbook check` and `spellbook sync --check` pass. Where
  a public type changes, every use of it, also in `view/`, `window/`, `benches/` and the tests, is
  repaired in the same task.
- The view does no I/O outside `view/src/link/` and names no toolkit type. No file of `view/src/`
  or `window/src/` names a mode. No key is handled outside the mapping. Only
  `view/src/out_of_date.rs` names a state of a block.
- Tests: the view's in `view/tests/`, with no window, on the core served in memory
  (`Desk`, `TestCore`) or on messages given by hand (`support/by_hand.rs`). No sleeping. The
  window's run on macOS only.
- An edit that is planned is never planned again: it names the block, the change and the `finding`
  of the copy it was planned in, also when the list has changed since. The core takes it to the
  bytes it named.
- The example is version A of `src/platform/adapters/fixed_clock.rs`: `now` is lines 35 to 37, 58
  bytes, first line `fn now(&self) -> SystemTime {`. **`later`** is what `o` on line 37 and then
  `fn later(&self) {}` type: line 38, `    fn later(&self) {}`.
- **The rule of the list**, used by Tasks 1 to 4. A document counts from 0 each time its list is
  told of: every `blocks_changed` and every `block_lost` has the next number, `list`. A reading has
  the number of the last one told when it was read. A copy at number `n`:
  - takes a `Document` reply whole, with its number, whatever `n` is;
  - passes over a push whose number is `n` or less: it has it;
  - takes a push whose number is `n + 1`, and is then at `n + 1`;
  - reads the document again at any higher number: one is missing.

## Where the design is silent or cannot be built as written

Decided here; the maintainer may overrule. Each is marked in its task.

1. **The number counts `blocks_changed` and `block_lost` together**, for each document, from 0 at
   each start of the core. It is not kept in the store. A `block_lost` needs it too: one told
   before a reading that shows the block found again would else mark it lost for good.
2. **After a block is added or removed by this window, the document is read once.** The replies
   `block_added` and `block_removed` change nothing in the copy. The reading has the new list, and
   the pushes that come after it are passed over. It costs one request for each add and remove, and
   no new field in a reply.
3. **A block given in full that is older than the copy's text of it gives its label only**, when
   both have the same `finding`. With another `finding` the document is read again.
4. **A place is carried by its file, line and column** (Task 3). Where its line is in no block any
   more it goes to the nearest line of its file that is shown, the one above first. Where no block
   of its file is left it goes to the first byte of the block that took its block's place in the
   order, or of the last block.
5. **The list is the prompt with rows under it.** `prompt_accept` takes the chosen row,
   `prompt_cancel` goes back from the nodes to the files and then closes, `prompt_delete_back` on an
   empty line does the same. The design names an action `accept` and gives `cancel` this work. There
   is no `accept`, and plain `cancel` leaves the list open: it is what every unbound key does, and a
   stray arrow key would close the list. So what a person's mapping binds in the prompt, `j k`
   among it, holds in the list with no new binding.
6. **Narrowing has four ranks**: the typed letters as one stretch in the same case; as one stretch
   in any case; in order in the same case; in order in any case. In a rank the shorter row is
   first, then the order given.
7. **The frame carries at most 10 rows of the list**, those around the chosen one. The list of keys
   is not shown while the list is open.
8. **A row that is in the way is shown, marked `(in the document)`, and cannot be chosen.** The
   choice steps over it.
9. **A refusal while the list is open closes the list and is said on the status row.** The prompt's
   line is on that row while the list is open, so it could not be read otherwise.
10. **Going back from the nodes to the files brings back what was typed for the files.**
11. **The cursor goes to the first byte of an added block. The mode stays.**
12. **A window started with a file whose block is there puts the cursor in it only when it opens for
    the first time**, not when it connects again: there the cursor stays on its text.
13. **The header of a block that is lost or unreadable also has its label**, the kind and the first
    line, unless it is a whole file. Such a block may have no text to tell it by.
14. **All of the view's code for `behind` goes**, with the look at the disk that a `behind` block
    asked for. A state that the window does not know is still shown by its name.
15. **A reply to typing that is counted after a finding the copy has not heard of is kept until the
    list comes** (Task 4), and the document is read as today, as a net.
16. **The built-in keys**: `space a` and `space x` wherever characters are not typed; in the list
    `ctrl-n` and `down`, `ctrl-p` and `up`. `enter`, `escape` and `backspace` are the prompt's.

## Review Focus

1. A key pressed within some 10 ms of the parse that divides its block, the reply before the list
   and after it: the next letter lands after the one before, in the new block. (Tests in Task 4.)
2. A reading that overtakes pushes of blocks added and removed, and a `block_lost` that comes after
   the block was found again: the copy ends as the core's document. (Tests in Tasks 1 and 2.)
3. `j k` in the list's prompt, bound there and not bound there, and keys typed while the files or
   the nodes are on their way: no letter is lost and none changes its order. (Tests in Task 5.)
4. Somebody else removes the block a person types in, with a letter in flight, a composition open
   or an operator waiting: nothing panics, the core's refusal is said, and the cursor is in the
   block that took its place. (Tests in Task 3.)
5. A repository of 20,000 files, a file with no node but its own, and a file that goes between the
   list and `enter`: the list narrows at once, and the refusal is said. (Tests in Task 5.)

---

### Task 1: the list has a number (risky: the core and the wire)

**Files:**
- Create: `src/documents/internals/domain/list_number.rs`
- Modify: `src/documents/internals/domain/{document,document_event,held_documents,found_again}.rs`,
  `src/documents/commands/{add_block,remove_block,open_document}.rs`,
  `src/documents/queries/document_text.rs`, `src/documents/mod.rs` (re-export),
  `src/protocol/messages.rs`, `src/protocol/commands/{answer,push}.rs`, every literal of
  `WireDocument`, `Push::BlocksChanged` and `Push::BlockLost` in `view/`, `window/`, `benches/`
  and the tests
- Test: `tests/documents.rs`, `tests/documents_finding.rs`, `tests/protocol_pushes.rs`

**Interfaces, produced:**

```rust
/// How often a document's list was told of. The first `BlocksChanged` or `BlockLost` has 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ListNumber(pub u64);

Document { pub(super) list: ListNumber, .. }          // not in `KeptDocument`
DocumentNow { pub list: ListNumber, .. }              // the number when it was read
DocumentEvent::BlockLost { document, block, list: ListNumber }
DocumentEvent::BlocksChanged { document, list: ListNumber, order, blocks }

// the wire, each new field with `#[serde(default)]`
WireDocument { pub name: String, pub list: u64, pub blocks: Vec<WireBlock> }
Push::BlockLost { document: String, block: u64, list: u64 }
Push::BlocksChanged { document: String, list: u64, order: Vec<u64>, blocks: Vec<WireBlock> }
```

- The number is given in one place: where `HeldDocuments` puts an event in line (`change` and
  `change_those_with` share one private function). For each `BlockLost` and `BlocksChanged` it moves
  the document's `list` on by one and writes it in the event, under the documents' lock. The domain
  functions that make these events write `ListNumber::default()`.
- `open_document` and `document_text` read `list` under the same lock as the blocks. The signatures
  of `add_block` and `remove_block` stay.
- The view does as before in this task: it reads the document at each `blocks_changed`.
- The command line's texts do not change.

- [ ] **Step 1:** Failing tests. In `tests/documents.rs`:
  `the_list_counts_each_time_it_is_told_of` (a new `main` reads as 0; a block added is told with 1
  and reads as 1; removed, 2), `two_blocks_lost_with_their_file_have_two_numbers` (two blocks of
  one file added, 1 and 2; the file deleted: `BlockLost` with 3 and with 4, and a reading has 4),
  `a_reading_has_the_number_of_what_was_told_last` (read between an add and its `tell`: the reading
  has 1, and the event handed over later has 1), `two_documents_count_apart`,
  `a_core_started_again_counts_from_0`. In `tests/protocol_pushes.rs`: `"list":1` is in the JSON of
  both pushes and of a document, and a line without it reads as 0. In `tests/documents_finding.rs`,
  in `what_is_told_makes_a_copy_the_document`: a second copy reads the document at a random step,
  before what waits is handed over, then follows the rule of the list through every push, and
  equals `document_text` once the line is empty.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide --test documents --test protocol_pushes`. Expected:
  does not compile.
- [ ] **Step 3:** Build it. Repair every literal.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 2: the copy takes the list

**Needs:** Task 1.

**Files:**
- Modify: `view/src/copy.rs`, `view/src/shown_document.rs`, `view/src/view/from_core.rs`,
  `view/src/opening.rs`, `view/tests/support/{by_hand,documents,keys}.rs`
- Create: `view/tests/list_changes.rs`
- Test: also `view/tests/opening.rs`, `composing.rs`, `disk_changes.rs`, `focus.rs`,
  `following.rs`, `lost_blocks.rs` (they give `BlockAdded`, `BlockLost` or `BlocksChanged` by hand)

**Interfaces, produced:**

```rust
/// What a push about the list did to the copy.
pub enum Told { HadIt, Taken, ToReadAgain }

impl DocumentCopy {
    pub fn list(&self) -> u64;
    pub fn after_the_list(self, list: u64, order: &[u64], blocks: &[WireBlock]) -> (DocumentCopy, Told);
    pub fn after_a_loss(self, block: u64, list: u64) -> (DocumentCopy, Told);
}
// tests/support/by_hand.rs
pub fn list_changed(list: u64, order: &[u64], blocks: Vec<WireBlock>) -> Input;
pub fn lost(block: u64, list: u64) -> Input;
// tests/support/keys.rs
impl Desk {
    /// A desk whose document has a block of each node of version A that starts with one of
    /// `first_lines`, the first at the top, and no file to show.
    pub fn on_nodes(first_lines: &[&str]) -> Desk;
    /// Gives the view the pushes that come until it has `count` blocks.
    pub fn take_pushes_until_blocks(&mut self, count: usize);
}
```

- Both functions follow the rule of the list. `after_the_list`, when it takes: the blocks are those
  of `order`, in that order. Each is the one given in full, else the copy's of that number. A number
  with neither leaves the copy as it was, `ToReadAgain`. A block of the copy that `order` does not
  have goes. A block given in full with no text (`lost`, `unreadable`) keeps the text the copy had of
  it, as a reading does. Call 3 holds for one given in full that is older than the copy's.
- `DocumentCopy::after` no longer puts the block of a `BlockAdded` reply first (call 2), and
  `with_block_first` goes. The view asks for a reading after that reply
  (`self.exchange.read_again()`), in the opening exchange too.
- `View::take_push` takes `BlocksChanged` and `BlockLost` into the copy and lays out again. On
  `ToReadAgain` it reads the document. A status row that said the summary says the new one:
  `main  2 blocks`.
- In this task a place still stays by the number of its block, as after a reading. Task 3 carries it.

- [ ] **Step 1:** Failing tests in `view/tests/list_changes.rs`, by hand, on blocks of `src/a.rs`:
  `a_list_that_comes_in_turn_is_taken_with_no_reading` (copy at 0 with block 1; `list_changed(1,
  &[2, 1], vec![block 2])`: two blocks, block 2 first, `next_request()` is `None`, the status is
  `main  2 blocks`); `a_list_older_than_the_reading_is_passed_over` (a document with `list: 2` and
  blocks 2 and 1; then `list_changed(1, &[1], vec![])` and `list_changed(2, ..)`: still 2 and 1);
  `a_loss_older_than_the_reading_is_passed_over` (document with `list: 2`, block 1 shown;
  `lost(1, 1)`: still shown); `a_list_two_ahead_has_the_document_read` (the next request is
  `DocumentText`, the copy is as it was); `a_number_the_copy_cannot_fill_has_the_document_read`;
  `a_block_that_went_is_no_longer_shown`; `a_block_given_again_as_lost_keeps_its_text`;
  `an_older_text_in_full_gives_its_label_only` (the copy has block 1 at change 2; the push has it at
  change 1 with kind `function_item`: the text stays, the kind is new). On the core in memory:
  `a_block_added_from_another_link_is_shown_with_no_reading` (`requests_seen()` has no
  `DocumentText`). In `opening.rs`: after `BlockAdded` the next request is `DocumentText`, and the
  block is there once it is answered.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide-view --test list_changes`. Expected: does not compile.
- [ ] **Step 3:** Build it, and repair the tests that gave the three messages by hand.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 3: every place is carried through a change of the list

**Needs:** Task 2.

**Files:**
- Create: `view/src/selections/through_the_list.rs`
- Modify: `view/src/view/from_core.rs`, `view/src/exchange.rs`, `view/src/changes.rs`,
  `view/src/selections/{selection,selection_set}.rs`, `view/src/pointed.rs`
- Test: `view/tests/list_changes.rs`

**Interfaces, produced:**

```rust
/// Where a place in the blocks there were is in the blocks there are.
pub(crate) struct ThroughTheList<'a> { before: &'a [WireBlock], after: &'a [WireBlock] }

impl<'a> ThroughTheList<'a> {
    pub(crate) fn of(before: &'a [WireBlock], after: &'a [WireBlock]) -> ThroughTheList<'a>;
    /// `None` only where no block of `after` shows a text.
    pub(crate) fn place(&self, at: Position) -> Option<Position>;
}
impl Exchange { pub(crate) fn carry_the_places(&mut self, through: &ThroughTheList); }
impl View { fn carry_the_places(&mut self, before: &[WireBlock]); }   // in from_core.rs
```

`place` takes the first of these that holds (call 4):

1. The block of `at` in `before` gives its file, its line in the file (the block's first line and
   the line ends before the byte) and how many bytes into the line it is. A block of `after` of that
   file, at the same version, that shows its text and has that line: that line, as many bytes in.
2. The block of the same number: the same byte, or the end of its text, at the start of a character.
3. The nearest line of a block of that file that shows its text, the one above first: its start.
4. The first byte of the block that is where the old one was in the order, else of the last block.

It is used at every list taken and at every document read once the window has opened. A document
of another connection is judged as today (`blocks_of_before`). What is carried, all by this one
function: the anchor and the head of each selection, the clicks and drags in line, what the
clipboard is to be pasted over, the indents given (one whose ends are in two blocks afterwards is
forgotten), and the landings that wait for a document. The heads then rest as after any change, and
the window keeps the first head in view if it was in view.

Nothing else moves: the keys so far, a count, a register, an operator that waits, the open change,
the record of the last change and an open composition stay as they are.

- [ ] **Step 1:** Failing tests. On the core in memory, with `Desk::on_nodes(&["fn now(&self) ->
  SystemTime {"])` and the cursor on line 37:
  `typing_a_function_below_puts_the_cursor_in_its_block` (press `o` and the letters of **`later`**,
  then `take_pushes_until_blocks(2)`: the head is in the second block, as many bytes into line 38 as
  before the push; the headers read `lines 35-37` and `lines 38-38`; the mode is as it was; an `x`
  pressed next gives `    fn later(&self) {}x`, and `requests_seen()` has no `DocumentText`);
  `undo_takes_the_block_away_and_redo_brings_one_back` (then `escape u`, pushes until 1 block: the
  head is in the block of `now`, on line 37; `ctrl-r`, pushes until 2 blocks: the new block has
  another number than the first one had, and the head is on line 38);
  `a_block_removed_by_somebody_else_leaves_the_cursor_where_it_was` (two blocks, the cursor in the
  lower one, `RemoveBlock` of the top one on another link: one block, the head at the same byte);
  `the_cursors_block_removed_by_somebody_else_goes_to_the_one_in_its_place` (the cursor in the top
  one, which is removed: the head is at byte 0 of the block left);
  `an_edit_in_a_block_that_somebody_removed_is_refused_and_said` (the reply to an `x` held, the
  block removed on another link, the reply let come: the status has the core's text, nothing
  panics, the head is in the block left). By hand, with block 1 of `one\ntwo\nthree\nfour\n` divided
  into lines 1 to 2 and 3 to 4 at the same version:
  `a_selection_over_the_division_keeps_both_ends`, `a_click_in_line_goes_with_its_line`,
  `a_begun_j_holds_and_k_ends_it` (the mapping of `begun_keys.rs`: `typed_so_far` is `j` before and
  after the push, `k` leaves typing, and no edit was sent), `an_operator_that_waits_takes_its_word`
  (`d`, the push, `w`: the edit names the block that has the word now),
  `the_record_of_the_last_change_holds` (`recorded_change()` is the same, and `.` types at the
  carried cursor), `an_open_composition_stays_at_the_cursor`,
  `a_block_found_again_has_its_text_and_the_cursor_keeps_its_line`,
  `a_cursor_whose_file_has_no_block_left_goes_to_the_block_in_its_place`.
- [ ] **Step 2:** Run the test file. Expected: the new tests fail, most on the head's block.
- [ ] **Step 3:** Build it. `place` is one function with no I/O; test it by its results.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 4: a key in flight through a change of the list (risky)

**Needs:** Task 3.

**Files:**
- Modify: `view/src/actions/edits.rs`, `view/src/exchange.rs`, `view/src/view/from_core.rs`,
  `view/src/copy.rs`
- Test: `view/tests/list_changes.rs`, `view/tests/typing.rs`

**Interfaces, produced:**

```rust
impl PlannedEdits {
    /// The same edits, as they were planned, with each landing carried.
    pub(crate) fn carried(self, through: &ThroughTheList) -> PlannedEdits;
    pub(crate) fn landings_after(&self, made: &[WireMade], changes: &[WireBlockChange],
                                 copy: &DocumentCopy) -> Vec<Landing>;
}
impl DocumentCopy {
    /// Whether one of `changes` is counted after a finding that its block here has not gone through.
    pub fn is_before_the_finding_of(&self, changes: &[WireBlockChange]) -> bool;
}
impl Exchange {
    pub(crate) fn keep_the_reply_for_the_list(&mut self, kept: TypedReply);
    pub(crate) fn reply_kept_for_the_list(&mut self) -> Option<TypedReply>;
}
pub(crate) struct TypedReply { planned: PlannedEdits, made: Vec<WireMade>, changes: Vec<WireBlockChange> }
```

Why: the core makes an edit at the bytes it named, in the block that holds them now. `made` names
the block that the request named, and the changes name the blocks there are. Three things follow.

- `Exchange::carry_the_places` also carries the landings of the edits that are to be sent and of
  those whose answer is awaited. The edits themselves stay as planned.
- A change is the view's own edit, with its text before a landing, when its number is no higher
  than one that `made` gives for a block **of the same file**. The copy says which file a block is
  of. A block of `made` that the copy no longer has counts for every file.
- The reply before the list (call 15). When the changes of a `Typed` reply do not fit and
  `is_before_the_finding_of` holds, the reply is kept, and the document is read as today. When the
  list is taken next, the kept reply's landings are carried and its changes applied. If they fit
  now, its `landings_after` take the place of the landings that wait for the document. If not, or if
  the document comes first, what waits is as today. A closed connection forgets it.

- [ ] **Step 1:** Failing tests, by hand. The copy has block 1 of `a\nb\n`, lines 1 to 2, `finding`
  0, the cursor after `b` where characters are typed. `x` is pressed, and its edit names block 1 at
  `3..3`. The core divided first: block 2 is `b\n`, line 2, `finding` 1, and the change, number 1,
  `finding` 1, puts `x` at `1..1` of block 2. `made` names block 1.
  `a_key_answered_before_the_division_is_told_lands_in_the_new_block`: the reply, then
  `list_changed(1, &[1, 2], ..)`, then the two `block_changed`, then the document that was asked for
  (`list: 1`, `a\n` and `bx\n`). The head is in block 2 at byte 2. A `y` pressed next names block 2
  at `2..2`.
  `a_key_answered_after_the_division_is_told_lands_there_too`: the list first, then the reply. The
  same head, and no `DocumentText` was asked.
  `a_key_in_line_behind_it_is_typed_after_it`: `y` pressed while `x` is in flight, in both orders:
  the edit of `y` is after the `x`.
  `an_edit_not_yet_sent_keeps_what_it_named`: its `block`, `last_change` and `finding` are those of
  before the list. On the core in memory:
  `fast_typing_through_the_division_keeps_its_order` (the keys of **`later`** and then `a b`, all
  given to the view before any reply is taken, then settled, then pushes until 2 blocks: line 38
  reads `    fn later(&self) {}ab`, and the head is after the `b`).
- [ ] **Step 2:** Run. Expected: the head is at the end of block 1, or the letters are out of order.
- [ ] **Step 3:** Build it.
- [ ] **Step 4:** Run all the checks, and `view/tests/typing.rs`, `waiting.rs` and `lost_blocks.rs`
  above all. Expected: pass. **Step 5:** Commit.

### Task 5: the list to add from (the largest task)

**Needs:** Task 2. It does not need Tasks 3 and 4.

**Files:**
- Create: `view/src/narrowed.rs`, `view/src/choosing.rs`, `view/tests/narrowed.rs`,
  `view/tests/choosing.rs`
- Modify: `view/src/prompt.rs`, `view/src/frame.rs`, `view/src/context.rs`,
  `view/src/keys/{built_in.rs,vim.toml}`, `view/src/actions/{action,registry,run}.rs`,
  `view/src/exchange.rs`, `view/src/view/{the_view,from_core,for_actions}.rs`
- Test: also `view/tests/begun_keys.rs`, `view/tests/actions.rs`, `view/tests/mapping.rs`,
  `view/tests/key_list.rs`

**Interfaces, produced:**

```rust
// narrowed.rs
/// Which of `rows` have the characters of `typed` in order, the best first (call 6). With nothing
/// typed it is all of them, in their order.
pub fn narrowed(typed: &str, rows: &[String]) -> Vec<usize>;

// frame.rs
pub struct Choices {
    /// What the prompt's line is shown after: `add: ` or `add: fixed_clock.rs > `.
    pub label: String,
    /// At most `CHOICE_ROWS`, top first.
    pub rows: Vec<Choice>,
}
pub struct Choice { pub text: String, pub is: ChoiceIs }
pub enum ChoiceIs { Chosen, ToChoose, NotToBeChosen }
Frame { pub choices: Option<Choices>, .. }

// choosing.rs
pub const CHOICE_ROWS: usize = 10;
pub(crate) struct Choosing { .. }      // the files, or a file and its nodes, and which row is chosen
pub(crate) enum Accepted { AFile(String), ANode { file: String, node: WireNode }, Nothing }
impl Choosing {
    pub(crate) fn of_files() -> Choosing;                         // the files are still to come
    pub(crate) fn with_files(self, files: Vec<String>) -> Choosing;
    pub(crate) fn with_nodes(self, file: String, nodes: Vec<WireNodeToAdd>) -> Choosing;
    pub(crate) fn back(self) -> Option<(Choosing, String)>;       // the files and their line, or closed
    pub(crate) fn next(self, typed: &str) -> Choosing;
    pub(crate) fn previous(self, typed: &str) -> Choosing;
    pub(crate) fn accepted(&self, typed: &str) -> Accepted;
    pub(crate) fn choices(&self, typed: &str) -> Choices;
}
// prompt.rs: a prompt asks for an action, or is the line of a list
impl Prompt { pub(crate) fn choosing(choosing: Choosing) -> Prompt; pub(crate) fn list(&self) -> Option<&Choosing>; }

// actions: `add_to_document`, `choose_next`, `choose_previous` (plain, no argument)
Action::AddToDocument, Action::ChooseNext, Action::ChoosePrevious
// exchange.rs
impl Exchange {
    pub(crate) fn ask_for_the_files(&mut self);
    pub(crate) fn ask_for_the_nodes(&mut self, file: String);
    pub(crate) fn ask_to_add(&mut self, file: String, node: WireNode);
}
Asked::Files, Asked::Nodes { file: String }, Asked::Added
```

- **One state.** The list lives in the prompt (call 5), so the two cannot be out of step. The
  editor has one more context of its own, `list`, `closed` or `open`, which `Context::with_the_prompt`
  sets with `prompt`. A typed character, a composition and a begun sequence of keys go into the
  prompt's line by the code there is. Each change of the line chooses the first row that can be.
- **The rows.** A file is its path. A node is its kind, padded to the widest kind of the file, two
  spaces and its first line. The file's own row is `file` and `(whole file, 38 lines)`. A node with
  `in_block` ends with `  (in the document)` and is `NotToBeChosen`. The files are narrowed over
  the path, the nodes over the kind, a space and the first line. The label after a file is chosen
  has the last part of its path.
- **The actions.** `add_to_document` can run with the prompt closed. It opens the list, asks
  `Files` and pauses its row, as `save` does. `choose_next` and `choose_previous` can run with the
  list open, stop at the ends and step over a marked row. `prompt_accept` with the list open: a file
  asks `NodesToAdd` and pauses; a node closes the list, asks `AddBlock` at the top and pauses;
  nothing chosen does nothing. `prompt_cancel` and `prompt_delete_back` are as call 5 says. None of
  the new actions is in the record of a change, and each makes an operator that waits give up.
- **The replies.** `Files` and `NodesToAdd` fill the list, and the row goes on, so the keys pressed
  meanwhile are taken after it, in order. After `BlockAdded` the document is read (Task 2), and once
  it has come there is one selection, empty, at the first byte of that block, shown in the window
  (call 11). A refusal of any of the three closes the list and is said (call 9).
- **The frame.** `prompt` is the line, as today. `choices` has the label and the rows around the
  chosen one. `keys` is `None` while the list is open, and the text gives up as many rows as the
  list has (call 7).
- **`vim.toml`** (call 16), and a line for each new action in the registry:

```toml
# in the layer `mode != insert and prompt == closed`
keys."space a" = "add_to_document"

# a new layer, after the prompt's
[[layer]]
when = "list == open"
keys."ctrl-n" = "choose_next"
keys."down" = "choose_next"
keys."ctrl-p" = "choose_previous"
keys."up" = "choose_previous"
```

- [ ] **Step 1:** Failing tests. `view/tests/narrowed.rs`: `clo` over `src/platform/ports/clock.rs`,
  `src/platform/adapters/fixed_clock.rs`, `tests/clock.rs`, `docs/CLOSING.md` and
  `src/cli/lookup.rs` gives them as `tests/clock.rs`, the `ports` one, the `adapters` one,
  `docs/CLOSING.md`, `src/cli/lookup.rs`; a row without the letters is left out; nothing typed gives
  all in order; a letter that is not ASCII; 20,000 paths are narrowed in one call (Review Focus 5).
  `view/tests/choosing.rs`, on a desk whose disk has the two files of `TestCore`:
  `space_a_lists_the_files_and_letters_narrow_them` (after `space a` the label is `add: `, two
  rows, the first `Chosen`; after `f i x` one row, the path of version A, and `prompt` is `fix`);
  `enter_on_a_file_lists_its_nodes_and_marks_those_in_the_way` (on `Desk::on_nodes` with `now`: the
  label is `add: fixed_clock.rs > `, the row of the file and the row of `now` are `NotToBeChosen`
  and end with `(in the document)`, and the first other row is `Chosen`);
  `enter_on_a_node_adds_it_at_the_top_with_the_cursor_in_it` (`p u b space f n space a t`, `enter`:
  an `AddBlock` at the top was asked, the first block's first line is
  `pub fn at(time: SystemTime) -> Self {`, the head is at its byte 0, `choices` and `prompt` are
  `None`, the status is `main  2 blocks`);
  `the_choice_steps_over_marked_rows_and_stops_at_the_ends` (`ctrl-n`, `down`, `ctrl-p`, `up`);
  `escape_goes_back_to_the_files_with_their_line_and_then_closes`;
  `backspace_on_an_empty_line_goes_back_too`; `a_key_that_is_not_bound_leaves_the_list_open` (`f5`);
  `keys_typed_before_the_files_come_narrow_them_in_order` (`space a` with the reply held, `f i x`,
  the reply: the line is `fix`, one row); `a_refusal_closes_the_list_and_is_said` (the `AddBlock`
  refused with a text: `choices` is `None` and the status is that text);
  `a_file_that_went_is_refused_and_said`; `a_file_of_one_node_lists_its_own_row`;
  `ten_rows_are_shown_around_the_chosen_one` (25 files, `ctrl-n` 12 times);
  `the_list_of_keys_is_not_shown_with_the_list`. In `begun_keys.rs`:
  `in_the_lists_prompt_j_k_ends_it_where_it_is_bound` (the mapping `LONGER`: after `space a c j`
  the `j` is shown and the line is `c`; after `o` the line is `cjo`; after `j k` the list is closed)
  and `in_the_lists_prompt_j_k_is_typed_where_it_is_not_bound` (the mapping `J_K`: after
  `space a j k` the line is `jk` and the list is open). In `actions.rs` and `key_list.rs`: the three
  actions read back from their text and are in the registry.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide-view --test narrowed --test choosing`. Expected:
  does not compile.
- [ ] **Step 3:** Build it: `narrowed`, then `Choosing` and the prompt, then the actions and the
  exchange, then the mapping. Commit after each of the three if the checks pass.
- [ ] **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 6: the window paints the list

**Needs:** Task 5. macOS only.

**Files:**
- Modify: `window/src/painted_rows.rs`, `window/src/frame_element.rs`
- Test: `window/tests/window.rs`

**Interfaces, produced:** `Places { pub(crate) choices: Range<usize>, .. }`: the rows of the list,
just above the status row, where the list of keys is at other times.

- A chosen row is `> ` and its text, in the colour of a key's name. Any other row is two spaces and
  its text: plain, or in the status row's colour when it is not to be chosen.
- With the list open the status row is the label and the line, `add: clo`, in place of `:` and the
  line. The cursor is a bar at its end, as in the prompt.
- A click or a drag on a row of the list does nothing.

- [ ] **Step 1:** Failing tests: `the_list_to_add_from_is_painted_above_its_prompt` (after `space a`
  and `f i x`: the status row reads `add: fix`, the row above it `> ` and the path of version A, and
  the text has one row fewer); `a_row_that_cannot_be_chosen_has_the_status_colour`;
  `a_click_on_the_list_does_nothing`; `the_list_goes_into_a_small_window`.
- [ ] **Step 2:** Run `cargo test -p sorcerer-ide-window --test window`. Expected: the new ones fail.
- [ ] **Step 3:** Build it. **Step 4:** Run all the checks. Expected: pass. **Step 5:** Commit.

### Task 7: taking a block out, a window started on a block, and what is shown of a block

**Needs:** Tasks 3 and 5.

**Files:**
- Modify: `view/src/actions/{action,registry,run}.rs`, `view/src/exchange.rs`,
  `view/src/view/{from_core,for_actions,the_view}.rs`, `view/src/keys/vim.toml`,
  `view/src/out_of_date.rs`, `view/src/copy.rs`, `view/src/layout.rs`, `view/src/frame.rs` (a comment)
- Test: `view/tests/choosing.rs`, `opening.rs`, `frame.rs`, `lost_blocks.rs`, `connecting_again.rs`,
  `following.rs`, `colour.rs`, `mapping.rs`

**Interfaces, produced:** `Action::RemoveFromDocument` (`remove_from_document`),
`Exchange::ask_to_remove(&mut self, block: u64)`, `Asked::Removed`. In `vim.toml`, beside `space a`:
`keys."space x" = "remove_from_document"`.

- **Removing.** The action needs a cursor. It asks `RemoveBlock` for the block of the first head and
  pauses its row. After `BlockRemoved` the document is read (call 2), and the cursor goes where
  Task 3 says: to the block that took its place. A refusal is said on the status row with the
  core's text, and nothing changes.
- **A window started with a file** (call 12). When the first document has a block of that file,
  nothing is added, as today. New: there is then one selection, empty, at the first byte of the
  first block of that file that shows its text, shown in the window.
- **What is shown of a block.** There already: the file and the lines in each header, `unsaved`,
  `lost`, `unreadable: <reason>`, the last text of a lost block to read and copy, and `save`, which
  writes every file of the document and says what became of each. New (call 13): after `lost` or
  `unreadable: <reason>` the header has two spaces, the kind, a space and the first line, unless the
  kind is `file`.
- **`behind` goes** (call 14): `OutOfDate::FileHasChanged`, `passes_in_a_moment`,
  `DocumentCopy::has_a_text_to_come`, what `Exchange` keeps of blocks with a text to come and the
  look at the disk that it asked for, and their tests. `wants_a_moment` is then only for a mark in
  doubt. A test that needs a text that is out of date for another reason than `lost` uses
  `unreadable`.

- [ ] **Step 1:** Failing tests. In `choosing.rs`:
  `space_x_takes_the_block_under_the_cursor_out` (blocks of `at` and `now`, the cursor in the top
  one: one block is left, the head is at its byte 0, the status is `main  1 block`);
  `the_last_block_of_a_file_with_unsaved_edits_stays_and_the_refusal_is_said` (one block, of `now`;
  `i x escape`, then `space x`: the block is still there, and the status names the file and says
  that it has unsaved edits, in the words of the core's refusal); `once_saved_it_goes` (`: w enter`,
  then `space x`: no block, the status is `main  no blocks`);
  `a_lost_block_with_its_last_text_can_be_taken_out`;
  `space_x_where_there_is_no_cursor_says_it_cannot_run`. In `opening.rs`:
  `a_window_started_on_a_file_that_has_a_block_adds_nothing_and_goes_to_it` (the document has the
  system clock's file and, below it, `now`; opened with the path of version A: no `Nodes` and no
  `AddBlock` was asked, and the head is at byte 0 of the block of `now`). In `connecting_again.rs`:
  the cursor stays on its text when the link opens again. In `frame.rs`:
  `the_header_of_a_lost_block_has_its_label` (`src/a.rs  lines 35-37  lost  function_item fn
  now(&self) -> SystemTime {`), and one of a whole file has none. In `mapping.rs`: `space x` and
  `space a` are bound in the built-in mapping where characters are not typed, and not where they are.
- [ ] **Step 2:** Run the four test files. Expected: the new tests fail.
- [ ] **Step 3:** Build it, `behind` last, in a commit of its own.
- [ ] **Step 4:** Run all the checks. `grep -rn '"behind"' view/src window/src` gives nothing.
  Expected: pass. **Step 5:** Commit.

### Task 8: the documents in step, the report and the hand run

**Needs:** every task above.

**Files:**
- Modify: `docs/architecture.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`, `.sorcerer/scry.toml`,
  `.sorcerer/spellbook/rules.toml` (comments), the design (a line in 5.4 and 5.6 for the calls above)
- Create: `docs/reports/<date>-window-4-view.md`

- [ ] **Step 1:** Bring the documents in step.
  - `docs/architecture.md`: the rule of the list; that a place is carried by file, line and column;
    the reply kept for the list; the list as the prompt with rows; three states and no `behind`.
  - `CLAUDE.md`, the view's rules: `lost` and `unreadable` only; the list is the prompt, so an
    unbound typed character goes into its line; a change of the list is taken with no reading.
  - `.sorcerer/scry.toml`, `the-view-and-the-window`: the same, in step with `CLAUDE.md`. Note in
    `rules.toml` what `spellbook check` cannot see: that only `through_the_list.rs` moves a place
    from one block to another.
  - `CONTRIBUTING.md` and `README.md`: the keys `space a`, `space x` and those of the list; that
    the window may be started with no file; and that the core and the window can be installed from
    `main` again.
- [ ] **Step 2:** Run all the checks. Expected: pass. Commit.
- [ ] **Step 3:** Write the report: what was built, the calls of this plan and those made while
  building, the numbers of tests, the known limits below, and the hand run. Nobody has run it by
  hand: say so. The hand run is this table, each row checked against the test that pins it, with
  the exact text that the status row and the headers show taken from a run of the tests:

| # | Do | See |
|---|---|---|
| 1 | `cargo install --path .` and `cargo install --path window`. `sorcerer-ide stop` if a core runs. In one terminal `sorcerer-ide serve`, in a second `sorcerer-ide-window` | A window, `main` and its number of blocks on the status row |
| 2 | `space a`, type `adapters/fixed`, `enter`, type `fn now`, `enter` | The rows narrow at each letter. Then the block of `now` at the top, the cursor on its first line |
| 3 | `space a`, `adapters/fixed`, `enter`, type `fn at`, `enter`. Then `space a`, type `tests/clock`, `enter`, type `fn `, choose a test with `ctrl-n`, `enter` | Three blocks, the newest at the top, each header with its file and lines |
| 4 | `space a`, `adapters/fixed`, `enter`, type `fn `. Then `escape` twice | The rows of `now` and `at` end with `(in the document)`, and `ctrl-n` steps over them. The first `escape` shows the files, with `adapters/fixed` typed. The second closes the list |
| 5 | In `now`, on its last line: `o`, type `fn later(&self) {}`, then `escape` | A header appears above the new line. The cursor does not jump, and every letter is in order |
| 6 | `u`, then `ctrl-r` | The block of `later` goes and the cursor is in `now`. Then a block of `later` is back |
| 7 | `:w` and `enter` | The status row names each file as saved, and no header says `unsaved` |
| 8 | `sorcerer-ide stop`, then `sorcerer-ide serve` again | The window says that the core is not answering, then shows the same blocks |
| 9 | In a third terminal `git stash`, then `git stash pop` | The block of `later` says `lost` and keeps its text. Then it is shown again |
| 10 | In the block of the test: `x`, then `space x`. Then `u`, `space x` | The refusal: the file has unsaved edits. After the undo the block goes, and the cursor is in the block that took its place |
| 11 | `space a`, then `j`, then `k` | With `j k` bound in the prompt the list closes. With it bound only where text is typed the line reads `jk`. The `j` is never lost |
| 12 | In the block of `later`: `d d`, then `:w` and `enter` | The file is as it was before the run, and `git status` names no file |

- [ ] **Step 4:** Commit the report.

---

## Known limits, for the report

- A block that was lost before the window first saw it has no line, so no cursor can stand in it
  and `space x` cannot take it out. `sorcerer-ide document` gives its number and
  `sorcerer-ide remove <number>` takes it out.
- One reading of the document for each block added or removed by this window (call 2).
- The list has the files as they were when it was opened. A file made since is there the next time.
- A marked row says that it is in the document, not in which block, and choosing it does not go there.
- Removing a block forgets the undo of what was typed in it (decided in the core's half for now; the
  maintainer may overrule).
- A reply to typing kept for a list that never comes is settled by the reading, as before this
  plan: the cursor may then be at the end of the upper block.
- Everything else in the core's report stands.
