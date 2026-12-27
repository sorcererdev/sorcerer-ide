# Changes on disk: report, 2026-12-27

The core now takes in what other programs change on the disk, and an open window shows it. This says what the
maintainer must decide first, what was built, the calls made on the way, the known limits, and the hand run.
The design is [section 3 of this one](../superpowers/specs/2026-12-27-disk-keys-broken-files-design.md), and
the plan is part A of [this one](../superpowers/plans/2026-12-27-disk-keys-broken-files.md).

**Nobody has seen it in the real window yet.** It is known from tests, one of which changes a file under the
real program. All was run on macOS only.

## To decide first

1. **Is `notify` taken?** It is the crate that watches the folder. Its licence is CC0-1.0, which gives up the
   rights of its authors as far as the law allows, and says in so many words that it grants no patents.
   CONTRIBUTING.md does not name it. It is on the list of the Zed editor, whose licences we take, and the plans
   of the kernel and of the thin path name it as fine. What it brings comes under MIT, Apache-2.0, ISC, Zlib
   and Unicode-3.0. *Recommended:* take it, and add CC0-1.0 to the list in CONTRIBUTING.md. *Cost to
   overrule:* one file, the adapter, written on each system's own interface.
2. **Version 8 of it, not 9.** Version 9 asks for Rust 1.91, and the core promises 1.90. *Cost to change:*
   small, once the core may ask for more.
3. **The hand run** is at the end. It is best done before the merge: what a checkout looks like in the window
   is not tested.

## What was built

| Part | Built |
|---|---|
| The watcher | The core that serves watches its folder with the system's own watcher. It queues the path of each file that changed, once, and does nothing else. |
| `workspace` | The port `DiskChanges`; the command `take_in_from_disk`, which looks at one open file; a file gone from the disk is announced as deleted by `disk`. |
| `documents`, `protocol` | Each block of a deleted file is told as `block_lost`. |
| `src/main.rs` | The one thread that passes changes on also has one changed file looked at in each turn, so a key can go between two files of a checkout. |
| The view | A block whose file is gone, `behind` or `unreadable` keeps its text and the cursor. It can be read and copied, and an edit in it is refused with the reason. |

What a change on the disk does to an open file has not changed. With nothing unsaved the disk's text is taken in,
as one change by `disk`. With unsaved edits the edits stay, the file is marked, and the person settles it.

[The architecture document](../architecture.md) says how the parts work together.

**Tests:** 1,813 pass and none fail, on macOS. Those of the watcher change real files in a folder of their own
and wait to be told, with a limit of 30 seconds. One runs on Linux only: that a file which is only read is not
told of.

## Calls made on the way

*If wrong* says what a person would notice.

1. **A lost block keeps its text.** Decided by the maintainer on 2026-12-27. The window shows the last text it
   had of a file that is gone, and refuses edits in it. *If wrong:* a text that is on no disk is still on the
   screen, under a header that says `lost`.
2. **Only the core that serves watches.** The command line, the bridge for agents and the window do not, though
   they build the same parts. *If wrong:* nothing; they would only watch for no use.
3. **A folder that cannot be watched is no reason to end.** The core says so once and goes on as it did before.
   *If wrong:* a person who does not read the terminal wonders why a checkout does not show.
4. **`.git/` and `target/` are left out,** `target/` only at the top of the repository. *If wrong:* a file under
   `target/` that is open in a window shows a change late.
5. **There is no waiting to see whether more comes.** A file seen half written is taken in, and again when the
   rest is there. *If wrong:* a block that flickers, and two changes by `disk` where one was made.
6. **Links are not followed.** What a link leads to inside the repository is watched where it is. *If wrong:*
   nothing, as a file is only ever open under its own path.

## Known limits

**What the watcher does not tell.** In each of these the file is found changed when something next names it, as
all files were before.

- **A folder renamed or removed whole** may be told as the folder only, and not as the files in it.
- **A watcher that lost count** says that everything is to be looked at. That is dropped.
- **On Linux each folder counts towards a limit of the system** (`fs.inotify.max_user_watches`), those under
  `target/` too. Over the limit at the start, the core says that it cannot watch; a folder made later is
  missed without a word. The first files put into a new folder can be missed as well.
- **A disk on a network** may tell nothing.

**What the window shows**

- **A folder put where an open file was, a folder of an open file that becomes a file, and bytes that are not
  text** are not told to the window. The look is refused, and the window goes on showing the old text as if it
  were the file's, until the document is read again.
- **A lost block whose file returns stays `lost`** until the document is read again. Part 4 decides what it
  should do.
- **A block of a part of a file can be `behind` for good.** The window then has the document read again every
  250 ms, without end. That is older than this work, but likelier now.

**What it costs**

- **A repository that builds elsewhere than in `target/`** has those paths queued. Each costs one look in a set,
  and one in the open files under the lock.
- **A key waits while a changed file is looked at.** The lock is not given out in turn, so it may wait for more
  than one, but the core does other work between two files.
- **On macOS the start can take a moment,** when many files were just made: 1 to 2 ms as a rule, and up to 3
  seconds was seen. `serving` is printed after it. With some twenty cores started at once, by the tests, what
  the system tells was held back for up to 15 seconds.

**Not run:** the tests on Linux and Windows; CI will show them. The code was checked for both, without the C
parts, and the core was built and its program tested with Rust 1.90.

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
| 5 | Put the file back (`git checkout -- src/platform/adapters/fixed_clock.rs`), then close the window and open it again | It may say `lost` until it is opened again; then it is as before | |
| 6 | Have an agent change files and run `cargo build` meanwhile, and type in the window | No letter is slow or lost; the agent's changes show | |
| 7 | Do 1 again while the agent and the build go on | As 1; the core's terminal says nothing | |
| 8 | Leave all alone for a minute and look at the core in Activity Monitor | It uses no processor time | |
