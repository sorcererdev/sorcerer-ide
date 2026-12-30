# Deleting a definition, and an undo that knows blocks: Implementation Plan
> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** `space d` deletes the definition around the cursor after a yes/no question, and `u` brings back the code and
its block, also after `space x` (issue #36).

**Architecture:** A document has one list of blocks, shown or away; an away block follows its file by the same code. A
group of the history holds edits and the blocks away while it is made or undone, and a turn swaps them. `workspace`
says what a definition is and which bytes go; `documents` deletes by a typed edit; the view asks the question.

**Spec:** [the design](../specs/2026-12-29-comfortable-to-edit-in-design.md), section 4. No new dependency.
## What changes in the design
The design had a second list, of the blocks set aside. It goes, and a document has one list of blocks, each shown or
away. The failures found in the second list were of two kinds: a walk over the blocks that left it out, and state that a
group kept beside it. Section 4 of the design has the new wording, under "The model", in "Deleting" and in
"Approaches".
## Global constraints
- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools; save before `cargo` and `git`.
- No file is read from the disk or parsed with the documents' lock held.
- No file of `view/src/` or `window/src/` names a mode, and no key is handled outside the mapping.
- New message fields are `#[serde(default)]`. The store's format does not change.
- Tests: the files touched while working; before the commit the changed crates once (`cargo test -p sorcerer-ide`, and
  `-p sorcerer-ide-view -p sorcerer-ide-window` where they changed), with `cargo build --workspace`, fmt, clippy,
  `spellbook check` and `sync --check` at the same time.
- One signed-off commit for each task; the last has `Closes #36`. Each task changes the documents that it makes untrue.
## Review focus
1. No undo or redo changes text that is not shown afterwards, but where its block stays away and the person is told.
2. Every walk that follows, finds, loses or saves takes the away blocks, and nothing told, kept or judged between two.
3. The edit and the change of the list are one change under one lock: nobody sees the text gone and the block there.
4. The order of reply and push in the view: a block number that comes back is a live block again, and keeps its keys.
5. A `y` deletes only after the person could see the question, and only the definition that it named.
## Task 1: Blocks that are away, and `space x` in the history (core)
**Files:** in `src/documents/internals/domain/`: `block.rs`, `document.rs`, `groups.rs`, `own_changes.rs`,
`found_again.rs`, `held_documents.rs`, `kept_document.rs`; `commands/remove_block.rs`, `undo.rs`; `queries/`;
`src/protocol/messages.rs`, `commands/answer.rs`; `view/src/exchange.rs`, `view/src/view/from_core.rs`. Tests: a new
`tests/documents_away.rs`; `documents*.rs`, `protocol_*.rs`, `cli_replies.rs`; `view/tests/list_changes.rs`.\
**Produces:** `Block::is_shown()`, over `Shown::{Yes, Away { had_text: bool }}`. `Document::blocks()` gives the shown
ones, and `block(number)` refuses an away one as `NoSuchBlock`. `Group { number, changes, away_made: Vec<BlockNumber>,
away_undone: Vec<BlockNumber> }`. `Undone { group, changes, shown: Vec<BlockNumber>, stayed_away: Vec<BlockNumber> }`;
`Answer::Undone` and `Answer::Redone` gain both as `Vec<u64>`. `HeldDocuments::change_with_files` takes a `follow` that
also gives `Vec<DocumentEvent>`, put in line under the lock. What an undo makes carries the `FileText` of each file.
- [ ] One list. All blocks: every walk that follows, seeks or loses, `has_a_block_of`, `last_change_followed`, `files`,
  `down_the_files`. The shown only: `order`, `with_block`, `block_in_the_way_of`, a reading, `KeptDocument::of`,
  `nodes_to_add`, and all that is told: `with_each_block_of` and the events of a finding and a loss leave the away out.
- [ ] `space x` makes the block away, and a closed group with it in `away_made`, and drops the undone groups. Typing
  after it starts another. A group with only a block is not dropped as empty. `without_edits_in` is no longer called
  on a removal. `had_text` says whether the block had more than blanks as it went.
- [ ] `held_before` has every block. In a take-back a piece goes to the shown block that had it, as today, and only a
  shown block takes one whose block is gone. Each away block takes the pieces that lay in its bytes then, and moves
  past those that lay above them. Text typed at the edge of an away block is outside it, as for any other block.
- [ ] A finding seeks all blocks and puts each where it was found. Among the shown ones only: `with_none_over_another`,
  the new blocks of a division and the blank ones joined. An away block keeps all its bytes, and is divided once it is
  shown: else what was typed in it would be in no block.
- [ ] An undo takes the edits back, then brings `away_made` back in the order of the file; a redo takes `away_made`
  out and brings `away_undone` back. One comes back unless it has no bytes, or is blank with `had_text`, or shares a
  byte with a shown block that is not strictly inside it; it stays in its set then, and is in `stayed_away`. Every
  block of less is inside a whole file. Shown blocks inside one that comes back go away: they are `away_undone` from
  then. The parts of a divided block are in the sets that it is in.
- [ ] After a turn with blocks, `find_again`, then `keep_documents`; `undo_in` and `redo_in` call `pass_told_on`.
  `blocks_changed` gives a returned block in full, `changes` leaves it out. A turn of blocks alone is no refusal.
- [ ] View: a block that is in `shown` is no longer `taken_out`. The cursor goes to the start of the first of `shown`,
  once the list has come; without one it lands as now. `stayed_away` says `some of what came back is not shown`. A block
  taken out while lost or unreadable stays away too.
- [ ] Cases, on version A of `fixed_clock.rs`: `space x` on `now`, `u`, `ctrl-r`, `u`, each back between its neighbors;
  type, `space x`, type in `at`, then `u` three times and `ctrl-r` three times, with file and list compared after each;
  the last block out and back. `now` emptied by typing, `space x`, `u`, `u`: the empty block, then its text.
- [ ] Between the two an agent changes `now` (back with the new text), changes `at`, empties `now` or renames the file
  (it stays away). `now` and `at`, which touch, both out, and an agent's line put between them: each has its own text.
- [ ] The `impl` added over `now` away: `now` stays away. `now` added inside the `impl` away, and typed in: on `u`, `u`
  the `impl` takes its place, and `ctrl-r`, `ctrl-r` types in a `now` that is shown. The same definition added again:
  the shown one stays. A second connection is told of each step, and never of an away block.
- [ ] A random test: typing, `space x`, adding, an agent's edits, `u` and `ctrl-r` in any order. Shown blocks never
  overlap, no turn changes a byte outside the shown blocks, and undoing all without an agent gives the first text.
## Task 2: `space w` saves what is away too (core)
**Files:** `src/documents/commands/save_document.rs`, `remove_block.rs`; `internals/domain/document.rs`, `groups.rs`,
`refusal.rs`; `src/protocol/commands/answer.rs`. Tests: `documents*.rs`, `protocol_documents.rs`; `view/tests/`.\
**Produces:** `Groups::names(block)`. `DocumentsRefusal::UnsavedEdits` is gone. There is no list of files to save.
- [ ] `space w` saves the file of every block, shown ones first, each file once. Under the same lock it then drops each
  away block that no group names and whose file has nothing left to save. Nothing else forgets a block.
- [ ] `space x` on the last block of a file with unsaved edits works. `space w` then writes the file and the status row
  names it, as it names every saved file. A second `space w` does not name it. Task 4 tests it for a deletion.
- [ ] Last block out, `space w`, `u`, type, `space w`: both saves reach the disk. Type in `now`, `space x`, then 1,024
  groups in another file, so that no group names the block: `space w` still saves its file, and then drops it.
## Task 3: What a definition is (core, `workspace`)
**Files:** `src/workspace/internals/domain/line_facts.rs`, a new `definition.rs` beside it, `deletion.rs`;
`internals/adapters/language.rs`; new `queries/definition_at.rs` and `queries/deletion_of.rs`;
`commands/delete_node.rs`. Tests: a new `tests/workspace_definitions.rs`; `workspace_delete.rs`.\
**Produces:** `LineFacts.definition_kinds: &[(&str, &str)]`, a node kind and its word. `Definition { node: NodeId, name:
String, word: String, lines: (usize, usize) }`. `definition_at(workspace, &DefinitionAtRequest { file, version, byte })
-> Result<Option<Definition>, Refusal>`. `deletion_of(workspace, &file, &HeldNode) -> Result<DeletionWorkedOut,
Refusal>` with `version`, `edit: TextEdit` and `lines`. `delete_node` uses the same working-out.
- [ ] Rust: `function_item` and `function_signature_item` (`fn`), `struct_item`, `enum_item`, `union_item`,
  `trait_item`, `impl_item`, `mod_item`, `const_item`, `static_item`, `type_item` and `associated_type` (`type`),
  `macro_definition` (`macro`). No call of a macro, `use` or `extern` block.
- [ ] TOML: `table`, `table_array_element`. Markdown: a `section` that starts with a heading, not the text above the
  first one. JSON, YAML and plain text: none.
- [ ] Names: `fn now`, `impl Clock for FixedClock` without its bounds, `table [package]`, `section Goal`.
- [ ] The smallest definition whose own lines hold the byte, with its doc comment, attributes and trailing comment:
  above a method it is the method, not the `impl`. Between two methods it is the `impl`, in a `let` the function, in a
  `use` none.
- [ ] `deletion_of` refuses what `delete_node` refuses: `fn b` in `mod a { fn b() {} }` and one of two constants on a
  line (`SharesALine`), a changed node (`NodeChanged`), a rest that does not parse (`BreaksTheParse`). Typed edits that
  wait are parsed in a copy, with no lock held; a broken text gives `NotParsing`.
- [ ] The only definition of a file leaves it empty. The cases of `workspace_delete.rs` pass unchanged.
## Task 4: Deleting it as one step of the history (core)
**Files:** new `src/documents/commands/delete_definition.rs` and `src/documents/queries/definition_in_block.rs`;
`undo.rs`, `groups.rs`, `own_changes.rs`, `held_documents.rs`; `src/protocol/messages.rs`, `commands/answer.rs`;
`src/cli/queries/reply_text.rs`. Tests: a new `tests/documents_deleting.rs`; `protocol_documents.rs`, `cli_replies.rs`.\
**Produces:** `Request::DefinitionAt { document, block, version, last_change, finding, byte }`, answered by
`Answer::Definition { found: Option<WireDefinition> }` with `WireDefinition { file, node, name, word, lines }`.
`Request::DeleteDefinition { document, file, node }`, answered by `Answer::DefinitionDeleted { group, changes, lines }`.
`Group` gains `step: Step`, one of `Typed`, `TookOut` and `Deleted`. The reason `not_read_yet`.
- [ ] The byte is taken from the block to the file through the changes since, as a typed edit's is. When the file moves
  on between that and the answer, 3 tries, then `not_read_yet`.
- [ ] `DeleteDefinition` works out the edit, then makes it under the lock only if the file is the same, by the loop of
  `type_in_blocks`. When the file moved on it works it out again from the node's id.
- [ ] In the same change every shown block that lost bytes to the edit and is blank now goes into `away_made`; a redo
  of a `Deleted` group does it anew. A block of the `impl` stays, one with the definition and a blank line goes.
- [ ] A piece of a deletion that comes back goes into the blocks that had it, or into a shown block with bytes on both
  sides of it, and else into none. A typed one still goes into the nearest shown block. By the rule for typed ones the
  blank line that went with `now` would come back into the block of `at` above it.

- [ ] Version A: delete `now` with blocks `now` and `at`; `u` gives the text byte for byte and the block in its place;
  `ctrl-r`; `u`. The same for a block that is the whole `impl`, for two method blocks when the `impl` goes, for a method
  with doc comment, attribute and trailing comment, and for the only definition of a file. `space x` on `now`, delete
  the `impl`, `u`, `u`: `now` has its text. Delete the `impl`, `u`, add `at`, `ctrl-r`, `u`: `at` goes and comes back.
- [ ] An agent edits elsewhere between deletion and undo: all comes back. It types at the place itself: the first `u` is
  refused (`changed_since`), the second goes to the group before.
- [ ] A block added around a deleted one: on `u` the text returns in the shown one and the old block stays away. In
  Markdown: `## B`, the last section, deleted; `# T` added; `u`. The text is back in one block only. `B` returns at the
  edge of `T`, not inside it, so read the result before you fix it in the test.
- [ ] The node changed since the question: `node_changed`, and nothing is deleted, taken out or put in the history.
## Task 5: The question (view)
**Files:** a new `view/src/question.rs`; `view/src/context.rs`; `view/src/keys/key_state.rs`, `built_in.rs`, `vim.toml`;
`view/src/actions/action.rs`, `registry.rs`, `run.rs`; `view/src/view/for_actions.rs`, `from_core.rs`, `the_view.rs`;
`view/src/exchange.rs`; `CLAUDE.md`, `CONTRIBUTING.md`, `docs/architecture.md`, `.sorcerer/scry.toml`,
`.sorcerer/spellbook/rules.toml`. Tests: a new `view/tests/deleting.rs`; `menu.rs`, `random_keys.rs`.\
**Produces:** the actions `delete_definition` and `answer_yes`. The context `prompt` gains the value `question`, so
every layer with `prompt == closed` is off while a question is open. `Asked::Definition` and `Asked::Deleted`. `Question
{ file, node, text }`, shown in the status row.
- [ ] `keys."space d" = { do = "delete_definition", name = "delete this definition" }` beside `space x`. A layer with
  `when = "prompt == question"` binds `y` to `answer_yes`. Every other key, typed or not, a click and `escape` are
  `cancel`, which closes the question and is not run again as its usual action. The wheel still scrolls.
- [ ] The row reads `delete fn now from clock.rs, lines 35-37? y/n`, with `line 6` for one line. A long name is cut in
  the middle, so that `y/n` and the lines are always seen.
- [ ] Before asking, indents that nobody typed after go out, as before `space x`. What is pressed between `space d` and
  the question is let go when it opens: `space d y` typed fast deletes nothing, and a second `y` does.
- [ ] `not_read_yet`: asked again, 3 times in all, then `the file is still being read`. No definition: `no definition
  here`. Broken: `the file does not parse, so no definition is found`. A push leaves the question open.
- [ ] `y` when the definition changed: `the definition changed, nothing was deleted`. The document read again leaves the
  question open, as a push does: the core judges `y` by the node. The close of the connection closes it.
- [ ] After the deletion the cursor is on the nearest line of the same file that is shown, else in the block that took
  the place; an empty document looks as now. The clipboard is untouched.
- [ ] `u` puts the cursor at the start of the block that came back. `space d` `y` `u` `ctrl-r` `u`, also with `2u`. Keys
  typed right after `y` go to where the cursor lands. `random_keys.rs` gains `space d`, `y` and `n`.
- [ ] In the documents: a block shown or away, a removal as a step of the history, what `space w` saves, the messages,
  the question; `scry.toml` and `rules.toml` no longer say that a removal forgets undo groups.
