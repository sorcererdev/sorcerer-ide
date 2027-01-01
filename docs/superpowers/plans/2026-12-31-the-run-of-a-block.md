# The run of a block: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** in the notes the depth of a block is seen, and taking out, moving and folding act on a block with all that is under it.

**Architecture:** the rule by which a depth is read is one small type of the kernel, which `documents`, `notes` and the view use.
`documents` gets two commands, `move_block` and `fold_block`, and its `remove_block` takes the run. A block that is folded away
stays shown to all rules of the core, and is left out of what windows are sent. The view draws the depth as columns that are no
text.

**Spec:** [One buffer of blocks for work with agents](../specs/2026-12-31-buffer-of-blocks-design.md), sections 4, 5, 12, and step 3
of section 13.

## Not in this step

The star (step 4), a conversation that goes on (step 5), the changed code under a task (step 6), code in this buffer (step 7).

## What the spec leaves open, and what is done

| Question | Ruling |
|---|---|
| What a move may change | Only what the moved block is under. Every other block is under the same one before and after. |
| Down, up | The block changes places with the next or the last one under the same parent, each with its run. |
| Out | It goes below the whole run of its parent, as deep as that. So its later siblings do not come under it. |
| In | It becomes the last one under the sibling above it. Where that one is folded it is shown, so the block stays in sight. |
| No place to go to | Nothing moves, and the status row says why. |
| What the undo of a move remembers | The place as "under this one, behind that one", and no index. An answer that came meanwhile is in nobody's way. |
| Is folding a step of the history? | No, as it changes nothing but what is seen. It is kept over a restart. |
| An undo changes something that is folded away | What is folded over it is shown. No undo works unseen, and the cursor goes there. |
| An answer comes under a folded block | It stays folded, and nothing moves. |
| A person makes a block under a folded one | The folded one is shown. |
| The undo of a block that was made, with an answer under it by now | The answer goes along, and the redo brings both back. |
| `backspace` in an empty block that has others under it | It stays, and the status row says that `space x` takes out all. |
| `tab` with nothing under the block | Nothing, and the status row says so. |
| How far a depth is drawn in | 2 columns for each, a third of the pane at most. |

## Global constraints

- The rules of `CLAUDE.md` hold. A command asks a block for its role, and never the document for its name.
- A block of the code buffer has no role, is at depth 0 and has nothing under it: nothing changes there.
- No text is lost, and what is folded away is saved, searched for overlaps and told to agents as before.
- No cursor goes into the drawn depth, and nothing copies it.
- An older core refuses the two requests in words. An older window reads past `folded`. The store is of format 5.
- Each commit builds, and its tests pass.

## Review focus

1. An answer comes while its question is moved, or the move is undone (task 2).
2. Blocks that are away among those that move: each comes back beside the one it was below (task 2).
3. An undo of typed text, of a made block and of a removed one under a folded block (task 3).
4. Two windows: one folds the block that the cursor of the other is in (task 3, task 5).
5. Long lines, tabs, wide characters, a click and a selection in a block that is drawn further in (task 4).

## Task 1: The run, and taking it out

**Files:** create `src/kernel/nesting.rs`, `tests/kernel_nesting.rs`, `tests/documents_runs.rs`. Modify
`src/notes/internals/domain/list.rs`, `src/documents/internals/domain/{document,blocks_turned}.rs`, `commands/remove_block.rs`.

**Produces:**

```rust
/// The depths of a list as they are read: each at most one more than the one above it.
pub struct Nesting(Vec<usize>);
impl Nesting {
    pub fn of(given: impl IntoIterator<Item = usize>) -> Nesting
    pub fn depth(&self, index: usize) -> usize
    pub fn run_of(&self, index: usize) -> Range<usize>      // the block and all that is under it
    pub fn above(&self, index: usize) -> Option<usize>      // the one that it is under
}
impl Document { pub fn run_of(&self, block: BlockNumber) -> Vec<BlockNumber> }  // top first, the block itself too
```

- [ ] `Nesting`, by hand and by chance: given `0 3 1 2 2 0` it reads `0 1 1 2 2 0`; the run of the first is `0..5`; each block but
  those at 0 has one above that is one less deep; a block is in the run of exactly those that it is under.
- [ ] `remove_block` on a note with a question and its answer takes out the three as one step; one undo brings the three back in
  order, and a redo takes them out. In a document without roles it takes out the one block. Undo of a made question that was
  answered takes both out, and the redo shows both.
- [ ] `NotesList` rests on `Nesting`. Build, run the two, `documents_roles`, `notes_list`, `notes_blocks`, commit.

## Task 2: A block is moved with its run

**Files:** create `src/documents/internals/domain/moving.rs`, `src/documents/commands/move_block.rs`, `tests/documents_moving.rs`.
Modify `document.rs` (`Place`), `adding.rs`, `groups.rs`, `blocks_turned.rs`, `undo.rs`, `make_block.rs`, `refusal.rs`, and in
`notes` `list.rs`, `make_here.rs`, `write_answers.rs`.

**Produces:**

