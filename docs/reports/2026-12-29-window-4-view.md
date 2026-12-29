# Window, part 4, the window's half: report, 2026-12-29

The window now adds blocks from a list, takes one out with a key, and takes what the core tells of the list of
blocks without reading the document again. A person can go on typing while the core divides, joins, loses and
finds blocks under the cursor. This says what was built, the numbers, what differs from the plan, what was decided,
the known limits, and the run to make by hand. The design is
[here](../superpowers/specs/2026-12-28-window-4-pieces-design.md), the plan
[here](../superpowers/plans/2026-12-29-window-4-view.md), and the core's half has
[its own report](2026-12-29-window-4-core.md). [The architecture document](../architecture.md) says how it works.

**Nobody has run this by hand.** The rows of [the hand run](#the-hand-run) were driven through the view against a
real core, on a copy of this repository, with no window drawn. So the painting, a real keyboard and an input method
in this window have not been seen. All was run on macOS only.

## What was built

| Part | Built |
|---|---|
| The list has a number | Each `blocks_changed` and `block_lost` of a document has the next number, so a window knows which it has. |
| The list is taken | The view takes a pushed list into its copy. It reads the document only where a push is missing. |
| Places stay | The cursor, selections, clicks in line and what waits to be pasted or indented stay on their line of their file, in whichever block has it. |
| A key in flight | A letter typed while its block is divided goes into the new block, in order. |
| Adding | `space a` opens the files, then the nodes of one. Letters narrow the rows, and the node chosen is added at the top. |
| Taking out | `space x` takes out the block under the cursor. |
| A window started on a file | Where a block of the file is there, the cursor goes to it. The file is optional. |
| What is shown of a block | The header of a `lost` or `unreadable` block also has its kind and first line. The view knows no `behind`. |
| Painting | The list is painted above the status row. |

## The numbers

**Tests:** 2,356 pass and none fail: 1,354 in the core, 916 in the view, 86 in the window.

**Random runs.** `view/tests/random_keys.rs` types through divisions with 20 fixed seeds and compares the saved
file with the same keys typed one by one. It compares no cursor and has no `v`.

**Time.** With 20,000 files in the list, in a release build, a typed letter takes 2.4 ms to narrow them,
`ctrl-n` 4 µs and a turn of the wheel 1 µs.

## What differs from the plan

The plan's own calls, where the design was silent, all stand. The maintainer may overrule each.

1. The number counts `blocks_changed` and `block_lost` together, from 1 at each start of the core.
2. After the window adds or removes a block it reads the document once.
3. A block given in full with an older text gives its label only.
4. A place is carried by its file, line and column.
5. The list is the prompt with rows under it. There is no action `accept`, and `cancel` leaves the list open.
6. Narrowing has four ranks: one stretch in the same case, one stretch in any case, in order in the same case, in
   order in any case. In a rank the shorter row is first.
7. At most 10 rows of the list are shown, and the key list is not shown with it.
8. A node that is in the way is shown, marked `(in the document)`, and cannot be chosen.
9. A refusal closes the list and is said on the status row.
10. Going back from the nodes to the files brings back what was typed for the files.
11. The cursor goes to the first byte of an added block, which is the first line of its doc comment where it has one.
12. A window started on a file moves the cursor to it only when it first opens, not when it connects again.
13. A lost or unreadable block's header has its label.
14. All of the view's code for `behind` is gone.
15. A reply to typing that is counted after a finding the window has not heard of is kept until the list comes.
16. The built-in keys are `space a` and `space x` outside typing, and `ctrl-n`, `ctrl-p` and the arrows in the list.

What the building did otherwise:

- **A kept reply is not followed by a reading** (call 15). The list is on its way. Should it not come, the document
  is read after a quarter of a second.
- **After `u` and then `ctrl-r` the cursor is on the line where `o` was pressed,** not on the new line. That is the
  rule of the edits' design for any redo. `j` reaches the new block.
- **The reading of the opening is one more step of the opening,** so keys pressed meanwhile wait for it.
- **`space x` is listed after `w`** in the built-in mapping, so that `w` stays among the keys that the key list shows
  first.
- **A window started on a file shows its block at the top of the window,** not only somewhere in it.

## Decided while building

- A pushed list with no number, as from an older core, has the document read again.
- A pushed change to a block that the window does not have, or has as `lost` or `unreadable`, is passed over.
- Change numbers of two texts are compared only while the window's text is up to date. Else the document is read, as
  the core may have been started anew.
- A paste from the clipboard over a selection whose text may have changed meanwhile is given up. Paste again.
- **Where the cursor's own line and block go,** the keys that wait still run, so that `escape` leaves typing, but
  their edits are let go and the status row says so. A begun `j` is let go too. Text in the wrong place is worse than a
  lost key. An operator that waits gives up then. An emptied block is the exception: what waits goes on to the next
  line where that is of the same file and no edit of the window waits for its answer.
- Keys typed for a block that is being added go into it or nowhere. Keys behind a refusal edit nothing.
- The list closes when the connection closes. Going back chooses the first file.
- The rows of the list are narrowed once for each change of the line or the rows, and kept.
- A person's mapping that begins with `parent = "vim"` has the new keys. One with no parent has only what it binds,
  as before. `list` is now a context of the editor, so a mapping that declares one of that name is set aside. A later
  layer that binds `space` alone hides `space a` and `space x`.

## Known limits

**A file that is broken as the disk gives it**

- A file that does not parse when the core reads it, as after a merge that left conflict markers, or saved broken
  before a restart, has its blocks `lost`. The window says of an edit in one
  `no text for this block is found in src/a.rs now: mend the file, or take the block out`. The whole file cannot be
  added beside a lost block. The way out: `space x` on each lost block of the file, then `space a` and the whole
  file. Mend it and save, take that block out and add the nodes again. Or mend the file in another program, and the
  blocks are found.

**A core that dies with unsaved edits**

- The edits are lost, as the core alone holds them until they are saved. The window shows what is on the disk once
  another core serves, and says `the core was started again: unsaved edits in src/a.rs are lost`, or `in 2 files`,
  until the next key. A block that was never on the disk is `lost` and keeps its last text, to copy from.
  `sorcerer-ide stop` refuses while anything is unsaved, so only a crash, a kill, a reboot or `stop --discard` leads
  here.
- The window tells a new core by its counts, which begin anew. Where somebody has changed the same file as often
  before the window connects again, it can say nothing.

**The cursor and typing, in a moment of some milliseconds**

- `u`, `ctrl-r` and a key all at once can type one line too high. It showed in 1 of 900 random runs.
- A key pressed at once after `d d` emptied a block, before the core takes the block out (0.3 ms in a small file,
  39 ms in one of 10,000 lines), acts on the empty block. `d d p` then puts the line back in the wrong place, and
  `d d x` or a second `d d` does nothing. `u` undoes it.
- Where a push of a division was missed and the text is newer too, the cursor goes to the end of the upper block.
- Where an agent changes the file between a key and the division, the cursor and a click can keep their byte and not
  their line.
- With an older core, a lost block can stay `lost` until the next reading.
- Keys pressed late in an opening, after a core was started anew without the window's blocks, are typed at the top of
  the file.

**Keys and blocks**

- `backspace` held down stops at the start of a block that was divided off, until the core has joined it to the one
  above.
- `d i`, the block goes, then `w`: nothing is deleted, but the word is selected in the other block.
- Where somebody else empties a block and then removes it, a waiting operator goes on to the next line of the same
  file.
- Keys behind a click are let go too when the block they were typed for goes.
- **A lost block can show an empty line.** The view keeps the last text it showed. Where a file is rewritten, as by
  `git stash`, the core first follows the block to nothing and then tells that it is lost. The block comes back with
  its text.
- A block that was lost before the window first saw it has no line, so `space x` cannot take it out.
  `sorcerer-ide document` gives its number and `sorcerer-ide remove <number>` takes it out.
- Where somebody else also takes out the block that took the place of one's own, before the window has read the
  document after `space x`, keys pressed behind that `space x` are typed in the third block.
- Removing a block forgets the undo of what was typed in its file, and `u` then says that there is nothing to undo.
  This is decided in the core's half for now, and the maintainer may overrule it.

**The list**

- The list has the files as they were when it was opened.
- A marked row says that it is in the document, not in which block, and choosing it does not go there.
- A long row is cut at the window's edge, and can lose `(in the document)`. Its colour still says it.
- One reading of the document for each block that this window adds or removes.

Everything else in the core's report stands, but for what it says of the window not yet built.

## The hand run

**It changes a real file and puts it back:** `src/platform/adapters/fixed_clock.rs` gets a function, which rows 5 to
12 type, save, stash and take out again. `tests/clock.rs` gets one change that is never saved. **`git status` should
be clean before it,** as row 9 stashes all that is uncommitted.

The core that serves may be an older build. It has to be stopped and both programs installed anew.

With `j k` in your own [mapping file](../../CONTRIBUTING.md#keys-and-recording-the-neovim-files), `j k` does in row 5
what `escape` does. Row 11 says what it does in the list.

| # | Do | See |
|---|---|---|
| 1 | `sorcerer-ide stop` if a core runs (save first if it says so). `cargo install --path .` and `cargo install --path window`. In one terminal `sorcerer-ide serve`; reconnect an agent's tools with `/mcp`. In a second, `sorcerer-ide-window` | A window with `main  no blocks` on the status row. If `main` has blocks already, take them out with `space x` |
| 2 | `space a`, type `adapters/fixed`, `enter`, type `fn now`, `enter` | The rows narrow at each letter. Then `main  1 block`, the header `src/platform/adapters/fixed_clock.rs  lines 35-37`, the cursor on its first line. (`fixed` alone would choose `tests/support/fixed_clock.rs`) |
| 3 | `space a`, `adapters/fixed`, `enter`, `fn at`, `enter`. Then `space a`, `tests/clock`, `enter`, type `fn ` (with the space), `ctrl-n`, `enter` | `main  3 blocks`, the newest at the top: `tests/clock.rs  lines 15-22`, then `lines 28-31` and `lines 35-37` of `fixed_clock.rs` |
| 4 | `space a`, `adapters/fixed`, `enter`, type `fn `. Then `ctrl-p`, then `escape` twice | The rows of `fn now`, `pub fn at` and `self.time` end with `(in the document)`, the chosen row is `field_declaration  time: SystemTime`, and `ctrl-p` leaves it there. The first `escape` shows the files, with `adapters/fixed` typed. The second closes the list |
| 5 | `G`, which goes to the last line of `now`. `o`, type `fn later(&self) {}`, `escape` | `main  4 blocks`, and a header `lines 38-38  unsaved` above the new line. The other blocks of the file say `unsaved` too. The cursor does not jump, and every letter is in order |
| 6 | `u`, then `ctrl-r`, then `j` | After `u`, `main  3 blocks` and the cursor on the `}` of line 37. After `ctrl-r`, `main  4 blocks` and the cursor still on line 37. `j` puts it on the new line |
| 7 | `:w`, `enter` | `src/platform/adapters/fixed_clock.rs saved`, and no header says `unsaved` |
| 8 | In another terminal `sorcerer-ide stop`, then in the first `sorcerer-ide serve` | `the core is not answering; trying again`. Then the same four blocks, and the `saved` line again |
| 9 | In the other terminal `git stash`, wait for the window, then `git stash pop` | The header of line 38 ends with `lost  function_item fn later(&self) {}`, over an empty line. An edit tried there is refused with `no text for this block is found in src/platform/adapters/fixed_clock.rs now: mend the file, or take the block out`. After the pop it is a shown block again, with its text |
| 10 | `g g`, `x`, `space x`. Then `u`, `space x` | `x` takes a letter out of the test, and its header says `unsaved`. Then `tests/clock.rs has unsaved edits, and this is its last block: save it first.` After `u` and `space x`, `main  3 blocks`, the cursor on the first line of the block of `at` |
| 11 | `space a`, `j`, `k`, then `escape` | The line reads `jk` and no row fits. With a `j k` layer for `prompt == open` in your mapping file, the list closes at the `k` instead. A layer for typing alone changes nothing here. The `j` is never lost |
| 12 | `G`, which goes to the line of `later`. `d d`, `:w`, `enter` | `main  2 blocks`, then `src/platform/adapters/fixed_clock.rs saved`. `git status` names no file |

The tests that hold these rows: rows 2 to 4 and 10 in `view/tests/choosing.rs`, rows 5 and 6 in
`view/tests/list_changes.rs`, row 8 in `view/tests/connecting_again.rs` and row 11 in `view/tests/begun_keys.rs`.
Rows 7, 9 and 12 were seen in the run against a real core. The restart of row 8 was too.
