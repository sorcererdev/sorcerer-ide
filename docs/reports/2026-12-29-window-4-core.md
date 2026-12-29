# Window, part 4, the core's half: report, 2026-12-29

A block of a document is now one node of a file. The core finds it again after a change by anyone, and after a
restart. This says what was built, what differs from the plan and the design, the numbers, what the maintainer
should know or decide, what the window's half has to settle, and the known limits. The design is
[here](../superpowers/specs/2026-12-28-window-4-pieces-design.md), and the plan is
[here](../superpowers/plans/2026-12-28-window-4-core.md).

**Nothing new can be seen at the window yet, and nobody has run this by hand.** The hand run waits for the
window's half. Until that is merged, do not install the core or the window from `main`: the window does not yet
carry the cursor of a person into a block that was divided off. All was run on macOS only.

## What was built

| Part | Built |
|---|---|
| A block is a node | It shows the whole lines of one node, with its lead. A second function typed below `now` becomes a block of its own, and `u` takes that block away again. |
| Finding again | After each change that leaves a file parsed, and once typed text is parsed, the core finds the nodes of the file's blocks: where the edges were kept exactly it only divides, else it looks by hash, then by kind and first line. |
| Three states | `shown`, `lost` and `unreadable`. `behind` is gone. A file seen half written loses its blocks for a moment, and they come back by themselves. |
| A file that is gone | One shape, whoever took it away: held as it was, and its return is the next change. |
| The list of blocks | `remove_block`, `files` and `nodes_to_add`, on the socket too, and the push `blocks_changed`. On the command line, `sorcerer-ide remove`. |
| Kept between runs | The documents are in `sorcerer-ide/documents.json` in the Git folder, with no text of a file but the first line of each node. |
| Told in one order | What the documents tell waits in one line, so a window gets the changes in the order they were made. |

[The architecture document](../architecture.md) says how it works.

## The numbers

**Tests:** 2,205 pass and none fail: 1,346 in the core, 778 in the view, 81 in the window.

**Random runs.** One test makes up to 31 steps for each of 256 cases: a person types, undoes and redoes, an
agent replaces and inserts nodes, the disk is rewritten, blocks are added and removed. It checks:

- after every step, that no two shown blocks share a byte;
- after every step, that a copy which applies the pushes in order has the document's blocks in its order, and that
  each block with the same changes is the same. A key can take a block further than was told yet. Once all is
  followed, the whole copy is the document;
- after every step that leaves the file parsed, followed and with nothing typed that waits to be settled, that each
  block holds one node, beside comments, attributes and blanks, and has its label.

The last check passes over four kinds of block, which cannot be divided or named so: one that begins or ends inside
a line, one with a line that two nodes share, one that holds a part of a node that reaches out of it, and one with no
node in it, as when only the comma of a field is left. Of the third kind it still checks that it holds one whole node
at most.

The stricter checks found one fault, once in 150,000 cases: a doc comment that got its line end from a block that
went kept its old label. That is mended and has a test, and a run of 200,000 cases then found nothing. Six rules of
the code were broken on purpose, one at a time, for an earlier form of the test, and two for this one: a block that
is not divided, and one that keeps its old label. The test failed for each. The plan names
`tests/documents_typing.rs` for this. It is in `tests/documents_finding.rs`, whose test had most of these steps
already.

**Time.** Ten blocks of functions in one file, on an Apple M5 Pro in release, 2026-12-28. Three to four runs, each
of 2,000 keys and 200 findings. Where two numbers have a dash between them, they are the lowest and the highest
of the runs.

| | `kept.rs`, 1,238 lines, p50 / p99 | A file of 5,000 lines, p50 / p99 |
|---|---|---|
| Marking the nodes, with no lock held | 3.6–3.8 / 3.7–3.9 ms | 13.3–13.6 / 13.8–14.0 ms |
| Longest wait for the documents' lock, finding after a letter | 0.05–0.06 / 0.06–0.11 ms | 0.07–0.08 / 0.09–0.17 ms |
| The same, after a whole function was typed or taken back | 0.07–0.18 / 0.08–0.19 ms | 0.20–0.25 / 0.23–0.27 ms |
| A key over the socket while findings go on | 0.24 / 0.32–0.33 ms | 0.35–0.36 / 1.5–2.0 ms |
| The same key on `main` | 0.30–0.31 / 0.42–0.44 ms | 0.35–0.36 / 1.6–1.8 ms |

