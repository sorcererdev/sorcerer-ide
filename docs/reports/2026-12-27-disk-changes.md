# Changes on disk: report, 2026-12-27

The core now takes in what other programs change on the disk, and an open window shows it. This says what the
maintainer must decide first, what was built, the calls made on the way, the known limits, and the hand run.
The design is [section 3 of this one](../superpowers/specs/2026-12-27-disk-keys-broken-files-design.md), and
the plan is part A of [this one](../superpowers/plans/2026-12-27-disk-keys-broken-files.md).

**Nobody has seen it in the real window yet.** It is known from tests, one of which changes a file under the
real program. All was run on macOS only.

## To decide first

1. **`notify` is taken:** settled by the maintainer on 2026-12-27. It is the crate that watches the folder. Its
   license is CC0-1.0, which gives up the rights of its authors as far as the law allows, and says in so many
   words that it grants no patents. CONTRIBUTING.md now names it. What it brings comes under MIT, Apache-2.0,
   ISC, Zlib and Unicode-3.0.
2. **Version 8 of it, not 9.** Version 9 asks for Rust 1.91, and the core promises 1.90. *Cost to change:*
   small, once the core may ask for more.
3. **The watcher as a hint is taken:** settled by the maintainer on 2026-12-27, as macOS can tell of a change
   minutes late while a build runs. Any sign of a change now has the core look at every file it holds, and so
   does a window that gets the focus. One call in it is new to the maintainer: for the focus there is a new
   message, `look_at_the_disk`. Reading the document again would have shown the change in that window alone.
4. **The hand run** is at the end. It is best done before the merge: what a checkout looks like in the window
   is not tested.
5. **A file seen half written costs more than was thought,** and nothing is built against it. It is the first of
   the limits under "What the window shows", and step 9 of the hand run shows it. *To decide:* accept it for
   this merge and solve it in part 4, or mend it before.

## What was built

| Part | Built |
|---|---|
| The watcher | The core that serves watches its folder with the system's own watcher. Whatever that tells is a hint that something may have changed, and names no file: also an error, a lost count, a folder alone, or work under `.git/`. Only changes under `target/` alone, and files only read, are no hint. |
| `workspace` | The port `DiskChanges`, which holds one hint; the command `take_in_from_disk`, which after a hint looks once at every held file, open or set aside, one for each call; the command `look_again`, which gives a hint; a file gone from the disk is announced as deleted by `disk` and set aside, and its return is one change by `disk`. |
| `documents`, `protocol` | Each block of a deleted file is told as `block_lost`, and follows the file's return as any other change. The request `look_at_the_disk` is answered at once, and what is found is pushed to every window. |
| `src/main.rs` | The one thread that passes changes on also has one held file looked at in each turn, so a key can go between two files of a checkout. |
| The view, the window | A block whose file is gone, `behind` or `unreadable` keeps its text and the cursor. It can be read and copied, and an edit in it is refused with the reason. A block whose file is back is shown again, with the cursor on its text. A window that gets the focus has the core look at the disk, and so has a block when it is first read as `behind`. |

What a change on the disk does to an open file has not changed. With nothing unsaved the disk's text is taken in,
as one change by `disk`. With unsaved edits the edits stay, the file is marked, and the person settles it.

[The architecture document](../architecture.md) says how the parts work together.

**Tests:** 1,880 pass and none fail, on macOS. Those of the watcher change real files in a folder of their own.
Since macOS can be late just after the start, most make their change again every tenth of a second
until it is told, for 60 seconds at most. No outcome rests on the tenth of a second: the change made again is
the same one, and a longer pause only makes a test slower. Two tests run on Linux only, and CI is their first
run: that a file which is only read gives no hint, and that one closed after it was open for writing does. That
a lost count and an error are hints is known from the code only, as no test can bring them about.

## Calls made on the way

*If wrong* says what a person would notice.