```rust
pub enum Direction { Up, Down, Out, In }
/// A place among the blocks: under one of them or under none, and behind one that is under the same, or first there.
pub struct Spot { pub under: Option<BlockNumber>, pub behind: Option<BlockNumber> }
pub struct Moved { pub block: BlockNumber, pub from: Spot, pub to: Spot }        // on a group, with Step::Moved
pub struct MoveBlockRequest { pub document: DocumentName, pub block: BlockNumber, pub to: Direction }
pub fn move_block(&Documents, &MoveBlockRequest) -> Result<(), DocumentsRefusal>

DocumentsRefusal::NowhereToMove { block: BlockNumber, to: Direction }

// Two more places for a new block. Its depth comes from them, found under the same lock.
Place::LastUnder(BlockNumber)   // below the run of it, one deeper
Place::Behind(BlockNumber)      // below the run of it, as deep
```

- [ ] Each direction by hand on `a(b(c) d) e`: `d` up is `a(d b(c)) e`; `b` down is `a(d b(c)) e`; `b` out is `a(d) b(c) e`;
  `d` in is `a(b(c d)) e`; each that has no place is refused with its words and changes nothing.
- [ ] By chance, with away blocks among them: no other block has another parent; each step undone in turn gives the list of before,
  and redone the list of after, away ones included.
- [ ] An answer that comes between a move and its undo is under its question after both. `write_answers` finds its place under the
  documents' lock.
- [ ] One list is told for a move. The cursor of an undo goes to the block: `Undone::shown` has it. Build, run, commit.

## Task 3: What is under a block is folded

**Files:** create `src/documents/commands/fold_block.rs`, `tests/documents_folding.rs`. Modify `block.rs`, `document.rs` (`order`,
`in_sight`), `document_text.rs`, `add_block.rs`, `undo.rs`, `move_block.rs`, `kept_document.rs`, `json_document_store.rs` (format 5),
`tests/documents_kept.rs`.

**Produces:**

```rust
pub enum Fold { Open, Folded }                                                   // on `Block`, `BlockNow` and `KeptBlock`
pub struct FoldBlockRequest { pub document: DocumentName, pub block: BlockNumber, pub fold: Fold }
pub fn fold_block(&Documents, &FoldBlockRequest) -> Result<(), DocumentsRefusal>

DocumentsRefusal::NothingUnderIt { block: BlockNumber }
```

- [ ] A folded note is given without what is under it by `document_text` and by the list that is told, and has all of it again once
  shown, each in full. A fold inside a fold stays. No step of the history is made, and the store keeps it.
- [ ] `save_document` saves a block that is folded away, and `every_block` has it. An agent is told what is folded away above.
- [ ] Undo and redo under a folded block show it. An answer does not. A move into a folded block and a new block there do.
- [ ] A store of format 4 is read. Build, run, commit.

## Task 4: The depth is drawn

**Files:** modify `view/src/selections/{row_starts,row_of_text,text}.rs`, `view/src/layout.rs`, `role_header.rs`; create
`view/tests/depth.rs`.

**Produces:** `Room::further_in_by(self, inset: usize) -> Room`, `RowOfText::inset()`, `pub(crate) fn inset_of(depth, columns) -> usize`.

- [ ] A question at depth 1 in 40 columns: its header and each row begin at column 2, its lines break at 2 columns less, the
  cursor at its first byte is at column 2, and a click at column 0 is on that byte. A tab runs to the next stop of 4 of its text.
- [ ] `y` on such a line copies the text alone. A selection and a match are marked where they are drawn.
- [ ] A block whose parent goes is drawn at the depth that it has then. A folded one ends its header with `▸`. Build, run, commit.

## Task 5: The keys

**Files:** modify `src/protocol/messages.rs`, `commands/answer.rs`; `view/src/actions/{action,registry,run}.rs`, `exchange.rs`,
`view/noting.rs`, `view/from_core.rs`, `keys/vim.toml`, `README.md`; `tests/protocol_notes.rs`, `view/tests/notes.rs`.

**On the wire:** `move_block {document, block, to}` with `up`, `down`, `out`, `in`, answered with `block_moved`; `fold_block
{document, block, folded}`, answered with `block_folded`. A role has `folded`, left out where it is false.

**Actions:** `fold`, `move_block up|down|out|in`. In the notes `tab`, `alt-k`, `alt-j`, `alt-h` and `alt-l`.

- [ ] Each key, and `u` behind it. Two pressed at once. The cursor stays on its character, and a key pressed behind a move finds the
  new order. What is refused is said. `backspace` leaves an empty block with others under it.
- [ ] One window folds over the cursor of another: the cursor is on a block that is shown, and no key goes into other text.
- [ ] The keys by chance of `view/tests/notes.rs` have these too. Build, run core and view, commit.

## Task 6: The rules and the end

- [ ] `CLAUDE.md`, `.sorcerer/scry.toml`, `docs/architecture.md`, the spec's status. A move and a fold among 500 blocks in
  `benches/notes.rs`, held to the budget of a new block. (Planned was that of a key, 2 ms. Measured were 6 ms, as the list is
  written to the store before the reply.)

- [ ] All checks, the Windows lint, one review of the whole branch, and its findings.