- **A finding holds the documents' lock for 0.25 ms at most at p50.** The plan's line was 1 ms.
- **A key is not clearly slower.** In 5,000 lines the p99 was 0.15 to 0.3 ms higher than on `main` in three of
  four runs, and within the spread in the fourth. The 1.5 ms and more is the wait for the parse of what was typed
  to be recorded, which is there on `main` too.
- **Why a key in `kept.rs` is faster than on `main` is not known.** A guess: the findings keep the processor awake.
- **Writing the store takes about 4 ms,** nearly all of it waiting for the disk, on the thread that made the
  change. That is never a key, and what is typed in a body is written at its save alone. The push of a typed letter
  waits for a write only when the next change comes within those 4 ms. The pushes of a finding that divides or
  labels a block wait for it every time, and so do the replies to `add_block` and `remove_block`.
- **Starting** with 100 blocks in 100 files of 4,000 lines takes 0.96 s.

To run it again: `SORCERER_BENCH_MORE=1 cargo bench -p sorcerer-ide --bench type_in_blocks`, about two minutes.

## What differs from the design

The first eight are in the plan, with the reason for each.

1. The store also keeps each node's rank among those like it, and the document's next block number.
2. A block that a finding loses is told as `block_lost`.
3. A file that is no longer UTF-8 is announced (`FileUnreadable`).
4. The last block of a file with unsaved edits cannot be removed, also when it is `lost`.
5. A guessed edit whose bytes lie inside a block is inside it, also at its very edge.
6. A node counts as inside a block by its own lines, without its lead.
7. Other faults of the disk no longer make a block `unreadable`.
8. The refusal `block_behind` is gone too.

## Decided while building

The maintainer decided the first. The others were decided by those who built and reviewed it, and are open to
overrule. The design is marked where one changes a rule.

1. **A comment that leads nothing stays in the block above,** also with a blank line below it. The plan lists as a
   known limit that it becomes a block of its own. That limit is gone.
2. **A block with nothing but blanks that borders another goes, and its bytes go to that one,** the one above
   first. After `later` was typed and undone, its block still held a line end that was `now`'s.
3. **What a person types in a block makes its edges count as kept,** also after a guess. Else what they typed
   could drop out of the document. Its cost is among the known limits.
4. **A key that went through a guess stays in the block it named, or is refused** as `text_changed`. Nobody knows
   whether the bytes a guess put there are the ones meant. It is made only when its whole line was kept, and for a
   range the lines of all its bytes.
5. **Two nodes that share a line keep a block whole,** since a block is whole lines.
6. **A finding is in two parts:** the nodes are marked before the documents' lock is taken, and looked up under
   it. In one part a key waited 4 to 14 ms.
7. **One core keeps the documents of a repository,** by a lock it holds as long as it runs. A second one serves,
   but neither reads nor writes the store, and says so. Else each would write over the other's list.
8. **"The last block of a file" is judged in each document,** not over all of them.
9. **`files` does not list** an ignored file that was added to Git by force, nor one gone from the disk with
   unsaved edits.
10. **Removing a block forgets every undo and redo that touches its file,** also while another block of the file
    stays. Else `u` could change text that nobody sees. The cost: what was typed in the file's other blocks cannot
    be undone either, and a group that also typed in another file is gone for that one too. This is decided for now,
    and the maintainer may overrule it.
11. **A store of a later format is left alone.** A newer core wrote it. The older one keeps nothing in that run, and
    says so. An unreadable store is set aside under a free name, so none is replaced.
12. **Letters typed in a body are written to the store once they are saved,** since the next core has the saved text
    only. A changed list or label is written at once. The documents are also kept after each look at the disk, as
    another program may have written the very text that is held, which no event says.
13. **A block that holds only a comment takes that comment's mark,** and is found by it.
14. **An inner attribute divides nothing,** as `#![allow(dead_code)]`. It stays in the block above, as a comment does.

## For the maintainer to decide or know

- **Should a second core on one repository be refused outright?** Now it serves without the store.
- **The departures and the decisions above** can each be overruled.
- **`Rank` is not among the names that the domain of `documents` uses,** though the plan lists it. Only the
  store's adapter names it, so the four lists of names leave it out.