1. **A lost block keeps its text.** Decided by the maintainer on 2026-12-27. The window shows the last text it
   had of a file that is gone, and refuses edits in it. *If wrong:* a text that is on no disk is still on the
   screen, under a header that says `lost`. When the file is back, its return is one change from the text that
   went, and an undo reaches back past it. An undo asked for while nothing is at the path is refused, and what
   it would have undone can no longer be undone.
2. **Only the core that serves watches.** The command line, the bridge for agents and the window do not, though
   they build the same parts. *If wrong:* nothing; they would only watch for no use.
3. **A folder that cannot be watched is no reason to end.** The core says so once and goes on as it did before.
   *If wrong:* a person who does not read the terminal wonders why a checkout does not show.
4. **What happens under `target/` is no hint,** at the top of the repository only, and what happens under `.git/`
   is one. So a build causes no looks, and every git operation ends with one round. *If wrong:* a file under
   `target/` that is open in a window shows a change late, and a commit costs one to three rounds.
5. **There is no waiting to see whether more comes.** A file seen half written is taken in as it is, and again
   when the rest is there. *If wrong:* more than a flicker, and two changes by `disk` where one was made. A
   block of a part of the file can stay empty for good, a key typed in it lands elsewhere in the file, and an
   undo in that file is lost. "What the window shows", under the known limits, has it in full. Whether and how
   to mend it is for the maintainer to decide.
6. **Links are not followed.** What a link leads to inside the repository is watched where it is. *If wrong:*
   nothing, as a file is only ever open under its own path.

## What was measured

On one Mac, whose service for file events was busy all the time, also with nothing of ours running. So the times are
likely longer than usual, and a system that tells sooner could catch a file away more often.

**Is a block lost by a checkout?** The real program served repositories made for this, with 200 other files that
differ between the two branches. A connection watched a block of one file, which was changed there and back 216 times
in each row (36 times in each of six repositories at once). *Busy processor* is one endless loop for each of the 18
processors.

| How the file was changed | Load | `block_lost` pushed | Block ended `lost` | Not told in 20 s | Told after, half / nine in ten |
|---|---|---|---|---|---|
| `git checkout` | none | 0 | 0 | 0 | 0.4 to 1.6 s / 6 to 8 s |
| `git checkout` | busy processor | 0 | 0 | 1 | 0.5 s / 6 s |
| Removed and written anew | none | 0 | 0 | 0 | 1.4 s / 7 s |
| Removed and written anew | busy processor | 0 | 0 | 0 | 1.0 s / 2 to 3 s |
| Written beside and renamed | none | 0 | 0 | 0 | 1.3 s / 3 s |
| Written beside and renamed | busy processor | 0 | 0 | 0 | 1.0 s / 6 s |
| For comparison: removed, 0.1 s later written anew | none | 13 | 13 | 0 | 1.4 s / 6 s |
| `git checkout` | busy processor, and files made and removed without end | 0 | 0 | 214 | |

The comparison shows that the loss can happen and that the count finds it. None of its 13 lost blocks was `lost` any
more when the document was read again. The last row says nothing about lost blocks, as hardly any change was told.

**Are changes told while the disk is busy?** `notify` alone, without our code, on one file written each second:

| Meanwhile | Written | Never told | Told late |
|---|---|---|---|
| 8,000 small files made and removed in another folder, over and over | 40 | 39 | |
| `cargo build` of this repository's core from nothing, over and over | 40 | 12 | 16 of them after 10 s or more, the slowest after 82 s |
| Nothing, before and after those loads | 40 | 0 | up to 19 s |

In no case did the system say that it had lost something. A later look at the changes that were not told, on the
same Mac, found those that could be followed on their way still, minutes late, and none lost for good. After a
restart of that Mac, with the disk idle, all of 20 changes were told within 12 ms. So the times in this section
are those of an unwell machine under load.