- **What `spellbook check` cannot see** of the new rules is noted in `.sorcerer/spellbook/rules.toml`: which lock
  is taken first, that marking comes before the lock, and that only the core that serves uses the store. Scry has
  a rule for them, `a-block-is-a-node-and-is-kept`.

## For the window's half

- **`blocks_changed` has no number, and a reading can overtake it.** A window that reads the document while pushes
  of an added or removed block wait in line gets the newer list first and the older pushes after. A copy that
  applied those as they came failed in a random run: a push named a block that the reading no longer had. A copy
  that passed over what it did not know was right again once the line was empty, in 100,000 cases. The plan has to
  settle this, with a number for the list, or by such a rule. Since the window's half it has a number, `list`.
- **`order` is to be applied:** the push has the numbers of all blocks, and in full only those that changed. Now
  the view reads the whole document again.
- **The cursor through a division:** a person typing `later` below `now` has to go on in the new block.
- **The view's code for `behind` goes.** The core never sends it now.
- **A client that leaves `finding` out** of an edit is taken to have measured before the first finding. The view
  has to send the number of what it shows, and keep it the same while a row of keys is under way.
- **The hand run of the design** (its section 7) is due at the end.

## Known limits

**A block that is not found, or shows less or more than expected**

- A node whose first line and body both changed in one guessed edit is `lost` until it is removed and added again.
- Blank lines, and comments that lead nothing, are no longer shown after a guess or a restart. They are in the file.
- A block does not follow its file through a rename; it is `lost`.
- A guess over exactly a block's bytes counts as reaching over its edges, so a second function that an agent writes
  there is not in the document.
- A line end that a person moved to the block below stays there. Two whole functions on the opening line of a
  `mod m {` that goes on below stay in one block.
- A function typed on the line of the `impl`'s bracket leaves its block with the old label, until its line end is
  typed.
- An emptied block goes lost when an agent rewrites the `impl` around it, unless a node like the one it had is
  there again.
- When a person moves a bracket from one block to another, so that one node reaches over both, each block keeps
  its part. The first then holds the head of a function and not all of it.
- When an agent replaces a function between an undo and its parse, an edge at column 0 can fall on the wrong side.
- A loss that is followed late can take text just typed out of the document. The file has it. It was so before.
- Between a guess and the next finding, a line that the comparison kept by chance can be another function's, as lines
  such as `}` are alike. Say the disk makes `fn a() {}` of `a` and puts `fn k() { qqq }` below it. A key at the start
  of `a`'s last line, before the core has looked, can land before the bracket of `k`.
- A key can bring functions into the document that nobody added. Say `fn a` is a block, and a checkout moves its two
  statements into a new `fn c`. A key on one of them, sent before the core has looked, takes the checkout in and
  makes the block's edges count as kept. It lands on that statement, in `fn c`, and the finding makes a block of every
  function between the first and the last line that the comparison kept. They go into the store too. Without the
  key the block is `fn a` alone. No text is lost, and `remove` takes the blocks out. The window asks for a look when
  it gets the focus, which most often comes before the key.

**Keys, undo and the list**

- A key in a file that was seen gone and is back is refused until the core has looked at the file.
- A key measured before a text was put where two blocks meet, and whose range covers that place, is refused as
  `text_changed`.
- Adding a block right after a change on the disk can be refused as an overlap. Try again.
- The undo groups forgotten with a removed block do not come back when it is added again.
- A key on a line that an agent or the disk changed anywhere is refused as `text_changed`, also when it would have
  been right.
- The window reads the document again at each `blocks_changed`, and the cursor keeps its byte, until its half is
  built.

**The store**

- A core that is killed within 2 to 50 ms of a save forgets a block just divided off. The text is in the file.
- A stop right after a save can leave the old hash of a body in the store, as the save is still to be followed. The
  next core then finds the block by its label, which can be the wrong one of two alike. In a small file it did not
  happen in 30 tries with the program. In a file of 4,000 functions it happened in all 30.
- A core started in the instant another ends can find the store locked. It then keeps nothing, and says so. It did
  not happen in 80 restarts.
- With a Git folder that cannot be written nothing is kept, and the core says so.
- After a newer core wrote the store in a later format, an older one keeps nothing. It leaves the store as it is.
- The store was not tried on Windows or Linux.