**What does a look cost?** The core in release, on the real disk of one Mac, with files of 7 KB on average that
nobody had changed, each round 41 times:

| Files held | One look, half / nine in ten / longest | One round, half / longest |
|---|---|---|
| 50 | 30 / 43 / 105 µs | 1.6 / 1.8 ms |
| 500 | 64 / 79 / 208 µs | 32 / 34 ms |

Finding the file and reading it is 21 µs of that. The rest grows with the number of files held.

## Known limits

**When a change is seen late.** The core finds every change at its next look, and it looks after any sign of a
change anywhere in the folder, and when a window gets the focus. What is left:

- **On macOS the system can be minutes late while the disk is busy,** also with work in another folder, such as a
  build, and in the first seconds of a watch that starts just after such work. A window that keeps the focus
  shows the change when the system tells of anything. Going to another program and back shows it at once. The
  numbers are under "What was measured".
- **A watcher that lost count** says so on Linux, and at times on macOS, and that is a hint. On Windows it says
  nothing at all.
- **On Windows an error that the watcher does not know ends the watch without a word,** to the core or to the
  person. Only the focus of a window has the core look then. This is from the source of `notify`, not seen.
- **A file under `target/`** that is open is looked at like any other, but its own change is no hint.
- **On Linux each folder counts towards a limit of the system** (`fs.inotify.max_user_watches`), those under
  `target/` and `.git/` too. What changes in a folder made when the limit is reached is no hint. Nor are the
  first files put into a new folder at times; a git operation ends with a hint all the same.
- **On Linux one folder can keep the watch from starting:** one that may not be read, one that goes while the
  folders are gone through, as under `target/` during a build, or one over the limit. The core then says so
  once and has no watch until it is started again. Only the focus of a window has it look then.
- **A disk on a network** may tell nothing.

**What the window shows**

- **A file seen half written can leave a block empty for good.** Another program cuts the file to nothing, a look
  falls before it writes, and a later look finds the whole text. Those are two changes by `disk`. What follows,
  each seen in a trial:
  - A block of a part of the file, which today only `sorcerer-ide add` makes, stays `shown` and empty, though
    its lines are in the file. It stands where the file was cut: at line 1 when the look found nothing, and at
    line 15 when it found the first 500 bytes.
  - A key typed in that block goes into the file there: at byte 500, inside a word of a comment, twenty lines
    above the function that the block was of.
  - An undo of what was typed and saved in that file before is refused once, and then forgotten.

  A block of the whole file, which is what the window opens, has its text again, but the cursor goes to the top,
  and an undo of what was typed and saved there before is refused once and then forgotten, as above. The undo was
  seen in a trial. A key pressed in the empty moment leaves the file held as that one letter, unsaved, and marked
  as changed on the disk. That and the cursor are known from the code.

  It needs a program that pauses between cutting and writing, as `some-tool > src/a.rs` does when the tool takes
  a moment. With the real watcher on an idle Mac the file was taken in empty in 0 of 20 writes with a pause of
  0, 1 or 5 ms, and in 20 of 20 with one of 20 or 100 ms. `git checkout` and `cargo fmt` are not known to pause
  so long. Linux tells sooner, so a shorter pause may be enough there.
- **A folder of an open file that becomes a file, and bytes that are not text** are not told to the window. The
  look is refused, and the window goes on showing the old text as if it were the file's, until the document is
  read again. A folder put where an open file was is a file gone, and is told.
- **A file made through the core where one went,** or renamed to that path, is another file. The blocks of the
  one that went stay `lost` until the document is read again. Part 4 decides whether that is to be a return too.
- **A block of a part of a file can be `behind` for good** where another file was made through the core as above.
  The window then has the document read again every 250 ms, without end. That is older than this work. A change
  that nobody told of no longer leads to it: a block first read as `behind` has the core look once, and once
  more when it is read as `behind` again after it has followed another change.
- **A reading can see what no look sees.** The document is read while a file is away, or has another text for
  a moment, and the text that the core holds is back before the core looks. Nothing changed for the core then,
  so it tells of nothing. The block says `lost`, or shows the text of that moment, until its next change or the
  next reading. An edit in it is refused. In 150,000 random runs, each with a file that goes and comes back many
  times, 23 ended with such a `lost`, and 1 with such a text.
- **A block can say `shown` while its file is gone.** It needs a file that is back, is read, and goes again
  before the core has looked at its return. The core told of the loss before and tells of no second one. The
  text is then that of the last reading, and an edit in it is refused.
- **A folder at the path of a file stands in the way of an undo** in that file: it is refused each time, and
  what was typed before it in other files cannot be undone until the folder is gone. Nothing is lost.
- **A window that connects while a file is gone** shows no text of it until the file is back.

**What it costs**

- **A file that went is kept as it was,** until a file is made at its path through the core, or the core ends. It
  costs what the open file cost. A core started again has nothing kept.
- **Work in the folder outside `target/`** has every held file looked at, over and over for as long as it lasts: a
  build that writes elsewhere, a generator, a log. With 50 files held a round is under 2 ms, and with 500 it is
  32 ms, on one Mac. It would show with hundreds of files held, very large ones, or a disk on a network. A program
  that writes into the folder each time the core reads a file would keep it looking without end.
- **A key waits while a changed file is looked at.** The lock is not given out in turn, so it may wait for more
  than one, but the core does other work between two files.
- **On macOS the start can take a moment,** when many files were just made: 1 to 2 ms as a rule, and up to 3
  seconds was seen. `serving` is printed after it.

**Not run:** the tests on Linux and Windows; CI will show them. Before the watcher became a hint the code was
checked for both, without the C parts, and the core was built and its program tested with Rust 1.90. That was
not done again since.

## Hand run

**It needs this branch's core installed and serving.** In the repository's folder:

```sh
sorcerer-ide stop              # save or discard first what is unsaved
cargo install --path .
cargo install --path window
sorcerer-ide serve             # stays in this terminal
```

In a second terminal: `sorcerer-ide-window src/platform/adapters/fixed_clock.rs`. In a third, the commands below.
Begin with nothing unsaved and `git status` clean.

| | Do | Expect | Seen |
|---|---|---|---|
| 1 | `git checkout` of another branch, on which the open file is different | The new text shows by itself; the cursor stays on its text | |
| 2 | `git checkout` back | The first text shows again | |
| 3 | Type a letter, do not save, and do 1 again (git may refuse; then change the file with another editor) | The letter stays; `:w` is refused and says that the file changed on the disk | |
| 4 | With nothing unsaved, delete the open file (`rm`) | The block says `lost` and keeps its text; a key that types is refused, with the reason | |
| 5 | Put the file back (`git checkout -- src/platform/adapters/fixed_clock.rs`) | The block shows again by itself, with the cursor where it was, and can be typed in; `u` still takes back what was typed before 4 | |
| 6 | Have an agent change files and run `cargo build` meanwhile, and type in the window | No letter is slow or lost; the agent's changes show | |
| 7 | Do 1 again while the agent and the build go on, then go to another program and back to the window | As 1. The new text may come late by itself, and shows at once when the window gets the focus; the core's terminal says nothing | |
| 8 | Leave all alone for a minute and look at the core in Activity Monitor | It uses no processor time | |
| 9 | A file seen half written. With `git status` clean, find a function with `sorcerer-ide nodes src/kernel/hash.rs --kind function_item`, add it with `sorcerer-ide add src/kernel/hash.rs <its id>`, and run `(sleep 0.1; git show HEAD:src/kernel/hash.rs) > src/kernel/hash.rs` | The known limit: the added block is empty, at line 1, and stays so, though `git status` is clean and the function is in the file. Type nothing in it. A core stopped and started again no longer has the block | |
