# Architecture

This is how the Sorcerer IDE is put together, for someone opening the code for the first time. It
says what is agreed, what is built, and what is still open. The workspace has three crates: the
core, the view and the window. Built so far in the core are the kernel, `workspace`, `agents`,
`documents` (blocks that are nodes of files, typing in them, undo, redo and saving, kept between two runs),
`protocol` and `tool_server`, the `cli` queries and the program that joins them; the view and the window
show files in color, change their text, and show the changes of others as they are made. The rest is
planned, and the sections on boundaries say so where it matters.

## The idea in one paragraph

The core holds the code you are working on, the edits made to it, its history and the agent
sessions working on it. Windows, the command line and agents all reach it the same way: by
calling a **command** (which changes something) or a **query** (which only reads). Inside, the
code is split by **feature**, so the path of a file says what it is for. Each feature keeps its
logic apart from the outside world: it states what it needs as **ports** (traits), and
**adapters** implement them. The core's `main.rs` builds the adapters and hands them in. A pure
**kernel** underneath holds the vocabulary every feature speaks: text, the syntax tree, node ids
and edits.

## The layout

```
src/                 the core (the root crate, `sorcerer-ide`)
  main.rs            the program: reads the command line, builds the adapters, injects them,
                     serves, sends one request and prints the reply, or connects an agent (`tools`)
  lib.rs             module declarations only, so tests/ can reach the features
  kernel/            pure types and functions: no I/O, no ports, no clock, no randomness
  platform/          project-wide ports (the clock, the core's sockets) with their adapters; later
                     the database and Git
  cli/               the command line as two pure queries; no ports and no adapters
  <feature>/
    mod.rs           declarations only
    main.rs          builds this feature, with real adapters or in memory
    commands/        the only code that changes state
    queries/         change nothing
    internals/       private to the feature
      domain/        the feature's own types and pure functions
      ports/         traits for what the feature needs from outside
      adapters/      the implementations of those traits, real and in memory
tests/               service-level tests
benches/             the time budgets of the kernel and of a key
view/                `sorcerer-ide-view`: what to show, as plain values (no toolkit)
  src/link/          the one place the view does I/O: the core's socket, the clock
  tests/             the view's tests, with no window
window/              `sorcerer-ide-window`: the toolkit (GPUI), one element that paints a frame
  tests/             the window's tests, on macOS only
```

The workspace has three crates. The core is the root crate, with a module per feature;
`src/lib.rs` exists so that the tests in `tests/` can reach every feature, and `src/main.rs` is
the program. `view/` and `window/` are crates of their own, which rest on the core and which the
core never names (see "The view and the window"). The two new crates declare
`rust-version = "1.100"`; the core keeps 1.90.

`cli/` is not a feature: it has no state, no commands and no ports. Its `queries/` turn the
arguments into a request (`request_of_arguments`) and a reply into text (`reply_text`), and do no
I/O; `src/main.rs` reads the arguments and standard input and prints.

A feature's `main.rs` is an ordinary module. It is named `main.rs` on purpose: in every folder,
`main.rs` is where things are built and joined, and it is the only file that names an adapter.

## The layers inside a feature

```
                 main.rs
              builds | injects
                     v
         commands/  ----->  queries/
              \               /
               \  call, use  /
                v           v
    +------------- internals/ (private) --------------+
    |   ports/  <---- implement ----  adapters/       |
    |     |                              |            |
    |     | speak in                     | use        |
    |     v                              v            |
    |   domain/                       platform        |
    +------------------|------------------------------+
                       v
                     kernel
```

An arrow means "depends on". Every arrow ends at `domain/`, the kernel or `platform`, and nothing
depends on `adapters/` except `main.rs`, so there is no cycle to make.

- **`domain/`** uses the kernel and the standard library, and the vocabulary a lower feature
  re-exports, and nothing else. (`agents`' domain names `workspace`'s `SessionNumber`, the number
  of a session, which `workspace` records as an author and so must own; `documents`' domain names
  `workspace`'s `Author`, `ChangeMade`, `ChangeNumber`, `EdgesKept`, `FilePath`, `FileText`, `LastChange`,
  `NodeFound`, `NodeMark`, `NodeSought`, `Refusal`, `TextEdit`, `TimeOfTheVersion` and `WholeLines`, since a
  block is a node of one of its files, follows its changes and is found again in it, and `agents`' `ConversationId`, as a
  question that is done says in which one it was answered; `definitions`' names its `FileMark`,
  `FilePath`, `ListedDefinition`, `Refusal` and `TextAndDefinitions`, since its list is made of them; `review`'s names its
  `Author`, `ChangeMade`, `ChangeNumber`, `Definition`, `FilePath`, `KEPT_CHANGES`, `LastChange` and `SessionNumber`,
  since its hunks follow the same changes and are listed by definition, and `documents`' `DocumentsRefusal`, as a reject
  may be refused there; `tasks`' names `agents`' `ConversationId`, `NotStarted`, `ProgramEnd`, `StopHow`, `ToolCalled` and
  `WhyFailed`, since a task is what a program of theirs works on, `documents`' `DocumentsRefusal` and `PlaceInFile`, the
  place that it was given at, and `workspace`'s `SessionNumber` and `short_id`; `notes`' names the blocks and the roles of
  `documents`, and `agents`' `ConversationId`, since the order of the blocks says from which one a question goes on;
  `history`'s names `workspace`'s `Author`,
  `ChangeNumber`, `Event`, `FilePath`, `LastChange` and `SessionNumber`, since it folds the events into changes, its
  `Refusal` and `documents`' `DocumentsRefusal`, as a place that is asked about may be refused there, and
  `agents`' `WhoItIs`, the agent that made one. `spellbook check` does not see this
  exception.) Its functions
  take values and return values, so it is tested without doubles.

- **`ports/`** are traits that speak only in domain and kernel types. A port is named for what
  the feature needs (`DocumentStore`), not for the technology behind it (`SqliteDocuments`).
  Every port is `Send + Sync`, since the core shares it across threads.
- **`commands/` and `queries/`** use the domain and the ports, plus the commands and queries of
  the features beneath this one. They never name an adapter.
- **`adapters/`** implement the ports. They are the only code that touches the disk, the
  database, Git, the clock, a process or anything else outside the process. Each port has a real
  adapter and an in-memory double.
- **`main.rs`** builds the feature. `real()` fills each port with its real adapter, and
  `in_memory()` with its double. The feature is a struct with one field per port, which every
  command and query takes as its first argument; a feature with state also holds it there, as
  `workspace` does (see "What `workspace` and `protocol` are, as built").

## Commands and queries

A **command** is the only code that changes state. It returns its outcome, with the events it
caused. The commands of `workspace` also announce theirs, and the program passes those on to
`documents` and to the windows (see "Passing events on").

A **query** changes nothing and never calls a command, so it can run while a command is running.
A command may call a query of its own feature.

Each feature is reached only through its commands and queries. Its `internals/` are private: the
feature's `mod.rs` declares `mod internals;` without `pub`, so the compiler refuses any other
feature that tries to reach in.

## Ports and injection

Commands and queries depend on port traits, never on adapters. At run time `main.rs` builds the
adapters and injects them wherever a port is needed; a test builds the feature with
`in_memory()` instead. Only a `main.rs` names an adapter.

For example, the clock. `platform/ports/clock.rs` defines the `Clock` trait. Its real adapter,
`SystemClock`, reads the operating system's clock; its test double, `FixedClock`, always gives
the time it was set to. A command that needs the time takes a `Clock`, and never calls
`SystemTime::now()` itself, so a test of it gets the same answer on every run.

`platform/` holds the few ports the whole project shares, such as the clock. Any command or query
may depend on them. Later it will also hold the one database connection and the one way of
reading and writing Git, which only adapters inside a feature use. The record of `history` is not on that connection: its
file is Leyline's, and other programs open it too.

## The pure kernel

The kernel is the vocabulary everything else speaks: text, edits and changes, kept bytes, diff,
the syntax tree, node ids, `carry`, which says which node of an old tree is which node of a
new one, and `sought`, which says where a text that is looked for is in another. It has no commands or
queries, only types and functions. Its design is in
[the kernel spec](superpowers/specs/2026-12-23-kernel-design.md).

- **Pure.** The same input always gives the same output. No files, no clock, no randomness, no
  ports. An id is worked out from what it names, never generated.
- **Fast.** It runs on every keystroke, so each function has a time budget that `cargo bench`
  checks (`benches/kernel.rs`). A second benchmark holds a whole key to one, from the request to
  the reply (`benches/type_in_blocks.rs`), a third a search over the repository (`benches/find.rs`), a fourth the
  reading of a folder and of the list of a large repository (`benches/folder.rs`), and another a key and a new block in notes
  of 500 blocks (`benches/notes.rs`). Two of
  the view hold the breaking of a block's lines into rows to one (`view/benches/row_starts.rs`), and a key in a tree of
  5,000 rows (`view/benches/tree.rs`). CI runs
  them all and reports the numbers without failing on
  them, because shared runners are too noisy to judge. The measurements are in
  `docs/measurements/`.
- **Alone.** It uses nothing else in the crate, so every feature can use it.

## Between features

```
   window        CLI       agent session
      \           |             |
       socket  socket       tool calls
         \        |             |
          protocol         tool_server        the two ways in
              \                /
          commands and queries of the features:

                 notes                         the person's notes, and what they ask there
                  |
                 tasks            review       what an agent was asked / what is to read
                  |  \            /  |
                  |   documents--+   |         the buffer
                  |       |  |       |
                  |       |  history |         what the code was
                  |       |     |    |
                  +--- agents --+----+         sessions, and the programs of agents
                          |
     definitions          |                    what can be found in the repository
               \          |
                \     workspace                the code as it is now
                          |
                        kernel                 plain types, no I/O

  Built: all of them. Both ways in rest on
  workspace, agents, definitions and documents; neither
  calls the other. tool_server uses documents for what an agent shows a person, and protocol for every request
  about a document and for the pushes. protocol also rests on
  review, tasks, notes and history. agents rests on workspace for one type only (the session's number), and documents rests
  on workspace for the files its blocks are taken from. documents and agents do not know each other, and
  definitions and documents do not either.

   platform (clock, database, Git) sits beside them all; the kernel never uses it.

```

`agents` has one port, the programs that it starts, and uses the clock
and the random bytes, and `documents` has
one, its store. `agents` rests on `workspace` for `SessionNumber` and `documents` rests on it for
the files, and for the `SessionNumber` of an agent that brought a block, and on `agents` for the `ConversationId` of a question
that is done; `definitions` rests on `workspace` alone, for the
files it lists, and has one port, the threads it reads
them on; `review` rests on `workspace`, `agents` and `documents`; `tasks` rests on `documents`, for the place that a
task is given at, on `agents`, for the program and its session, and on `workspace` for `SessionNumber` and `short_id`,
and has no port of its own but the clock; `notes` rests on `tasks`, on `documents`, for the blocks and their roles, on
`agents`, for `ConversationId` and `WhyFailed`, and on `workspace`, for their files, and has no port; `history` rests on
`workspace`, for the events, the held files and what Git
ignores, on `agents`, for who a session is, and on `documents`, for the place in the file that a cursor in a block is at. It
has four ports: the store of the versions, the versions read back, the names that the store has the definitions of a text
by, and the person whose commits the folder would make.
`protocol` rests on `agents`, `definitions`, `documents`, `history`, `notes`,
`review`, `tasks` and `workspace`, and `tool_server` on `agents`, `definitions`, `documents` and `workspace`.


- A feature may call the commands and queries of the features it rests on. Calls go down, never
  sideways and never upward.
- What travels up is an event that a command returned. For example, saving a file is a command of
  `workspace`; it returns "file saved", and that event reaches `documents`, whose windows show it.
  `workspace` does not know `documents` exists: the program's thread carries the event.
- Every change to code is one call to a command of `workspace`, and each of those changes the open
  files in one function, `Workspace::change`. That is the single place for the order of changes and
  for announcing them; each change has its author and its number, and is checked against the version
  it was made for. Only `close_workspace` does not go through it: it ends the workspace.

## Testing

Tests are at the service level: they sit in `tests/`, build a feature with `in_memory()`, and
drive it through its commands and queries, as a window or an agent would. They are:

- **fast**: no disk, no network, no sleeping;
- **deterministic**: a fixed clock, no randomness, the same result on every run;
- **isolated**: each test builds what it needs and shares nothing with another;
- **parallel by default**: `cargo test` runs them all at once.

No test touches the network or calls a model. The kernel, being pure, is also tested with plain
values, and has benchmarks with budgets, as typing has (`cargo bench`). The view's tests are in
`view/tests/`: they drive the view against a core built `in_memory()` in the same process, and need
no window. The window's are in `window/tests/`, on GPUI's own test support, and run on macOS only.

## How the rules are kept

- `spellbook check` checks the mechanical rules on every pull request
  (`.sorcerer/spellbook/rules.toml`): which layer may name which, no I/O outside adapters, a
  pure kernel, declarations only in `mod.rs` and `lib.rs`, and, for the two other crates, no I/O
  in the view outside `view/src/link/`, no toolkit name outside `window/`, and declarations only
  in their `mod.rs` and `lib.rs`. The file's opening comment lists what a syntax match cannot
  check.
- Scry reviews changed code against the rules that need judgment (`.sorcerer/scry.toml`).
- The generators (`.sorcerer/spellbook/generators/`) make new features, commands, queries and
  ports in the right shape, and `spellbook sync` keeps the module lists.

Where spellbook falls short of a rule, the fix goes into spellbook, not into a script beside it.

## What `workspace` and `protocol` are, as built

- **`workspace`** holds the open files as state behind one lock: each is its text, its tree, what
  the disk held when it was read, and the maps (steps) since it was opened. A command replaces the
  whole state under the lock, also when it was worked out before it took it; a query reads a snapshot
  of the state and never sees a command half
  done. The types its commands and queries take and return (`FilePath`, `HeldNode`, `Refusal`,
  `Event`, …) live in `internals/domain/` and are re-exported by `mod.rs` with `pub use`; nothing
  else of `internals/` is reachable. `queries/file_now.rs` is the file as it is now (memory, or the
  disk looked at) and is `pub(in crate::workspace)`: commands and the other queries share it,
  nothing outside does. Its ports are `Files`, `Parser`, `Announcements` and `DiskChanges`.
- **One way to change the open files.** Every command that changes them runs in `Workspace::change`
  and gives an `Outcome`: the open files after it, its events, and its reply. A refused command may
  have files and events too: what a look at the disk took in is kept and told. So a command that finds
  an open file gone from the disk, with nothing unsaved, closes it, sets it aside and tells of a
  `FileDeleted` by the disk, before an event of its own. The events are
  announced while the command lock is held, so they are told of in the order the changes were made.
  The port `Announcements` is a queue in memory, in the program and in tests, and calls nobody;
  whoever holds its other end, `Announced`, takes them. When nobody does, nothing is kept. The one
  exception is `close_workspace`: it drops the open files for good, under the same lock, and announces
  nothing.
- **A file that goes is a gap in the history of its path, not its end.** Whoever takes an open file away,
  another program or a command, the workspace goes on holding it as it was: its text, its steps and its
  changes. A folder at the path is a file gone too. Such a file is **set aside**: it is in the one map of
  held files, last seen as `Gone` with all saved, is closed to everyone, and is
  refused as `no_such_file`. A file whose bytes are no longer UTF-8, with nothing unsaved, is set aside in the
  same way, as `NotText`: that is told of by a `FileUnreadable`, and it is refused as `not_utf8`. When a
  look finds a text at the path again, that is the next change from the
  text held, by `disk`, with no edits when the two are the same, and the file is open again. It is the
  same change as for any file that moved on the disk, so ids, blocks, typed edits and a window's cursor
  go through it as through any other, and whether a look fell in the gap or not they end up the same. A
  query that finds the file back gives that text and keeps nothing. Under unsaved edits a file that goes
  is not set aside: it stays open, as `Gone` with unsaved edits. A file made through the core where one went
  is the next change too, by whoever made it: a `FileCreated`, and then a `FileChanged` from the text that
  went. A file renamed to that path is another file: the text that went from there is dropped, only the
  numbers go on, and the renamed file is open there, also when nobody had it open. Else a file is
  kept until the core ends, as every file the core has open is. The command `hold_file` holds a file in the
  same shape that nobody has opened: one that is not there is held as gone, with an empty text, and so is told
  of once it comes. `documents` asks for that at the start of the core.
- **What other programs change on the disk is taken in without anybody naming it.** Any sign that
  something may have changed is a **hint**, and names no file. The port `DiskChanges` holds one: `hint` says
  it, and `take_hint` asks whether one came and takes it. After a hint comes a **round**: the command
  `take_in_from_disk` looks once at every held file, open or set aside, in path order, one file for each
  call, and announces what each look took in. A hint that comes during a round waits, and makes one more round
  after it, however many came. So a hint can be late or say too little, and no change is missed for that:
  what is true is what the look finds. Our own save is found to be nothing new. A look reads one file: about
  30 µs with 50 files held and 65 µs with 500, so a round takes 1.6 ms and 32 ms, and a key can go between two
  looks (one Mac, in release).
  **Who must have the disk as it is now waits for a round:** `wait_for_a_new_look` gives the hint, and blocks until a
  round that began after it has ended, as the one that is on may have passed by the file that matters. It looks at
  nothing itself, holds no lock meanwhile, and returns once the announcements have ended. Only an agent's `find` and
  `search` call it.
  **A file seen half written is taken in as it is,** and again after the next hint, as two changes by `disk`.
  A block of a part of the file is lost for that moment, since its node is not there, and no key goes in at
  the cut. Once the file is whole its node is found again (see `documents`, below). A block of the whole file
  has its text again, with the cursor at the top. An undo of what was typed in the file before is refused once
  and then forgotten. A program that cuts a file to nothing and waits 20 ms before it writes brings this about
  ([the report](reports/2026-12-27-disk-changes.md) has the numbers).
- **Who gives a hint.** The adapter `WatchedFolder` has the system's own watcher (the crate `notify`, named in
  that file alone), and gives a hint once its watch has begun and for each thing it is told: also for an error,
  a lost count, a folder alone and what happens under `.git/`, which is where every git operation ends. Three
  things are none: a change under `target/` alone, one under `.git/sorcerer-ide/` alone, where the core keeps
  its documents, and that a file was only opened, read or closed, as the
  core's own looks would then never end. The close of a file that was open for writing is one: on Linux it is
  all that tells of a write through a memory map. It reads no file and decides nothing. The command
  `look_again` gives the same hint, and a client asks for it with `look_at_the_disk`, as a window does when it
  gets the focus.
  **Only a core that serves watches.** `Workspace::real_watchable` gives the workspace with its `RealDisk`,
  and `src/main.rs` calls `RealDisk::watch` before it says that it serves; what that gives is held until the
  core ends. The command line, the bridge for agents and the window's link build a workspace too, and watch
  nothing. Where the folder cannot be watched, the core says so once on standard error and works without.
  **Known limits:** a change shows once the system tells of anything, or a window gets the focus. On macOS the
  system can be minutes late while many files are made or removed anywhere on the disk
  ([the report](reports/2026-12-27-disk-changes.md) has the numbers), and a window that keeps the focus waits
  for it. A file under `target/` is looked at in each round, but its own change is no hint. On Linux each
  folder counts towards a limit of the system, those under `target/` and `.git/` too, and one folder that
  cannot be read, or that goes while the watch starts, leaves the core without a watch until it is started
  again: then only the focus gives hints.
- **Changes have numbers.** Each change to a file has the number after the last one, from 1, with its
  edits and its author. The numbers of a path never begin again while the core runs, also when the
  file is closed and opened, or another file is renamed to that path. So a number never names
  another author's change.
- **Typing does not wait for a parse.** `edit_text` leaves the file with the tree of an older text,
  and `settle` parses the new one: it takes the text under the command lock, parses with no lock
  held, and records the nodes under the lock again if the text is still the same. All the edits typed
  since the last tree are one step for the ids. A text that does not parse is not recorded, and the
  edits wait. Only a `SettledFile` gives nodes and ids, so nobody reads a new text with the ranges
  of an old tree: a query on nodes that comes before `settle` parses for itself and keeps nothing.
  Recording the nodes is announced as a `FileSettled`, with the file and the version: by `settle`,
  and by `open_lines` or a refused command that settled on its way. It changes no text, so it has no
  number, and there is nothing to settle after it.
- **A file typed broken is one node**, as a file opened broken is. `nodes` gives the file's own
  node, `read_node` reads it, `replace_node` on it puts another text in its place, broken or not,
  and `delete_file` takes the file away. An id of that node from before the last key is refused as
  changed by the last two, so a person still typing loses nothing. `open_lines` takes it too, so a
  block of the whole file can be added; it does not keep that one node in the open files. What needs a
  node inside the file is refused: `insert_node`, `delete_node` and `whole_lines` as `not_parsing`, also
  when given the file's own node, and `open_lines`, `read_node` and `replace_node` as `not_parsing` when
  given an id inside it (`delete_file` says that such a node is inside the file). A refused call leaves
  the edits waiting, and once the text parses the older ids are followed again. A replace ends that
  chain: the file is then as one opened from the new text. The query `nodes` gives who typed last
  beside its lines, so the tool `nodes` can tell an agent, as the refusal does, that somebody may
  still be typing.
- **A key does not wait for the parses of an agent's command either.** `replace_node`, `insert_node`,
  `delete_node` and `open_lines` run in `Workspace::change_worked_out_ahead`: the whole command is worked out
  on the open files as they are, with no lock held, and what it made of its file is kept under the lock only
  if that is still the very same open file. If a key, a save or another command came first, the command is
  worked out again, at most 3 times, and then run under the lock. A change in another file does not send it
  back. `delete_file` removes the file from the disk, so it cannot be run twice: it settles what was typed
  first (`settle_before_the_lock`) and then runs under the lock. **Known limit:** a key still waits for a
  command on a file that is not open yet, and for one that was sent back 3 times. The settling of a key counts
  as a change of the file too, so in a file of 5,839 lines keys that go on coming 15 ms apart or less still
  wait for a parse now and then, as before. Other parses are still made under the lock: of a new file, of one
  renamed to another language, and of a change taken in from the disk.
- **A key does not read the file when nothing changed there.** Every look at the disk checks how the disk
  spells the path, and then reads the file whole, but for the looks of `edit_text` and `take_back`
  (`look_at_the_disk_for_a_key`). Those ask the `Files` port for the file's **stamp** first: its length, its
  time of change and its identity (`DiskStamp`). An open file remembers which bytes the last look read, by
  their version, and the stamp the file had just **before** that read, so a write between the two shows at the
  next look. With the same stamp the disk holds the same bytes, and the key is answered from the same rows as
  after a read, "changed on disk" under unsaved edits too. The file is read when there is no such stamp: it is
  not open, or was set aside; the disk gives none; or the core has itself saved, renamed or discarded since, as
  another program may have written over that before anybody could ask. A look that only finds a new stamp for
  the same bytes is no change: it has no number and is not announced. **Known limit:** two writes inside one tick
  of the disk's clock that keep the length are not seen by a key, nor, on Windows, a write whose time was put
  back. Any other look finds them: a save, a command on a node, or the round after a hint.
- **What `workspace` has for `documents`.** The query `file_text` gives a file's whole text, its
  version, the number of the last change it holds, and whether it is unsaved. The command
  `open_lines` gives the whole lines a node stands on, with its lead and the comment after it, in a
  file that then stays open; the query `whole_lines` measures the same lines and opens nothing. The
  command `edit_text` makes typed edits in one or more files, all or none, and says which edit made
  is which edit sent. The command `take_back` takes such edits back, each once, where their bytes
  are now, and tells a caller that follows the files (`take_back_telling_since`) what it had not
  seen. The query `changes_after` gives the changes to an open file after one of them, oldest
  first, and `text_and_changes` gives them together with the text of the same moment. The two read the open
  files once no command is running, so whoever was told of a change never gets the text before it. A file
  keeps its last 10,000 changes for as long as it is open. The query `files` lists the files of the
  repository, without what Git ignores and without `.git`, hidden files and new unsaved ones included.
- **Ignored is what is there and not in the walk.** One walk with Git's rules, that of `files`, gives
  what is kept: files, links and folders. What such a folder has beside that is ignored, so there is no second rule for
  it. The query `folder` gives what one folder holds, each entry with whether Git ignores it (`ToGit`), folders first, and
  at most 1,000 entries with the number of those left out. It walks from the root down to that folder and opens no folder
  beside the way, as the rules of each folder on the way count. A link is named with where it leads and is not
  followed. The query `every_file` gives the files that Git keeps and, apart from them, those that it ignores: `.env` and
  a small `dist/` are given, and `target/` is not. An ignored folder with more than 1,000 entries at any depth, folders
  counted too, gives none, and so do the ignored files straight in one kept folder when there are more than 1,000 (a rule
  `data/*`). A file made here that is not saved counts as kept, as there is nothing on the disk yet to ask the rules
  about. The query `file_to_git` says of one path what it is to Git, if a file is there. None of them reads a file.
- **What the rules say of a path is asked apart from what is there.** `by_the_rules_of_git` is for one who must never take
  up an ignored file. It gives `Ignored` for a new `.env` that nobody saved, and for a path in an ignored folder that is
  not there either. A walk finds only what is there, so the adapter `DiskFiles` reads the rules of each folder on the way
  itself (`git_rules.rs`), in the order of the walk; a test holds the two against each other. Where the disk takes `.env`
  and `.ENV` for one name, a rule holds in any case. Rules that cannot be read are a refusal, never `Kept`. A tracked file
  that matches a rule counts as ignored. So does each file of a repository inside this one, below a folder with a `.git` of its
  own (a clone, a submodule, a worktree): Git does not take it into this one either. The walks do show those files. Only
  `history` asks this query.
- **Which ignore file is the person's own is read by a reader of Git's configuration** (`persons_ignore_file.rs`, with
  `gix`): `core.excludesFile` may be in the system's configuration, the person's, the repository's or a worktree's, and in
  a file that one of them includes. A test holds each way against `git check-ignore`. Where a file of the configuration
  cannot be read, the rules cannot be told. **Known limit:** the walks of the list and the tree look for that setting only
  in the person's own configuration and by a simpler way, so they can show a file as kept that Git ignores.

- **A node is found again by its mark** (`NodeMark`): its kind, its first line, its hash, and its rank
  among the nodes like it. Ranks are counted over the nodes that fill whole lines (`MarkedNodes`), both
  when a mark is made and when it is looked for. It is done in two parts. The query `marked_file` gives an
  open file with its nodes marked, which takes a few milliseconds in a long file, so it is asked before
  the documents' lock is taken. It never parses or looks at the disk, and marks nothing while typed edits
  wait. It takes the command lock for a moment, to read the open files after the change it was told of,
  so no command may call it. `MarkedFile::nodes_found` then finds the nodes of all the blocks of the file
  at once, from that value alone, and may be called under the documents' lock. A block whose edges were
  kept exactly keeps its bytes, and is divided when it holds several nodes; any other is looked for in the
  whole file, by hash and then by first line. A comment or an attribute never divides a block: it goes
  with the node it leads, or stays with the part above it. Nor is a block divided while two of its nodes
  share a line. The answer is `NotNow` when the blocks are at another text than the file was marked at.
  The query `nodes_of_whole_lines` lists the nodes of a file that fill whole lines, the file's own first,
  for a person who adds one.
- **A definition is a node that a person calls by a name.** Which kinds of node are, what a person calls
  them and where their name stands is in one list for each language (`LineFacts::definition_kinds`): in Rust
  a function, a type, a trait, an `impl`, a module, a constant, a static or a macro; in TOML a table; in
  Markdown a section that starts with a `#` heading; in JSON and YAML nothing. The query `definition_at` gives
  the smallest one around a byte, with the lines that go when it is deleted: the doc comment and the
  attributes above it are its own, and a blank line between two methods is the `impl`'s. The query
  `definitions_holding` gives the smallest one that has both a first and a last line, for many such pairs at once.
  The query `deletion_of` works out what `delete_node` would take out, by the same code and with the same refusals, and
  gives it as a typed edit. All three parse what was typed in a copy, with no lock held. The query `text_and_definitions`
  gives the text of one file and those of its definitions that have their lines to themselves, each with its lines and the
  name of the one around it, as `FixedClock` for its method `now`, or `None` for them where the file does not parse. Both
  are of one read, and it keeps no file open. The query `file_mark` tells whether such a list is still right without
  reading the file: by the version of the text that is held, or by the stamp that the disk gives.
- **A change says what it takes back.** An undo and a redo are changes too, and each has the number of the typed
  edit that it took back (`ChangeMade::takes_back`), so that whoever follows a file can tell one from a key.
- **One file on the disk is one open file.** A disk can give a file two names: a link, or a
  name in another case on a disk that ignores case (`src/A.rs` for `src/a.rs` on macOS). The
  `Files` port says how the disk spells a file (its own path under the root, links followed),
  and the workspace refuses any other spelling with `another_spelling`, which names the right
  one. A link that leads out of the root or into `.git` is refused as that path typed would be.
- **`protocol`** has one function from a request to a reply (`answer`), and `serve`, `listen` and
  `send`. Its message types live in `messages.rs`, a public file beside `main.rs`, so `cli` and
  the clients can name them while `internals/` stays private. Its one port, `Link`, has a socket
  adapter (`socket_link`, over the port `CoreSockets` of `platform`; one JSON object per line) and
  an in-memory double. It holds no rule: each message maps to one command or query, of
  `workspace`, of `documents`, or of `agents` for `sessions`.
- **A connection that stays open.** A connection carries one request and its reply, unless its
  first request is a `Watch` answered `Ok`: then the core keeps it, and answers its later requests
  in order, one reply each, with no limit on the time between them. The client's side is the
  commands `watch`, `ask` and `next_reply` (a `Watched` connection). It ends when the client drops
  it or closes it (`close_watched`, also while other threads wait on it), the core closes them all
  (`close_watching`: what was in line can still be read) or the core stops; the platform's
  `Listener::stop` ends the core's wait on it, so `serve` still returns. A line of 16 MiB with no
  line end closes that connection only.
- **What a connection says of itself.** `Link` has `serve` make one value for each connection (`OneClient`), which answers
  its requests and is dropped as it ends. With a `Watch` it is a window that shows the document. So `cursor_in` holds for
  the connection that sent it, and one that watches no document is refused as `not_shown_there`.
- **Pushes between replies.** `push` tells what became of a document to every connection that
  watches it. Each has a queue of its own (`message_queue.rs`, the same in both links) and over the
  socket a second thread, the only one that writes to it, so `push` waits for no client. While a
  request is being answered the pushes for that connection wait, and go in line behind the reply: a
  window reads the reply to its edit before the push of it. A connection is among the watchers
  before its `Watch` is answered, so every change made after the document was read is told; one
  that the document has already may be told again, and the window skips it by its number. A client
  that takes nothing for 30 seconds while a line waits has its connection closed, and so has one with
  more than 10,000 lines waiting, or more than 64 MiB beside the longest of them (so one very long
  document still arrives, whatever waits around it). When the core stops, a client that does not
  read has 2 seconds at most. `next_message` gives replies and pushes, `next_reply` drops the pushes.
- **Closing is a state of `workspace`.** `close_workspace` (what `stop` calls) closes it under the
  command lock, and every command or query after that is refused as `closed`. So a request that
  arrives while the core stops is either done before the close, where it counts as unsaved, or
  refused after it; it is never done and then lost.
- **Where commands are put in order** is settled: one lock inside `workspace`. The second way in
  (`tool_server`) reaches the same commands, so the same lock puts them in order, whoever sends
  them. `documents` has a lock of its own, and there the order of the two is fixed: first
  `documents`', then `workspace`'s. The lock of `tell`, which hands over what waits to be told of the
  documents, and the lock of their store come before both.
- **What the workspace last saw on the disk** is one of four states (`LastSeen`), where it was
  once a version or "nothing". A **version**: the disk held that version, and a save writes over
  it only while the disk still does. **Not there yet**: the file was made here with
  `create_file` and never written, so a save is meant to put it there, and writes it only while
  the path is still empty. **Gone**: the file was there and went missing, and a save never writes over
  that. It says too whether the file had unsaved edits then: with them it stays open and unsaved, and with
  none it is set aside. **Not text**: the bytes there are no longer UTF-8, with nothing unsaved, and the
  file is set aside too. A new file whose path has come to mean another file (a
  different spelling, a folder, a part of the path turned into a file) counts as "changed on
  disk", so `status` and `stop` still answer; its discard never looks at the disk.
- **The languages.** The tree-sitter adapter reads `.rs` as Rust, and reads `.toml`, `.md` (blocks
  only), `.json` and `.yml` or `.yaml` with the grammar of each; any other name, and any text that
  does not parse cleanly, gives one node.
  For the four newer grammars it tidies what the grammar gives so that the rules below hold as they
  do for Rust: a node ends at its last character that is not white space, a comment stands beside
  the node it is written beside, and the wrapper nodes (a YAML `flow_node`, a Markdown `inline`)
  are left out. A YAML text nested more than 140 blocks deep is not parsed, since the grammar's
  scanner would abort the process. Spec 5.11 has the rules and the known limits.
- **A unit and its lead.** A node's lead is the run of nodes just above it that belong to it: its
  attributes and comments, where the grammar says which kinds lead (for Rust, `attribute_item`,
  `line_comment` and `block_comment`, but not an inner doc comment). A blank line ends the lead. A
  node with its lead is a unit. `insert_node` and `delete_node` work on units that stand on their
  own lines. A unit that shares a line with other code is refused, with the id of the node around
  it. The file's root, node 0 or the grammar's own root node, has nothing beside it.
- **The comment after a node.** One comment on a node's last line (`a: u8, // why`), with at most
  the grammar's separator before it, belongs to the node's unit: a delete takes it, and an insert
  goes below its line. An attribute never counts there, since it applies to the next item, and nor
  does a doc comment: in `a: u8, /// about b` the comment is about `b`, so the line is still
  shared. The comment is not checked by id, as a lead is not; the reply of a delete shows it.
- **A node that is all of its parent** (an `identifier` that is the whole `enum_variant`) stands
  for that parent, again and again upwards, but never for the file's root. Its lead is the
  parent's, so deleting a variant by the id of its name takes the doc comment above it, which
  would otherwise be left to describe the next variant. It holds for insert and delete alike.
- **How an insert lands.** The text goes on new lines below the unit of `after`, or above the
  unit of `before`, indented as that unit is, with the blank lines that unit has on its other
  side. An attribute or comment that leads the node below it stands for that node, so `after` a
  `#[test]` is below its function; this is a rule of the insert (`node_led_by`), not of the unit
  (`unit_of`). The edit is made at the start of the next line, not at the end of the unit's last
  line, because the Rust grammar counts the line end as part of a `///` comment, and a text put
  before it would sit inside the comment and lose its id. In the other languages a node ends at its
  text, so the edit is said to replace all the white space between the text above and the text
  below, with the white space that belongs there put back: the file is the same, and a table, a
  section or a mapping keeps its id when its first or last unit is put in or taken out. The reply gives the lines the text
  landed on, the new nodes, and the text as it landed.
- **How a delete picks its blank lines.** A delete removes the unit's whole lines, each with its
  line end, and then tidies the gap. When blank lines stand above and below the gap, those above
  go too; when the unit was the first of its siblings, the blank lines below it go; when it was
  the last, the blank lines above it. So deleting `a` from `fn a() {}`, a blank line and
  `fn b() {}` leaves `fn b() {}` alone, with nothing doubled and nothing at the start of a block. A deleted last line leaves
  the file with a line end even if it had none, since the line above keeps its own. The delete is
  refused when the result would not parse cleanly. The reply gives the lines removed and their
  text.
- **Deleting and renaming a file act on the disk at once.** There is no state "deleted, not yet"
  or "renamed, not yet": the core holds unsaved text, never an unsaved name. `delete_file` takes
  the id of the file's own node, checks it as `replace_node` does, and refuses the id of a node
  inside the file (`NodeInsideTheFile`), so that mixing up `delete_node` and `delete_file` does
  not cost the file. It removes the file and closes it, unsaved edits and all; it is refused only
  when the disk moved under unsaved edits, when the id is of a node inside the file, or when the id
  is stale (read before an edit of the file, or of a text another program has since replaced). A file that was never saved is only closed.
- **How a rename never replaces a file.** The disk adapter gives the file its new name with a hard
  link, which fails when anything is there, and then removes the old name. Between the two both
  names exist, so a crash leaves the file twice and loses nothing. Where the system refuses the
  link (a disk without hard links, such as exFAT, or a system that protects them), it makes the
  new name as an empty file with `create_new`, which also fails when anything is there, and
  renames over that; a crash between those two leaves an empty file at the new name and the old
  file whole. The windows that remain are named in the port `Files` and in the adapter: another
  program that replaces the old name between the link and the removal, and, in the second way,
  one that puts a file at the new name between a refused rename and its clean-up. A change of
  case (`readme.md` to `README.md`) is allowed, on a disk that ignores case too, for the file's own
  name only; folders that differ in case are another spelling and refused. An open file is kept
  under the new name with its unsaved edits, and its steps are kept when that name is of the same
  language, as the parser port says; otherwise (`notes.txt` to `notes.rs`, or `a.md` to `a.yaml`)
  the nodes and the steps are worked out again from the text, as if the file had just been opened.
  A file that is not open is opened only at a path where another was set aside.
- **How an id is told from one read under another name.** The version in an id is of the text alone,
  and two languages can give one text two trees. So `Steps` keeps the hash of every node of each
  version it knows, and an id counts only when its hash is the one at its position there.
- **How a new file is written.** `save_file` of a new file makes the missing folders and writes
  the whole file beside its place under a temporary name. It then links it into place with a
  hard link, which fails when the path is taken, so a file that has appeared there is never
  written over and there is no gap between the look and the write. Where the disk refuses the link
  (as a disk without hard links does) the file is made in place with `create_new`, which also
  never replaces a file, but a crash there can leave half of it. Discarding a new file that was never saved closes it and gives
  `FileDeleted`.

## What `agents` and `tool_server` are, as built

- **`agents`** holds the sessions connected now, behind a lock. A session is a number (1, 2, 3 …
  from when the core started, never used twice in one run), the time it connected (from the
  `Clock` port), what the client says it is, and the set of tools it may call. Commands:
  `open_session`, `name_client`, `close_session`. Queries: `sessions`, `may_call` and `name_of_session`,
  which knows the name of a closed session too, for as long as the core runs: `review` may follow the last
  change of a session only after it has closed. The client's
  name and version are text from outside: `Client::cleaned` is the only way to make one, and it
  keeps 64 characters each and drops anything that is not a letter, a digit, a dot, a dash or a
  space. What the client says decides nothing; the session is the connection.
- **Who a session is, for good** (`who_is_session`): the name of its program, as the client said it, and 16 random bytes that
  were drawn when it opened. A number is used again after the next start of the core, and the name that a person reads of
  a task has their words in it, so neither may be written down for good. The program is known for a task's session too, and
  after the session has closed. A client that never said its name is `agent`.
- **A ticket** tells the core which session is that of a program that it started itself. `expect_session` gives
  one out, with the name that the session is to have: 32 hex digits from the `RandomBytes` port of `platform/`.
  The program's bridge gets it on its command line (`sorcerer-ide tools --task 9f0c4e…`) and sends it as the first line
  of the connection, a notification of our own, `sorcerer/claim`, which nothing answers. `claim_session` takes it
  once; from then on `name_client` changes nothing in that session's name. A ticket that is wrong, used or
  withdrawn (`expect_no_more`) ends the connection with no reply, and a claim on a later line does nothing.
  `session_of_ticket` says which session it was. A ticket is in no message, log or file, and printing one for a
  developer gives `Ticket(..)`. `ps` can show it to every user of the computer. That is harmless: another user cannot
  open the folder of the sockets, and the user's own processes can reach the core anyway. A ticket keeps sessions apart,
  and is no wall against those.
- **`AgentPrograms`** is the port of `agents` for the programs that the core starts: `start_program` gives one an
  instruction, a ticket and the names of the tools it may call, and tells the caller what it says: the agent's words, the
  tools it calls, and last of all, always and once, that it has ended. `stop_program` returns at once. The adapter runs the
  person's `claude`, which it finds in the absolute folders of PATH, in the repository's root:
  - The instruction goes to its standard input and is never an argument. Its command line (`claude_command.rs`) takes
    away every tool but the core's, every other server, the services connected to the person's account and the person's
    hooks. It has the program read the person's own settings only: a settings file of the repository can name a command
    to run, and an agent could write one. So the instruction tells the agent to read the repository's `CLAUDE.md` or
    `AGENTS.md` with its tools. Its error stream goes nowhere.
  - One that goes on from an earlier conversation has `--resume` with its id and `--fork-session`, and an id of its own as any
    other, so the earlier one stays as it was. Which tools it has is said anew. Where that conversation is gone the program
    ends before the first line that every other run has (`system`, `init`), and that is how the core knows it
    (`NotTakenUp`): the words of the program may change. Its bridge was started all the same, so the ticket is used up.

  - It has the person's environment, with `CLAUDE_CODE_DISABLE_FILE_MENTIONS=1`, so that an `@path` in what it is told
    reads no file, and without three variables that would change what it may do (`NOT_PASSED_ON`). A key such as
    `ANTHROPIC_API_KEY` is passed on, and the program uses it before the login: that is the person's own choice.
  - Each program has one thread that starts it, hears it, signals it and takes note of its death, so no signal can go to
    another process that got its number. Three more wait for it: one writes the input, one reads the output, one waits for
    the death. When the first one panics the program is killed, and its end is told all the same.
  - A person's stop is an interrupt, which ends the turn; the core's own is the end signal. The harder signal follows 2
    seconds after each, and a kill is the last. A program that has given its result or closed its output has 10 seconds to
    end by itself. Once it is dead its output is read for 1 second more at most, as a process that it left may hold it open.
  - Of the output, two kinds of line are read, and a fault is told by its kind only: the program's own text for it may
    name an account. On Windows, where the core does not serve, no program starts. The test double, `TestPrograms`,
    has the real command line and the real reader, and starts nothing.
- **`tool_server`** speaks the Model Context Protocol (MCP), one JSON object per line, read and
  written by hand with `serde_json` in `commands/answer_message.rs`, `commands/call_tool.rs` and
  `queries/tools_of_session.rs`; `messages.rs` holds only `ToolDescription` (no async runtime).
  One connection is one session: it opens the session, answers each line in order with at most one
  line back, and closes the session when the connection ends. `answer_message` takes a session and
  one line and gives a reply or nothing, so tests need no socket. A tool call goes through
  `agents::may_call`, then one command or query of `workspace` with `Author::Session(n)`, or a search
  in the list of `definitions`, or a command or query of `documents` with the name of the session. The fifteen
  tools are `find`, `search`, `nodes`, `read_node`, `replace_node`, `insert_node`, `delete_node`, `create_file`,
  `delete_file`, `rename_file`, `save_file`, `unsaved_files`, `blocks`, `add_blocks` and `remove_blocks`. It holds no
  rule about code: a refusal is `workspace`'s, put in words for an agent. The server's name is
  `sorcerer`, so Claude Code shows the tools as `mcp__sorcerer__nodes` and so on.
  - `find` (definitions or files by a name) and `search` (lines by a text) look in the whole repository, unsaved changes
    included, after the held files were looked at on the disk and all was read once more. They tell 50 rows at most, or as
    many as have 20,000 bytes, and say when there are more. A name, a path and a line have 160 characters at most, and the
    answer says when one is cut; a node id never is. A character that would begin a new line, or another control
    character, is shown as `�`, so no text of a file looks like a row. The files that could not be read are named, three
    at most. Each definition has its node id, which `read_node` takes, and lines in no definition come with an example of
    the `lines` to give to `nodes`. A text with a line end is refused.
  - `blocks`, `add_blocks` and `remove_blocks` (`call_buffer_tool.rs`) list and change what the person's buffer shows,
    the document `main`, and no file. Only an agent that the person started by themself changes it. For one that the editor
    started (`was_started_here`) `add_blocks` shows nothing: it keeps the places as offered (`offer_blocks`) and says so, and
    `remove_blocks` is refused as `OnlyThePerson`. An agent of a question does not have that tool at all. An answer has a row for
    each block that
    was named, in that order, and says for each refusal what to do next; the call is an error only where each was refused.
    More than 20 named are refused before anything is looked at. `blocks` lists 200 at most. A file that Git ignores is
    refused before it is opened, and a block of one in `main` is neither listed nor counted, nor is one whose rules cannot
    be told (`by_the_rules_of_git`). So it is with the editor's own files, and the document of the notes cannot be named.

  - `remove_blocks` takes out only blocks that `blocks` would list. The number of any other is refused as one that is not
    there, also where the person's cursor is in it, so no answer says that the buffer shows such a file. A block that the
    person's cursor is in stays. What the core knows of the cursor can be behind: with the cursor come into block 2 a
    moment ago, and no word of it yet, block 2 goes. No order of the messages closes that, so the window does. It keeps the
    block on the screen until the cursor leaves it, and no key goes into other code (see "The view and the window"). A
    window from before this does not, so a person installs both programs together.
  - A refusal is an ordinary answer with `isError` set. `arguments` that is not an object, and an
    unknown tool, are the MCP error -32602; a line that is not JSON is -32700; a line that is
    not a request (a `result` with no `method`, say) is -32600; any other method with an id is
    -32601. U+2028 and U+2029 are escaped in every reply.
  - `nodes` answers a list of more than 200 nodes with a count for each kind, and asks the agent
    to narrow by `kind` or `lines`. The command line's `nodes` is unchanged. `nodes` lists the
    root twice, as `file` (node 0) and `source_file`, as `workspace` does.
  - A message may be 16 MiB, room for a whole file; a longer line is answered with one error
    and ends that session. A panic while answering a message ends that session only.
  - Its port `SessionLink` has a socket adapter and an in-memory double. `bridge` is the
    client's end, run by `sorcerer-ide tools`: it copies standard input to the socket and the
    socket to standard output, and prints anything else on standard error. It ends when its
    input ends or the core closes the connection (`the core closed the connection`; not "stopped",
    since a line over the limit or a panic also ends one session while the core goes on). Its other
    port, `ParentProgram`, ends the program that started the bridge ("What `tasks` is", below).
- **`protocol` rests on `agents`** to answer `sessions`: the number of each session, its client
  if known, and the seconds it has been connected. `workspace` records `Author::Session(n)` on
  `file_changed` and `file_saved` without checking that the session exists, as it does for a
  person.
- **`CoreSockets`** (in `platform/`) is the port for the place where one core listens. A core has
  two sockets in one folder that only the user can open, whose files share the first 16 hex digits
  of a name that stands for the repository: `.sock` for requests (`Requests`) and `.mcp` for agents
  (`Tools`). One lock says "a core is serving this repository" and covers both: the first `listen`
  takes it, the second shares it, and it is let go when the last listener is dropped. So no two
  cores serve one repository, and nobody listens without the lock. `src/main.rs` builds the
  adapter once and hands it to both features, so neither names the other's adapter and nothing is
  copied. Both sockets are bound before `serve` prints "serving". Its adapter is Unix only; on
  Windows every call answers `NotOnThisSystem`. A listener's `accept` runs on a thread of its
  own, so `stop` needs neither the socket's file nor a free file handle.
- **What ends first when the core stops.** `stop` arrives through `protocol`, which closes the
  workspace and replies "stopped". `protocol` cannot tell `tool_server`, so `src/main.rs` does it:
  when `protocol`'s `serve` returns, a guard calls `stop_serving`, also when `serve` panics. That
  takes no more connections and ends the reading side of every open one, so a session waiting for
  a line ends; a reply being written is still written. A tool call that arrives in between is
  refused as `closed`. The bridges then end, and Claude Code shows the server as gone. `stop` is
  not refused because a session is connected, only for unsaved edits. A client that does not read
  its replies holds each of the two sockets up for 2 seconds at most: then the listener closes
  every connection that is left.
- **The tasks end before the sessions do.** Another guard in `src/main.rs` calls `stop_every_task` and then `end_news` once
  `protocol`'s `serve` has returned, also when it panics. It is dropped first, so no program that the core started is left
  when the bridges end. A program that does not end when it is told to holds the core up for some seconds at most, and is
  killed then. A `stop` that is refused for unsaved edits stops no task.
- **Subagents share their parent's session.** A subagent Claude Code starts sees the tools, and
  its calls arrive on the same pipe with nothing to tell them from the parent's, so there is one
  session for each Claude Code process (found by an experiment, 2026-12-23). Whether a subagent
  should be known apart is left to the step that gives sessions different grants. The deny rule
  for Edit and Write (`.claude/settings.json`) binds a subagent too: tried with Claude Code
  2.1.337, one told to use Edit was refused.

## What `documents` is, as built

[The window design](superpowers/specs/2026-12-25-window-design.md) (section 5.4) says what the
feature is for, [the design of part 3](superpowers/specs/2026-12-26-window-3-edits-design.md)
says how it edits, and [the design of part 4](superpowers/specs/2026-12-28-window-4-pieces-design.md) says
what a block is. This is what parts 1, 3 and the core's half of part 4 built of it.

- **`documents`** holds named documents behind a lock of its own. A document is an ordered list
  of **blocks**. It keeps no text: each `document_text` reads every block's text from `workspace`. A
  block's number counts from 1 in its document and is never used twice, also not after a restart. Its one
  port is `DocumentStore`, which keeps the documents between two runs of the core.
- **A block is a node.** It shows the whole lines of one node of one file, with its lead. It keeps its
  number, its file, those lines in the version it has followed the file to, and the node's **mark**: its
  kind and first line (the block's **label**), its hash and its ranks. The mark is that of the node now,
  not of the one it was added from. Between two findings (below) the block is followed by its bytes, so it
  may hold more than its node: what was typed in it and is no node yet, or a blank line. A block of a file's
  own node is the whole file, with all that anyone adds at the file's first or last byte. For any other
  block, what somebody else puts exactly at its edge is outside it.
- **Commands and queries.** `open_document` (an empty document when there is none of that name;
  the default name is `main`, and the core holds an empty `main` from the start, so `document`
  and `add` work on a fresh core before any window has watched it), `add_block` (a node, checked
  as `replace_node` checks one, or a whole file as it is now, at the `top`, at the `bottom` or `below` a block),
  `shrink_block`, `remove_block`, `remove_all_blocks`, `delete_definition`, for an agent `add_blocks` and
  `remove_blocks`, `wait_for_told` and `end_told` for the thread that passes on what those tell, `open_window`,
  `note_cursor` and `close_window` for where the cursors are, and the queries
  `document_text`, `definition_in_block` and `nodes_to_add`. The
  last lists the nodes of a file that a person may add, to any depth, each with the block that shows some of it. Any
  other name is `no_such_document` until `watch` opens it. `add_block` opens the block's file and it stays open, so that
  a change of the disk to it can be told of too.
- **No text is shown twice, and no add takes a shown text away** (`adding.rs`). Where a block has every byte of the lines
  that are added, it shows them already: nothing changes, and the answer names it. Where the lines hold every block that
  is in their way, those go away and the new one stands where the first of them stood. Only where a block has a part of
  them and more is the add refused, and names it (`block_overlaps`). The answer has the first byte of the lines that is
  no blank, in the block that shows them, for the cursor. The new block keeps the numbers of those that went
  (`stands_for`), and `shrink_block` shows them again, as a turn of an undo would. One that is lost or blank by then stays
  away, and where none can be shown the block stays and the request is refused (`nothing_to_go_back_to`). It is no step
  of the history, as an add is none. What was typed outside the blocks that come back still waits for a save.
- **An add may name a place** (`at`: a byte, and the version of the text it was found in). Then a block that shows that
  place will do, whatever node is named, and the answer has the place in the block. So a match in a file typed broken goes to
  the block that shows it, and does not put the whole file there. Where the file has another text by now the add is
  refused as `text_changed`, and no place is guessed.
- **`remove_block`** takes a block out of what is shown: the block is **away**. It is a block of the same list in
  every other respect. It follows its file, its node is found again, it is lost with its file, and it keeps its
  place. What holds between two blocks holds among the shown ones only: the order that is told, that none overlaps
  another, that a blank one joins its neighbor and that one is divided. So a block may be added over an away one,
  which keeps all its bytes, and is divided once it is shown again. Nobody is told of an away block, and the store
  does not keep it. The removal is a step of the history, and the edits of the file may be unsaved (both below).
  The file stays held.
- **An exchange goes as one.** Where the block of a `remove_block` is a question, a task or an answer, all of its exchange goes,
  and no other block: what goes on from it is an exchange of its own (`goes_with` in `domain/exchanges.rs`). One piece of code of
  a task goes alone.


- **`remove_all_blocks`** does the same to every shown block at once, the lost and the unreadable ones too, but for the exchanges
  that an agent is at work on (`all_but_those_at_work`). It is one
  change of the list, told of once, and one group of the history, so one undo shows them all again, each at its place.
  In a document with no shown block it does nothing. All that is said below of `remove_block`, its request, its push and
  what the view does after it, holds for this one. A block that is lost at the undo stays away, as any other.

- **An agent changes the list too**, with `add_blocks` and `remove_blocks`, 1 to 20 blocks in a call. Each one named is
  answered for itself, and the call is one change of the list, told of once with the agent's name.
  - A new block keeps who brought it and why (`Brought`: the session, its name, and one line of 1 to 120 characters). A
    block that a person added has none, nor has the part that a finding divides off. A block that is shown already stays
    as it is.
  - An agent's add never has a shown block go away: where one shows a part of the lines it is refused
    (`BlocksInside::AreInTheWay`). A person's add goes on having those go away.
  - `remove_blocks` leaves the block that a person's cursor is in, refused for itself as `person_is_in`. Each window
    says which block that is (`note_cursor`, the request `cursor_in`), from `open_window`, before it is given the document,
    to `close_window`, as its connection ends (`cursors.rs`). While one that shows the document has said nothing, each
    block is refused as `cursor_not_known`. So it is with a window from before this, which never says it, and where what
    was said last does not hold any more: that block is not shown now, or it was "in no block" and there is one. The core
    uses the cursor for nothing else, tells nobody of it and keeps it in no store. A person takes out any block.
  - All that one agent does until a person does something in the document is one group (`Step::ByAnAgent`), so one undo
    takes it back: what it brought goes, and what it took out is shown again. A person's own add, removal, edit, save,
    undo or redo ends the group (`Groups::closed_to_agents`), as they have seen by then what is in it. What the agent
    brought and took out itself is in no group, and a group left with nothing is dropped.
  - An undo passes over a group that turns nothing and has nothing to say, such as that of a block which went for a
    person's whole file, and turns the next one. So does a redo. With no other left it is refused, and the groups stay.
    The redo of the group below has the one that the undo passed over made again too, so an undo finds it once its block
    is shown again.
  - Such a group forgets no group that was undone, and a person goes on typing in their own group below it. One that has
    a block of others away ends that group: the undo of what was typed there waits behind the one that shows the block.
  - The document is `main`, as the tools name no other. The files are opened and measured before the documents' lock is
    taken. Under it one that was changed, renamed, deleted or saved since is measured again (`still_as_read`), as the new
    block would never hear of that. A file that nobody has open is still parsed under the command lock, so a key waits for
    one such file, and has its turn before the next.
- **A block may have a role** (`Role`, `role.rs`): what it is in a document for work with agents, which is a text, a question,
  a task, an answer or code, which question or task it is of, and the facts that its header is to show. A block of the code buffer
  has none, and nothing else is another for it. No mark of it is in any text.


  - A question and a task have a state: open, at work, done or failed, with the time and the reason, and the place in the
    code where it was asked, as the file was then.
  - **The list is flat.** An answer, and code that a task changed, say which question or task they are `of`. That one link is all
    that relates two blocks, and nothing tells a relationship from the order. An **exchange** is a question or a task with all
    that is of it, and it is always in one piece: the question, its answer, then the code. That is a rule of the list, for the
    away blocks too, and is kept in the one place where a document gets another order or other blocks (`Heads::with_order` in
    `exchanges.rs`). What stood in between comes behind.

  - **`remove_block`** of a question, a task or an answer takes out the whole exchange, as one step. An away block keeps its
    place in the list, and the undo shows it there. An answer that came meanwhile is with its question then.

  - **`move_block`** has a block change places with the block or the whole exchange above or below it, and all of its own exchange
    goes along (`moving.rs`). It is a step (`Step::Moved`), which remembers what it was behind and no place in the list (`Spot`),
    so an undo is right also where an answer came meanwhile. It remembers the first block of the exchange too, and moves what
    that one is in: a later task may have taken the code that the person named. At either end of the list it is refused as
    `NowhereToMove`.

  - **`close_block`** closes a block with a role to its header, or opens it again (`Shut`). It is that one block, it is no step,
    and the store keeps it. A closed block is in every list with its text, and it is saved and reviewed as before. An undo and a
    redo that change its text open it. An answer that comes closes and opens nothing. A block with no role is refused as
    `HasNoRole`.

  - **`make_block`** adds lines as `add_block` does, with a role, and that is a step (`Step::Made`): an undo takes the block
    out and shows those that made way for it, and a redo shows it once more. Adding a block with no role is still no step.
    Where a block shows the lines already, it stays as it is and there is no step.
  - **`set_role`** gives a block another role and changes no text. It is no step, as a state is a fact: no undo has an agent go
    on that has ended. It tells of the block in full. A block that is away gets its role too, and nobody is told: the undo
    shows a question that was answered meanwhile as answered.
  - **`show_code_of`** shows nodes as blocks of code of a task, each closed, behind the task and its answer. It is no step, as it is
    part of what an agent did. A block that is code of an earlier task and shows exactly those lines goes there, and is of this
    task from then on, unless the cursor of a window is in it. Code that a person put there, and a block that shows a part of the
    lines or more than them, stays, and nothing is added for them.
  - **`offer_blocks`** keeps what an agent of the editor offers to show, each place once and 20 at most, and changes no document.
    `take_offered` gives it to `notes` once the agent has ended, and `show_offered` shows it in a document when the person asks:
    each place as a block below the others, one that is shown already where it is, all as one step of the person that one undo
    takes back. A place is found again by its mark, and one that is gone by then is counted. A larger place takes the place of a
    block that shows a part of it, as a file does that a person opens.


  - A block that takes the place of others by `add_block` has the role of the first of them that has one, and each part of a
    divided block has the role of the whole.
- **What is told waits in one line.** More than one thread changes the documents: one follows the
  changes, and each connection has its own. So a command gives its caller nothing to pass on. It puts
  what is to be told in one line, while it holds the documents' lock, and the line has the order in which
  things happened. `tell` hands the whole line to a function it is given, one caller at a time, that
  function included, so what goes out has the order of the line too. Whoever calls a command that may
  tell something calls `tell` after it, and may pass on what another thread put there. The function runs
  with the documents' lock free, and may not call `tell`, which would wait for itself.
- **A block follows its text.** `follow_changes` takes the events that `workspace` announced and
  moves each block of a changed file through the change, edit by edit: an edit above moves the
  block, one inside it is one of the block's own edits, and one that someone else makes exactly at
  its edge is outside. It tells a `BlockChanged` for every such block, also when nothing inside it
  changed, and a `FileSaved` for each document with a block of a saved file. A `FileDeleted`,
  whoever its author, tells a `BlockLost` for each block of the file that was not lost, in the document's
  order. A `FileUnreadable` tells a `BlocksChanged`. A block keeps the number of the last change it followed
  and the last it told of, so no change moves it twice or is told twice.
- **Its node is found again whenever the file has new nodes**: after each change that leaves the file
  parsed, and after the `FileSettled` that tells of typed text. It is one step for all the blocks of the file
  (`find_again`). It marks the nodes with no lock held (`marked_file`: some 4 ms in a file of 1,200 lines),
  then takes the documents' lock and asks where the blocks are (under 0.2 ms there). Had the file changed in
  between, nothing is found, and the event of that change brings the next finding.
  - **The edges are trusted** while every change since the last finding left both of them in bytes that were
    kept exactly. It is the kind of an edit that says so, exact or guessed, never its author. Such a block
    is only ever divided, and no line leaves the document. It keeps its number for its own node, and each
    other node becomes a new block, just above or below it as it lies in the file. With `later` typed below
    `now`, block 1 is `now` and the blank line below it, and `later` is block 2. Blank lines stay with the
    block above, and so does a comment that leads nothing.
  - **They are not trusted** after a guess that reached over an edge, or when nothing is known, as for a lost
    block and at the start of the core. The node is then looked for in the whole file: by its hash, else by its
    kind and first line, and among several alike by rank. The block becomes that node's lines and no more. One
    that is not found is lost, and so is one found over another block: the later of the two in the document.
  - **What a person types in a block makes its edges count as kept** from then on, also after a guess, so that
    typed text does not drop out of the document. When the guess had moved the block's lines into another
    function, every function between the first and the last line that it kept is then in the document.
  - **A block with nothing but blanks that borders another block of its file goes**, and its bytes go to that
    one, the one above first. So `u` after `later` was typed takes its block away, and `Ctrl-r` brings one back
    with a new number. An emptied block that borders none stays. Before that, a line that two blocks share goes
    whole to the one that has something on it (`on_whole_lines`); where both have, each keeps its part.
  - **What is told of a finding.** A `BlockLost` for each block that was lost by it, and one `BlocksChanged`
    with the numbers of the document's blocks in their order, and in full each block that is new, found again,
    elsewhere or labeled otherwise. When an edge moved, or a block is new or went, it has every block of the
    file. When nothing changed, nothing is told.
- **A list never brings a text ahead of its changes.** A block can be taken through a change before that is
  announced, as when an agent makes change 2 while the nodes are looked for after change 1. The `BlocksChanged` of
  that finding has the text of both. So where a list is put in line, the changes that the blocks it has in full went
  through and that nobody was told of are put before it, and none is told again when it is announced. It holds for
  every list, whatever command it came of. A window then takes each text by the changes that led to it, and the
  cursor stays on its line. For a block that was lost, or whose path another file has by a rename, no change leads to
  the new text.

- **A read does not wait for the thread that follows.** `document_text`, and so `open_document`, takes
  the blocks through the changes that wait, in a copy, and keeps nothing (`text_and_changes`). The
  blocks of one file are of one moment, and each block's text, lines, version and last change go
  together. Each change is still told once when it is announced, and a window that read the text after
  it skips it by its number.
- **Typing in blocks.** `type_in_blocks` makes edits measured from the start of a block, in a
  version the caller names, all or none. It takes the blocks through the changes that wait
  (`changes_after`), works out where each edit is in its block's text now, and sends them all at
  once. Had a file changed again meanwhile, the workspace refuses them
  (`edit_text_unless_changed`) and they are worked out again. So what is typed in a block is in it
  afterwards, wherever an agent has put text since: a key at a block's end lands before an agent's
  line there. Two blocks may touch, or be empty at one byte: the document keeps which is above, so
  each has the text typed in it.
- **What was sent stays as it is.** An edit in a question or a task that is at work or done, or in an answer, is refused as
  `kept_as_it_is` (`may_be_typed_in` in `domain/kept_as_it_is.rs`), all the edits of that request with it. One that failed or was
  stopped can be changed, and given again. Code that is shown under an answer can be changed as any code. An undo does not change a
  kept text either: what the newest group typed in one is taken out of that group for good (`what_can_be_turned_of`), and the rest
  of it is turned, as where one edit took out a part of a note and of the question below it. A group with nothing else, or one that
  made a kept block, is forgotten, and the one below it is turned. A redo does the same.

- **A key from before a finding.** A finding moves edges and changes no text, so it has no change number.
  Findings have a number of their own, from 1 in each document. A block carries the last one that moved an
  edge in its file (0 before the first, and always for a block of a whole file), and an edit names it. Each block
  remembers the last 256 changes and findings that it went through, and the document its last 64 blocks that went.
  So an edit measured before a finding is made at the same bytes of the file, in whichever block has them now, also
  when it falls in two.
- **A key from before a guess.** A guess is another matter, as nobody knows that the bytes it put there are the
  ones meant. After one that touched its block (held it, crossed its edge or lay inside it), an edit is made only
  when its whole line was kept, and is refused as `text_changed` otherwise (`kept_lines.rs`). The line is the one
  in the text before the guess, with its line end. For a range it is the lines of all its bytes. A line is not
  kept when a byte of it was replaced, when a text was put strictly inside it, or when it begins no line any
  more. So a key in `one();` is refused once an agent made that `and_more();`, and a key in the line below it is
  made there. Lines put in above or below a line leave it kept, and the place stays beside its own text. Such an
  edit is never made in another block than the one it named. For a block of a whole file the workspace's own rule
  holds.
- **What the reply to typing has.** For every block of each file typed in, every change after the
  last one that was named, also those followed or told before, so the reply alone brings a window
  to now. `follow_changes` still tells each change once when it is announced, and a window skips a
  number it has had. A file may have one version more than once, when a text is typed and taken out
  again, and the block may be elsewhere each time. So each block that `document_text` gives has the
  last change its text holds, and an edit always names it beside its version: it is measured at
  that time, and the reply starts there. "No change yet" is a value of its own (`LastChange`),
  as most files that a window opens were never changed.
- **Undo.** A document keeps the edits typed in it in **groups**, the newest 1,024, whichever
  window typed them. A key names the newest group or starts a new one, and a new edit forgets what
  was undone. `undo` takes the newest group back in every file it is in, with one `take_back`, and
  `redo` takes back what undid it; each text returns to its bytes of the file, whichever block has them now.
  An undo that another author's change is in the way of is refused (`changed_since`), and the group stays. If
  nothing was typed since, a second undo tries it once more, and if it is still refused forgets it and undoes
  the group before it. The same holds for `redo`. A group is also forgotten when its edits are kept no
  longer, and when a file it is in is renamed, or another to its path. A block that a finding takes out forgets
  nothing. A group outlives a file that goes and comes back, or is
  made again; an
  undo refused as `no_such_file`, while the file is gone, forgets the group, so that the next one goes on.
  One refused because a folder stands at the path forgets nothing, as unsaved edits may still be held there.
- **An undo knows blocks.** A group also names the blocks that are away while it is made, and those that are away
  while it is undone (`BlocksAway`). A turn takes the edits back and then swaps the two (`blocks_turned.rs`). So
  `space x`, `u`, `u` shows the block again first, and only then takes out what was typed in it.
  - A block comes back at its place in the list, with the text it has by then. It **stays away** when it is lost,
    when it has nothing but blanks and had more as it went, or when it shares a byte with a shown block that is not
    inside it (`holds_more_than`). Shown blocks inside it go away in its place, until the next turn of the group. So
    no text that is shown is hidden by a block that comes back. When a finding divides a block that a group names,
    the group names all its parts, and each part counts as having had the bytes that the whole of it had before each
    change. So a deleted text comes back in the part that is at its place by then.
  - The answer names it in `stayed_away`, and so it names every block whose text the turn changed where no shown
    block has that text. No turn changes a text that nobody sees without saying so.
  - After a turn that showed or hid a block, the nodes of its file are found again and the documents are kept.
- **A definition is deleted as one step of the history.** `delete_definition` works out the lines with no lock held
  (`deletion_of`), and takes them out as a typed edit if the file is still the same. If not, it works them out again
  from the node's id, so a node that changed is refused and nothing goes. It is a group of its own (`Step::Deleted`).
  - Every shown block that had a text and has none now goes away with it. A redo works that out anew.
  - What comes back is as it was. A text goes into the blocks that had it, or into a shown block with bytes on both
    sides of it, and else into none: the blank line that went with `now` does not come back into the block of `at`
    above it. A typed text that comes back goes into the nearest shown block instead, so that it is seen.
  - The question named what goes, whichever part of it was shown. So an undo names in `stayed_away` only those of its
    own blocks that could not come back.
- **Edits of whole files are one step too.** `type_in_files` makes edits that are measured in files and in no block,
  all or none, in files with a block and without. Rejecting an agent's change is one. It is a group of its own
  (`Step::PutBack`). A file that had another change than the last one the caller saw refuses it, and it does not try
  again, as only the caller can say what is right for the text there is now.
  - A text that takes the place of bytes in a shown block is in that block, and any other is in none.
  - An undo or a redo of it names in `files_unseen` each file whose text it changed where no shown block has it.
  - A file with no block is saved with the document from then on, until it has nothing unsaved. A rename takes that
    along, and a file that goes ends it.

- **Nothing is refused once a file is changed.** Typing, undo and redo run in two halves
  (`change_with_files`): the first changes the files or is refused, and the second is a plain
  function of what the first gave, which cannot ask the workspace and has no refusal. So a file
  that another author renames in between loses no key and no undo.
- **Saving.** `save_document` saves each file of the document that has unsaved edits, and says
  for each the version saved or why it was refused. The files of the shown blocks come first, and then those that
  only away blocks are of, where one of them waits for a save. A block waits as it goes away, so what was typed in it
  reaches the disk after `space x` too. Once its file is saved, whoever saves it, it waits no more, until an undo or a
  redo in the document changes that file. So the half-made text of an agent in a file that nobody sees here is not
  written. `save_document` asks whether the file has anything left to save, and a `FileSaved` that is followed counts
  for the blocks that are at the version saved. Each away block that waits for no save, that no group names and that no
  block stands for is forgotten then. Nothing else forgets a block that a person took out.
- **A block has one of three states.** `shown`: its text is there. `lost`: its node is not in its file, or
  the file is not there. `unreadable`: the file's bytes are not UTF-8, and the workspace's refusal is kept as
  the reason. Only a `shown` block has text; the others keep their place, label and lines. Both are looked for
  again at each finding of their file.

  | The file | A block of the whole file | Any other block |
  |---|---|---|
  | Parses | shown | shown when its node is found, else lost |
  | Broken by typing since it last parsed | shown | shown, followed by its bytes |
  | Broken as the disk gave it | shown | lost until it parses |
  | Gone, or a folder at its path, with unsaved edits | shown: the core has the only text | as the rows above say |
  | Gone, or a folder at its path, nothing unsaved | lost | lost |
  | Not UTF-8, nothing unsaved | unreadable | unreadable |

- **The documents are kept between two runs of the core**, in `sorcerer-ide/documents.json` in the Git folder
  of the working tree, which Git does not track. (A worktree's `.git` is a file that names its folder. It is
  read, and no process is started.) For each document it holds the next block number and the blocks in order:
  number, file, lines, what the node is found by, which is kind, first line, hash and ranks, who brought the block
  and why, where that was an agent, its role, where it has one (`json_role.rs`), and whether it is closed. It holds no
  text of a file beyond that first line and what an agent offers, no undo groups and no session of an agent, as another run
  gives its number to another. That is the format 9, in which the notes are flat: an answer and the code of a task name their
  question or task, a follow-up names what it goes on from, and a block of the notes that holds plain text is of the kind
  `text`. The older formats are read too. In 3 to 8 a block has a depth (`old_depths.rs`): an answer right under a question is
  `of` that, and so is code that was folded under it, a follow-up names the one that it went on from, what was folded away is
  closed, and all other depths are dropped. No order changes, but where an exchange would be in two pieces what stood between
  comes behind it. In 8 a question or a task says how many bytes its agent was sent, and when, in 7 a task says how much its
  agent changed, in 6 a question that is done has its conversation, in 5 a block can be folded, in 3 and 4 each question that is
  done has its
  time, 2 has no role, and 1 has nobody who brought a block either. A conversation that is not a UUID makes the store one that
  cannot be read, as it becomes an argument of a program. A question or a task that was
  at work is open in the next core, as no program of an agent outlives its core (`after_a_restart`).




  - **When.** Every command that may change the list, a label or a hash ends with `keep_documents`, with the
    documents' lock free. It writes a temporary file, syncs it and renames it over the store, and does nothing
    when only lines moved. A hash or a rank that alone is another is written once the block's file has nothing
    unsaved, as the next core finds only the saved text: ten letters typed in a body write nothing, and the save
    after them writes once. When another program writes the very text that is held, the file is saved and no event
    says so, so the documents are kept after each look at the disk too. A write takes about 4 ms, on the thread
    that made the change. That is never a key.
  - **Who.** Only the core that serves. It calls `restore_documents` once, after it has bound its two sockets
    and before it says that it serves. That has `workspace` hold each block's file, also one that is gone
    (`hold_file`), and finds each block by its mark. Until then nothing is written, so a client and an agent's
    bridge, which build the feature too, never touch the store.
  - **One core at a time.** The core holds the lock of `documents.lock`, beside the store, for as long as it
    runs. A second core on the same repository (two shells can have two folders for their sockets) serves, but
    neither reads nor writes the store, and says so once.
  - **Faults are said on standard error**, once. A store that cannot be read is moved aside as
    `documents.json.unreadable`, or under the first free name after that (`documents.json.unreadable-2`), and the
    documents start empty. If it cannot be moved, nothing is written in that run. A store of a later format is a
    newer core's: it stays where it is, untouched, and nothing is kept in that run. A write that fails is tried
    again at the next change. After a panic while the documents are put back the core serves, and writes nothing.
    With no Git folder nothing is kept.
  - **Its lock.** Whoever reads or writes the store takes the store's lock before the documents', never after.
- **On the wire and on the command line.** `watch {document}` is `open_document`, and its reply is
  the document; the connection then stays open (see above). `document_text`, `add_block`, `remove_block` and
  `nodes_to_add` have requests of their own, and `files` lists the files of the repository to pick from.
  `{"ask":"shrink_block","document":"main","block":3}` is answered with `block_shrunk`, which has the blocks that came back
  in full, top first.
  `look_at_the_disk` is `look_again` of `workspace`: it is answered at once, with
  `looking`, and what the looks find comes to every connection that watches as pushes. A block's state is
  the word `shown`, `unreadable` (with a `reason`) or `lost`. The command line has
  `sorcerer-ide document [name]`, which prints each block under a header row,
  `sorcerer-ide add <file> <node> [--bottom] [--document name]` and
  `sorcerer-ide remove <block> [--document name]`. The last two change the core's state and so are the
  person's.
- **Typing and pushes on the wire.** `type_in_blocks`, `undo`, `redo` and `save_document` are
  requests, made as the person. A block and an edit carry `last_change`, which is 0 for no change
  yet, and `finding`, which is 0 before the first; left out, it means 0. `pass_told_on` is `tell` with `push`,
  which tells what waited as `block_changed`, `file_saved`,
  `block_lost` (`{"push":"block_lost","document":"main","block":1,"list":3}`) and `blocks_changed`
  (`{"push":"blocks_changed","document":"main","list":2,"order":[2,1],"blocks":[…]}`). A block that went is one
  whose number is no longer in `order`. `blocks_changed` goes to every connection that watches, also the one
  that added or removed the block, right after its reply. The reply to an undo or a redo names in `shown` the
  blocks it shows again, which `blocks_changed` then gives in full, and in `stayed_away` those it could not show.
- **An agent on the wire.** A block that an agent brought has `brought` (`{"by":"task 1  show the clock","task":1,
  "why":"reads the time"}`), where `task` is there while the task of its session is in the list of tasks. A
  `blocks_changed` that came of an agent's call has the agent's name in `by`. The reply to an undo or a redo of an agent's
  step names in `went` the blocks that it hid. Each of the three is left out where there is nothing to say, so an older
  window reads on, and a newer one takes its absence for nothing.
- **A role on the wire.** A block with a role has `role`, in each list and in each reading. A text is
  `{"kind":"text"}`, its answer `{"kind":"answer","of":2}` names block 2, and a question that was answered is
  `{"kind":"question","state":"done",
  "at":1798571100,"place":{"file":"src/a.rs","lines":[35,37]}}`, with `why` where it failed. Times are in whole seconds since
  1970. What there is nothing to say of is left out, and the whole `role` of a block of the code buffer. The kinds and the
  states are words, so a window reads on where a newer core has one more.

- **Moving and closing on the wire.** `{"ask":"move_block","document":"notes","block":3,"to":"up"}`, where `to` is `up` or `down`,
  and `{"ask":"close_block","document":"notes","block":3,"closed":true}`. Each is a request of its own, so an
  older core refuses it. Each is answered with the block and followed by a `blocks_changed`. The role of a closed block has
  `"closed":true`, and is without it otherwise. Its text is in every list and every reading.
- **What is offered on the wire.** The role of a question or a task has `"offered":3` where its agent offers three places.
  `{"ask":"show_offered","block":3}` names that block or its answer, and is answered with where the first place is and how many
  are gone: `{"first":{"block":7,"line":35},"gone":1}`. It is refused as `nothing_offered` where nothing was.

- **Deleting on the wire.** `definition_at` names a byte of a block as a typed edit does, and its reply has the
  definition around it or `null`:
  `{"file":…,"node":{…},"name":"now","word":"fn","lines":[35,37],"lines_hash":"…"}`. When the file
  changed each of the 3 times that the core looked, it is refused as `not_read_yet`, and asking again helps.
  `lines_hash` is the hash of the text of those lines, or `null` when it shares a line and cannot be deleted.
  `delete_definition` takes that file, that node and that hash, and its reply has the group, the changes and the lines
  that went. When the lines that would go have another text by then, it is refused as `node_changed`. The id of the
  node does not say that: a doc comment that an agent puts above `now` is not in its node, and would go with it.
  The blocks that went are missing in the `order` of the `blocks_changed` after it.
- **The list has a number.** Each `blocks_changed` and `block_lost` of a document has the next number, `list`,
  from 1 at each start of the core. It is given in one place, where `HeldDocuments` puts what is told in line,
  under the documents' lock, and is not kept in the store. A reading of the document has the number of the last one
  put in line, so it may have what a push still says. A copy at number 4 passes over a push with 4 or less, takes
  the one with 5, and reads the document again at 6, as one is missing.
- **What the view does with them.** It takes both into its copy, and reads nothing. After a `blocks_changed` it
  has the blocks of `order`, in that order: each as it was given in full, or else as the copy had it. It reads
  the document again only where a push is missing, where `order` has a block that nobody gave it, or where the
  push has no number, as from an older core. It also reads it once after its own `add_block`, `shrink_block` or
  `remove_block`, whose reply changes nothing in the copy. A reply can be here before a list from before it, so a block can
  be given in full with an older text than the copy has: then only its label is taken. After another finding
  the document is read again, and so it is where the copy's text is out of date, as it may be of a core that ran
  before.

  The view keeps the last text it showed of a
  block that is `lost` or `unreadable`, with the cursor in it, under a header that
  ends with the state and the label. It can be read and copied. An edit in it changes no file, and the status
  row says why. When the block is found again, the `blocks_changed` that says so brings its text. A file that is
  rewritten, not deleted, can have its block followed to nothing before it is found lost: the last text is then
  empty.

  A block that an agent's list leaves out keeps its last text in the same way while the cursor is in it, though the
  document does not have it ("The view and the window", below).

  Every place that the view holds goes through a list, or a document read again, by one function
  (`selections/through_the_list.rs`): the ends of each selection, the clicks in line, the landings that wait for
  a document, the given indents and what the clipboard is to be pasted over. A place is carried as a place in a
  file, its line and column: it stays on its line of its file, as many bytes into it,
  in whichever block shows that line now. With `later` typed below `now`, the cursor on line 38 is so in the new
  block once `now` is divided. Where the line is in no block at that version the place keeps its byte in its
  own block; where that is gone it goes to the nearest line of its file, and with none left to the block
  that has the place of its own in the order. A selection with an end whose text is gone so has its anchor at its
  head. An indent or a text to paste over that is not known to be
  the same text any more is let go. No key is lost by it: a begun sequence, a count, an operator that waits and an
  open composition are no places. One case loses edits: where the first cursor's own line and block are gone, the
  row that waits, the keys in line and a begun sequence were typed for that text (`key_target.rs`). They still run
  through the mapping, but the edits they would make are let go, and the status row says so. So an `escape` in line
  leaves typing, no letter goes into another block, and a `j` that has begun `j k` is ended by a `k` and typed by
  no other key. An operator that waits gives up then, so that a `w` pressed next deletes nothing. A block that had
  been emptied, as by `d d`, had no text to lose: what waits goes on to the next line, but only where that is of the
  same file and no edit of the window waits for its answer, as such an edit may have been on its way into the empty
  block. While the cursor
  is to land in another place once the document has been read, as in a block that was just added, that place is
  asked instead of the cursor's: keys typed ahead go on when only the old block goes, and make no edit when the
  added one does not come.

  A key in flight goes through a list too. A reply whose changes were made after a finding that the copy has not
  heard of is kept until the list that tells of it is taken, and only then judged. So is the reply to an undo that
  shows a block which the copy does not have yet: the cursor then goes to that block's first byte. The list always
  comes: the core puts it in line before it makes the change, or before it answers the undo, and where a push was
  missed the document is read. Should it not
  come all the same, the document is read after a moment (a quarter of a second in the window), and the reply is
  judged at once, so that no mistake in the core leaves the window waiting. An edit is sent as it
  was planned, and the core finds the bytes it named. Where it leaves the cursor is worked out from the reply's
  changes and the lists taken since it was planned, each list at its place among the changes
  (`actions/lists_in_flight.rs`).

  An undo can take back the text of a block and leave only the line end of the line above, or nothing, until the
  core has told that the two blocks are one again. A cursor at the start of such a block is put at the end of the
  block above, or at the start of the one below, whichever has its line. So a key pressed at once goes where it
  goes a moment later. `backspace` is not so: held down at the start of a block it stops there until the blocks
  are one, as an edit changes the text of one block.

- **Passing events on.** One thread in `src/main.rs` joins the features, as none may call another
  above it. It takes the events that `workspace` announced, some at a time. For each it calls
  `follow_changes`, which follows it, finds the nodes again and keeps the documents, then `pass_told_on`, and then
  `review`'s `follow_changes`, `tell_to_review` with the files that this gives, and `keep_review`, and last `history`'s
  `follow_changes`, which only puts the change in line in memory,
  one event after another. (A connection's thread calls
  `pass_told_on` too, after `add_block`, `shrink_block`, `remove_block`, `delete_definition`, `undo`, `redo` and `reject`,
  and `tell_to_review` after `accept` and `reject`.) Then it calls
  `settle` for each file among them that was changed or renamed. A parse therefore delays the pushes
  of later changes, never the reply to a key. Last, once the disk was said to have changed, it calls
  `take_in_from_disk` once, which looks at one held file, open or set aside, and has itself woken again if
  more may wait. So what one file's look announced is passed on before the next file is looked at, and a
  checkout of many files does not hold up the pushes of a key. Where no more waits, the round has ended for `history` too
  (`end_the_round`). After each look it calls `keep_documents` and
  `keep_review`, also when
  the look announced nothing (see "When" above). A panic ends the work on that one
  event, or on that one file, which has had its turn in the round: the core says on standard error what it
  means for an open window, and goes on with the next. A guard ends the announcements once the core serves
  no more requests, which ends the thread, also while files still wait for their look.
- **Passing on what an agent did to the list.** `add_blocks` and `remove_blocks` come by neither way: no window's
  connection asks for them, and `workspace` announces nothing of them. The session's thread has no way to the windows, as
  `tool_server` and `protocol` do not know each other. So a thread of its own in `src/main.rs` (`pass_agents_lists_on`)
  waits in `wait_for_told` and calls `pass_told_on`. What it waits for is in the line itself, a `BlocksChanged` with a
  name in `by`, so no wake is lost or too early. A guard calls `end_told` once the core serves no more.
- **After a panic while an event is passed on**, a window would wait for ever for the number that is
  missing, and a block of a part of the file would be at a version that no later change starts from. So
  the thread calls `catch_up`, which takes every block through what it missed, tells nothing of that, and
  finds the nodes again, and then `close_watching`, which closes the connections that watch a document. A
  client that watches again gets the document as it is. In that order a connection made between the two misses
  nothing. A panic in the pushing itself loses what `tell` had handed over, whichever thread pushed, so
  `pass_told_on` calls `close_watching` before it lets the panic go on.

## What `review` is, as built

`review` knows what agents changed and no person has looked at. It rests on `workspace`, `agents` and `documents`.
The program follows and keeps it. It is on the wire, on the command line and in the window, as marks in the margin and a
panel (below). The design is
section 1 of [Work with agents](superpowers/specs/2026-12-29-work-with-agents-design.md).

- **A hunk is a run of whole lines that agents wrote**, maybe none, with the reviewed lines that they stand for, maybe
  none, and the agents' names. The reviewed text of a file is its live text with the old lines of each hunk in place of
  its new ones. A line has its line end, so the two texts are exact to the last byte.
- **Each change goes through the hunks once**, in order (`FileHunks::after`). An event that comes before one that is
  missing has the workspace asked for all since. What the change does is worked out as whole lines (`LineEdit`), and
  then by whose it is:
  - An agent's makes one hunk of its lines and of the hunks in them or next to them. Lines at its ends that are the
    same in both texts are left out.
  - A person's takes each line that it touches out of its hunk. The old lines stay with the first part that is left.
  - The disk's is no hunk of its own, and is part of the hunks it touches. A line that it takes out of a hunk and puts
    in elsewhere, as `cargo fmt` does when it sorts, is a hunk there (`moved_lines`). A hunk whose new lines are its
    old ones again is not shown and waits, as `git checkout` may put the agent's lines back.
- **An undo reviews nothing.** What a person's change did to the hunks is kept under its number, as they were before and
  after it (`Taken`), for as long as the workspace keeps the change. The undo puts them back, and is kept in the same
  way for the redo. That holds while the place has the very text and hunks that the change left there. If not, what
  the undo brings back is a hunk against what is reviewed now, under the names of the agents that were there, but for
  the lines that lay in no hunk before the change.
- **The list is worked out when it is asked for** (`to_review`), from a copy of the state, so no file is parsed under the
  lock. The copy goes through the changes that nobody has followed yet. The numbers of the hunks are counted for each
  file, so the copy gives a new hunk the number that the state gives it later. A hunk is in the smallest definition
  that has all its lines, one that only took lines out where the line below them is, and else in the rest of its file.
- **A person decides on what they have read.** Each row has a hash of its hunks (`Seen`), which comes back with the
  answer. A row whose hunks are others by now is left as it is and named. `accept` drops the hunks and is no step of
  the history. `reject` puts the old lines back by `documents`' `type_in_files`, as one step of a document's history,
  and holds the review's lock until the hunks are out. An undo has them again. A last line with no line end
  gets one when it comes back above another line.
- **A file that an agent made, deleted or renamed has a mark** (`FileMarks`, `DeletedFile`), and a row by it. The events
  of `workspace` carry what the marks need: the text a file was made with and the change that led to it, and the text it
  had when it was deleted. A new file is one row while no line of it is reviewed, and after that its hunks have rows
  like any other's. A deleted file is kept with its hunks. When a file is made at its path again, or the disk has one
  there, it is that file, changed.
- **A reject of such a row acts at once and is no step of the history.** It deletes the file, makes it again
  (`bring_file_back`, which takes a text that does not parse) or renames it back, with the review's lock free, as those
  parse. A refusal, as when the old path is taken, is told, and the row stays.
- **What one agent changed** (`changed_by`) is how many definitions and files have a change of that session that is to review,
  and the code to show for each. That is the node of the definition, or the whole of a new file. Two new functions side by side
  are one hunk, and so one row of the panel, but here each counts and each is shown: every line of a hunk is looked for by
  itself, and what is in another definition found goes with that one. A change outside of every definition, such as a new `use`,
  is counted. It shows the whole file only where the agent changed no definition in it, and nothing is shown of a deleted file.
  Only files with a hunk of that session are parsed.

- **What is to review is kept between two runs of the core**, in `sorcerer-ide/review.json` in the Git folder: the
  number of the run, the agents, and for each path the hunks and marks, and the files deleted there. Hunks are lines of
  one text, so that text is kept beside it, as `review.<its version>.text`. It is written before the JSON names it, and
  removed once the JSON names it no more.
  - **What.** What is to review in the saved text. `keep_review` notes it for each file with nothing unsaved, and
    `follow_changes` for each file that was saved, renamed or deleted. An agent's edit that nobody saved goes with
    the core, and so does its hunk. What was noted before it stays, and a change that leaves the file with that text
    again, as a discard does, gives it those hunks again.
  - **When.** After each event that was followed, after each look at the disk, and at the end of `accept`. An accept takes
    a row out of what was noted only if it is the same there: a person who accepted an unsaved line has not read the
    saved one. Nothing is written when it says what was written last.
  - **Who.** Only the core that serves. It calls `restore_review` once, after `restore_documents`. The run gets the next
    number, so its session 1 is another agent. The difference between the kept text and the one on the disk is
    followed as a change of the disk, so no hunk goes by it unless its lines and its old lines are both gone. The hunks
    of a file that is not there wait.
  - **Its lock and its faults** are those of `documents.json`: both are a `StoreFile` of `platform`. When a kept text is
    missing or was changed, that is said, and the hunks are listed at the lines where they were, as far as the file has
    them. Only a deleted file whose text is gone is left out, and that is said too.
- **On the wire and on the command line.** `to_review`, `accept {rows}` and `reject {document, rows}` are requests, the
  last two made as the person. The list has the groups with their agents, and each row with its file, the `change` of
  the file that it was read at, what it is, its
  lines, its hunks and `seen`, 32 digits. A row to accept or reject is its file, the numbers of its hunks and `seen`; one
  with other digits is refused as `bad_row`. The reply names the rows done, those that `changed` since they were read,
  and for a reject those `refused`, each with why, and its group and changes. `sorcerer-ide review` prints the groups
  and rows, and only reads. To accept and to reject there is no command.
- **Every window is told which lines are to review.** The push
  `{"push":"to_review","file":…,"change":4,"lines":[[36,37]],"taken_out":[40]}` goes to every connection that watches,
  whichever document it watches. The lines are those of the text after that change of the file. `tell_to_review` sends
  it: after each event for each of its files that has a row or just lost its last one, which `follow_changes` gives,
  and after an `accept` or a `reject` for the files of the rows, as those may have caught up with a change that then
  has nothing more to tell. After an agent's rename it goes out for the path that the file left too, with nothing in it,
  so that a tree which shows the old folder reads it again. A block has the same two lists, `to_review` and `taken_out`,
  for the whole of its file. They
  are empty where the review stands at another change than the block, as they would be the lines of another text, and
  what is left to review is pushed after the change. Whoever reads the lines and pushes them holds one lock of
  `protocol` meanwhile, so the last push about a file is never an older reading. It is taken after `tell`'s own lock and
  before the review's.



## What `tasks` is, as built

The rules behind it are in [the design](superpowers/specs/2026-12-29-work-with-agents-design.md).

- **`tasks`** holds the tasks of this run of the core, behind a lock of its own: the newest 20, and each one that is at
  work. They are in no store: the changes that agents made stay in `review`, under the name of the task. A task has the
  place that it was given at, if there was one, the instruction, the state, the agent's last words (8 KiB at most) and its
  session.
- **`give_task`** finds the place (`place_in_block` of `documents`), takes one of 4 slots, which gives the number, asks
  `agents` for a ticket and starts the program. A refusal or a panic on the way gives the slot and the ticket back, and
  there was no task: it is in the list only once its program was started. The number is not used again. A stop that
  comes while the program is being started is kept, and sent right after. The program is told how to work, the file, the
  lines and the definition, and then the instruction. No text of the code is sent, as the agent reads it with its tools,
  and it never begins with the person's words, which could be a command of the program.
- **A task may be given at no code**, from the start page. It has no place then (`place` is `None`), and where the person has
  nothing in the editor its agent is told that it is at no code.

- **A task asks for a change or for an answer** (`Asked`). For an answer the program gets the tools that change no file
  and take nothing away: those that read, `blocks` and `add_blocks` (`Tool::READING`). It is told to change no file. Either is told
  that `add_blocks` offers code to the person and shows nothing by itself. The flags of a program are not relied on: the ticket has
  the tools too
  (`expect_session_with_at_most`), and once a session has shown it the core refuses it every other tool. The bridge shows
  the ticket before it passes on anything else. Before the instruction stands what the person has in the editor, as `notes`
  writes it, and then the place, where there is one (`Context`).



- **A task is `Starting`**, then `Working` with the tool it called last, and at its end `Done`, `Stopped` or `Failed` with
  why. `Stopping` is between a stop and the end of the program, whatever comes meanwhile. What a task was first stopped
  for is what it becomes. A tool that is not one of the core's stops it at once, and an answer of an agent whose session
  never showed its ticket is a failure: it had no tools. An end with no answer is that failure too when the session never
  came or is closed by then. A program that ends by itself also closes its session, perhaps before its end is heard, so the
  text says only that the agent lost, or never had, the tools.
- **Only the end of its program ends a task**, once, and the ticket ends with it. Then its slot is free.
- **An end is given to be written once all before it was followed.** An agent makes its last change right before its program
  ends, and another thread follows the changes. So `note_the_ends` keeps how many events were announced by then
  (`events_announced` of `workspace`), and `take_the_end` gives the end only once the thread that follows has said that it
  came that far (`changes_were_followed`). That is a piece of news, so nobody waits and nothing is asked again and again.

- **Its lock is the last one taken.** Nothing calls another feature or a port while holding it: what says that a program
  is to be stopped gives it back, and the caller stops it after. So a program's thread, a person's request and the end of
  the core never wait for each other in a circle.
- **`wait_for_news`** blocks until the list is other than it last gave, so any number of changes is one piece of news. It
  is for the one thread that tells the windows. `end_news` has it return.
- **`stop_every_task`** stops all of them at once, has `give_task` refused as `Closing` from then on, and returns when the
  last program is gone.
- **On the wire.** `give_task {document, block, version, last_change, range, instruction}`, `stop_task {task}` and
  `forget_task {task}` are requests. The first is answered with the task, the second with `task_stopping`, as the end comes
  later. No tool and no command of the command line gives a task: only a person does, in a window. A group of `to_review`
  has the number of its task, if its one agent is a task's session of this run.
- **`give_at_no_code {asked, instruction}`** gives a task (`a_change`) or a question (`an_answer`) with no place. It is a
  request of its own, so that an older core refuses it in the words that a window knows. A task with no place has the empty
  `file` and the `lines` 0 and 0 on the wire, and not none: an older window reads no list of the tasks in which one lacks
  them.
- **Every window is told of the tasks.** The push `{"push":"tasks","working":1,"tasks":[…]}` has the whole list and goes to
  every connection that watches, whichever document it watches. The thread `pass_tasks_on` of `src/main.rs` calls
  `push_tasks` after each news. A new `watch` has the list pushed only when there are tasks, so a window begins each
  connection with none. Whoever reads the list and pushes it holds the lock of `protocol` that `tell_to_review` takes, so
  the last list told is never an older one.
- **What an agent does now** (`Doing`) is that it thinks, calls a tool or says something. The program prints its messages in parts
  (`--include-partial-messages`), so a tool is known once its call begins, and what it is about once the call is whole. That is the
  file, or the name or the text that is looked for, in 200 characters at most; no other argument is read, as it is code. The words
  are those of the last saying. They stay until the next one has a letter.
- **News has a pace.** `news_due` has it 100 ms after the news before at the earliest, and at once for the end of a task. So an
  agent that writes a word at a time gives 10 pushes in a second at most. A clock that was set back delays none by more than that.
- **A small push says what is new.** `{"push":"progress","tasks":[{"task":2,"doing":{"is":"says"},"from":12,"text":" back"}]}` has the
  words from the first byte that is another, and only the tasks with something new. It goes out where nothing else of the list
  changed, to a connection that said `"progress":true` in its `watch`. Any other gets the whole list, as an older window closes its
  link on a push that it cannot read. One that does not fit what a window has is left out there: the next list has all of it.
- **What is told of an agent at work is never on the disk.** It is in no log, no store and no file. The answer becomes a block only
  once it is whole.

- **Nothing private is told.** The ticket and what the program says of a fault are in no message, no log and no file. The
  conversation is in no message and no log, and in one file: the store of the documents, in the Git folder. Why a task failed is
  one of seven texts of the core's own, such as `not logged in: run claude in a terminal`.

- **An agent that has lost the core ends.** The core cannot stop a program when it is killed, by whatever signal. So the
  bridge that was given the ticket asks the program that started it to end (`ParentProgram`, the end signal) whenever the
  bridge ends for another reason than that its input was closed: the core is gone or was never there, or it closed the
  connection, also over a ticket that was used before. If the core still runs, it hears the program end without a result,
  and the task has failed. The bridge notes its parent as it starts, and signals it only while that is still its parent and
  still holds the bridge's input, which must be a pipe or a socket, so never another process. A bridge without a ticket
  belongs to the person's own agent and signals nobody. Nor does one that is ended by a signal itself, as when its program
  ends in the usual way. A program that ignores the end signal runs on without tools when the core is gone.



## What `notes` is, as built

The rules behind it are in [the design](superpowers/specs/2026-12-31-buffer-of-blocks-design.md).

- **`notes`** has the person's notes: the document `notes`, one flat list whose blocks are texts, questions, tasks, answers and
  code. What a block is stands in its role, and no mark is in any text. The text of block file 3 is the whole of
  `.sorcerer-ide/blocks/3.md`, in a folder that a `.gitignore` in it ignores.

- **`open_blocks`** has that document ready. A window asks for it as it opens, so it makes no file and no folder: the first
  block does, and the `.gitignore` with it. It makes blocks of the `notes.md` of an older core, once, and keeps that file as
  `notes-before-blocks.md`. The
  rename is the last step, so a core that ended before it does all again, and a text can be there twice but is never missing.
  A file that no list names any more, as that of a block which was taken out and which no undo can show, goes to `removed/`.
  Where the store had no list the files come back as plain texts.

- **No text is lost.** A new file is on the disk before a list names it, and no file of a block is ever deleted.
- **The notes are the person's.** Every tool of an agent that is given a path in `.sorcerer-ide/` refuses it as
  `editors_own`, and `find`, `search` and `unsaved_files` leave such files out for agents. None of them is among the files that
  a window picks from, and `review` follows none: an answer is there to be read, and nobody has to accept it.
- **`make_here`** makes an empty block where the person is: right below a text, and below the whole exchange on a question, a
  task or an answer. An empty
  block that nobody was asked about becomes what is made, so no empty text is left above. A new block is a step of the
  history, and a turned one is not.

- **`put_code`** puts a definition, or a whole file, into the notes as a block of code: right below a text and below code that is
  in no exchange, and below the whole exchange on any block of one. It is the person's, and `of` nothing. In
  empty notes it is the first block. It is one step of the history and changes no file. Where those lines are there already
  the cursor goes to them, and a closed block opens. Where a part of them is there it is refused (`APartIsShown`), so no text is
  in the notes twice and no block goes away.

- **`give_block`** gives a question or a task to an agent, through `give_task`, with all that the person has in the editor
  (`what_is_seen`). The role then says that an agent is at work, and since when, and the text is as it was. One at
  work, one that is done and an empty one are refused; one that failed can be given again.
- **`what_is_seen`** writes the notes and the code buffer as one text, as they are now: each block below what it is, one below the
  other, with the text of closed blocks and what is not saved, and code with its file and its lines. An answer says which block it
  answers, and code which task changed it. It says which block the agent
  is given. Every task and question has it, those that are asked in the code and those that go on from an answer too. It
  has 256 KiB at most. Where it would have more, the code buffer has the places of its blocks and no text, and where that is
  not enough the notes that are farthest from what is asked go, and it is said how many. Code whose file Git ignores, or whose
  rules cannot be told, is not in it. No tool gives it: an agent that connects by itself is not told of the notes. The block
  keeps how many bytes its agent was sent, and when (`Asking::sent`), for the store and the wire; no header shows it yet.


- **What is made on an exchange goes on from it.** `make_here` says on a question or a task which one it was made on
  (`Begins::From` with its number), or that it was made on a text, on code or in the code buffer (`Begins::Anew`). So a move
  changes nothing of it. When such a block is given and that one is not done, it goes on from what that one goes on from, and so
  on (`goes_on_from`); where none has a conversation it begins anew, and nobody waits. No person is shown the number and no agent
  is told of it. The agent goes on in a copy of that conversation, so two
  can go on from one answer at the same time, and one that fails leaves the earlier one as it was. It is told all that is seen
  now, as any other is, and so hears of an answer that the person changed.


- **A conversation can be gone**, as `claude` deletes old ones. `write_answers` then forgets the task and gives the block again at
  once, as one that begins anew (`give_anew`). The block says all along that an agent is at work.
  As the second one goes on from nothing it cannot be refused for that, so there is never a third. Where the second cannot
  start, as with 4 tasks at work, the block has failed and says why. One that the person stopped is open and is not given again.

- **`ask_from_code`** gives what a person asks for in the code, through `give_task`, and has it stand at the end of the notes, with
  where it was asked in its role. Where there are no notes yet it is the first block. What was given
  at no code has no place. The block came by itself and is no step: an undo in the notes is about what was done there.
- **A task says which block asks for it** (`Noted`, `in_block` on the wire). Both commands say it (`say_its_block`), and what a block
  says of itself is never used for that: an earlier run of the core may have left it, whose tasks had the same numbers.
- **`write_answers`** writes what became of each such task, once: the role says done, failed and why, or open again after
  a stop, and the answer is a block right behind the question, which it names (`of`), by the task's session. It is no step of
  the history, and no cursor moves. The end of a question that was taken out waits until an undo shows it, and once a save has
  forgotten it the answer is with the task. The thread `pass_tasks_on` of `src/main.rs` has it done after each news, before
  it tells the windows of the tasks (`tell_the_ends`), and so does an undo and a redo in the notes.

- **What a task changed is code of the task, behind its answer.** As the end is written, `review` is asked once what the session
  of the task changed (`changed_by`). The number goes on the block of the task, also where it failed or was stopped, and stays as
  it is when a person reviews the code. The code is shown behind the answer, or behind the task itself where there is none, each
  piece closed (`show_code_of`): the first 20 pieces of it, as the number has them all. A later task that changed the same lines
  has that block behind its own answer then, so no code is there twice. Code that a person put into the notes stays where they put
  it, with the marks of the change: only code that is `of` a task goes to another.
  No change is missed, as the end is written only after all events
  before it were followed (`take_the_end`). The thread that follows them looks for such an end once more as the core stops.
- **What an agent offered is kept with the question or the task** (`Asking::offered`), once its end is written and however it
  ended. `show_offered_here` shows it in the document `main`, from that block or from its answer, as often as it is asked. Nothing
  else shows it, and nothing waits for it.




- **One lock**, which the feature takes before all others, keeps two of these from running at once. It guards no value: all
  there is to know is in the document and in the list of `tasks`.
- **`save_notes`** saves the files of the blocks and no source file whose code is shown among them.
- **On the wire.** `open_flat_notes`, `make_block_here {at, what}` and `put_code_here {at, file, node, byte}`, which are answered
  as `add_block` is, `give_block
  {block}`, which is answered as `give_task` is, `show_offered {block}`, and `save_notes`, which is answered as `save_document`
  is. `open_notes` and `open_note_blocks`, of a window that would read the notes as one text or as nested blocks, are refused
  as `older_window`. `ask_question` has the fields of `give_task`, and its agent has only the tools that read. It is a
  request of its own, so that an older core refuses it: a field of `give_task` would go unread there, and the question
  would be a task that may change code. No tool and no command of the command line has them.



- **With 500 blocks** a key takes less than 1 ms, a move or closing one about 6 ms and a new block about 10 ms. A key takes no
  longer while the disk changes (`benches/notes.rs`), so the file of each block is held open. Old notes of 500 questions take
  2.6 s to become blocks, once.




## What `history` is, as built

The core that serves records what the code was, for good. A person asks for the versions of what is at the cursor, and brings
one of them back.

- **One fold and one line.** `follow_changes` takes the events of `workspace`, in order, through the *draft*: for each file,
  what the last change in line left of it and what the person has typed since. What comes out goes in a *line* in memory, and
  one thread has the store keep the changes of the line, one after the other.
- **A person's typing is one change, which stays open until something closes it.** A save does, and the saved text itself
  (typed and discarded is nothing), and an agent that changes, deletes or renames the file, as it goes on from what is typed.
  An agent's change is one at once, whether or not it is ever saved.
- **Nobody else goes on from typed text, so it goes in nowhere without a save.** With a person's delete, a discard and a
  change of the disk it is dropped. A person's rename moves the text in line, and what is typed goes along to the new path,
  where it is still open. So a new file that was never saved is in no change when it is renamed, and is made where it is
  saved.
- **What the disk did in one round of looks is one change by nobody** (`end_the_round`), of all the files, so that a function
  that moved between two of them can be followed. Any other change that goes in line closes it first, so the order is kept.
- **What is told of each file** is the text before and the text after. A file that is made comes from no file, and a deleted
  one goes to none. A rename is one change of two files. A file that was made and dropped, with nothing of it in line, was
  never there. `NotKnown` stands for what nobody can say, and then the store names nobody as the author: for a file that
  was held while it was not there, and for all the files at the start of the core (`note_the_held_files`).
- **By whom.** A change is by the person, by an agent (`who_is_session` of `agents`) or by nobody, as what the disk did always
  is. The port `CommittingPerson` says whose commits the folder would make. Without such a name every change is nobody's, an
  agent's too, as an agent works for somebody.
- **What is never handed in:** a file that Git ignores, one of which its rules cannot be told, one of a repository inside this
  one, one in `.sorcerer-ide/`, and a
  text of over 2 MB. Each path is judged by itself (`by_the_rules_of_git`), also where no file is any more. Of a rename from
  an ignored path the new file goes in with `NotKnown` before it: nobody is named for all of its text. A tracked file that
  matches a rule counts as ignored.
- **No text goes in unless its own path was judged as one that may be kept, also not as what was there before.** The paths
  that were left out are remembered (`LeftOut`). Once the rule is gone, the next change of such a path has `NotKnown` before
  it, and its deletion is dropped. So is the deletion of any file that the store does not have (`has` of `VersionStore`), as
  it would only bring in the text that went: a folder that is deleted with its own `.gitignore` leaves nothing behind.
- **A change is made ready once** (`record_the_next`): its files are judged, its id is drawn and the person is asked for. All
  of that stays with it in the line, so each try hands in the same, and a store knows by the id what it has already. Where
  the store cannot say which files it has, nothing is settled yet, and the change waits as after any failed try.
- **The first change is tried until it is kept or given up**, and the others wait behind it. After a try that failed the wait
  is 1 s, then twice as long each time, up to a minute. One that is refused, or that ended in a panic three times, leaves
  the line. A store that cannot be used before the next start ends the trying. Over 2,000 waiting changes the oldest is lost.
  `is_it_kept` gives the reason, which is the same for as long as nothing else is wrong, so it is said once.
- **The thread** (`record_the_history` of `src/main.rs`) begins once "serving" is printed. It notes what the held files are,
  waits for changes and records them. So no key, no save and no push waits for a write, which takes about 10 ms to 35 ms, and
  5 s where another program has the record. It says once on standard error that the history is not kept and why, and once
  that it is again.
- **At the end** (`RecordsUntilDropped`) what is in line is still tried for 5 seconds. The guard is dropped after the scope
  of the threads has ended, so every event was followed by then and the last save is in line. Nobody joins the thread: one
  that hangs in a write ends with the program, and what it wrote of that change with it. The reply to `stop` does not wait.
- **The store** is the record of the Leyline project, a Git dependency at a fixed commit (`sorcerer-leyline-record`, and no
  other of its crates). Only the adapters of `history` name it, and `spellbook check` finds any other. The adapter
  `LeylineVersions` turns `By` and `How` into Leyline's authors and causes. It opens the record at the first change, so a
  project where nothing changed has none, and asking whether it has a file (`has`) begins none either. The working trees of
  one repository have one record, and two cores may write in it.
- **Where the records are.** In the person's own folder for what programs keep, outside the repository:
  `~/Library/Application Support/leyline/records` on macOS, `$XDG_DATA_HOME/leyline/records` or
  `~/.local/share/leyline/records` on Linux, and `%LOCALAPPDATA%\leyline\records` on Windows. Or in the folder that
  `SORCERER_HISTORIES` names. Each record is a folder there, `<id>/`, with `record.db`, which has the texts, and
  `project.json`, by which the project is known again: its first commit, the paths of its working folders and the view of each.
  Beside them is the file `lock`. **One file is in the repository:** `leyline/record` in the Git folder that its worktrees
  share. Each line of it begins with the id of a record, and has no text of the project. No line is ever taken out.
  Each start of the program in a test or a benchmark goes
  through `tests/support/the_program.rs`, which sets the variable, and `tests/program_starts.rs` fails for a start past that
  file. Only the core that serves opens a record. The command line and the bridge for agents build the feature and record
  nothing.
- **How a history is deleted,** until there is a command: stop the core, look the id up in `leyline/record`, and remove that
  one folder ([the steps](../CONTRIBUTING.md#deleting-a-history)). The next change begins a new record under another id. A
  core that still serves would write the last text of a file again, as what was there before its next change.
- **The locks.** The draft's is taken before those of `documents` and `workspace`, never after, and changes go in line while it
  is held. The line's is taken last, and nothing is called under it. Neither is held while the store writes or is read, or
  Git is asked. `bring_back` holds the draft's from its edit until the draft knows of that, so nobody follows the edit
  before. As any edit does, that one first looks at its file on the disk. So this one file can be read under the lock, and
  parsed, where another program has changed it. No typing waits for this lock.

What can go wrong with it, how it is read, and how a version comes back:

- **What can be lost or wrong.** A crash loses the line. The next change of the file has the text before it, so the store
  finds the gap and names nobody for it. Typed text that is not saved is in no version, unless an agent went on from it or an
  old version came back into the file. That is so also
  where another program happened to write the same: the look that finds that tells nobody, and a later change of the disk goes
  on from the text before. A
  discard back to a text that was saved so goes in line only with the next change of the file. A file that is deleted while
  nobody holds it stays in the store as it was until its next change.
- **What may go in though it was ignored once.** The rules are asked when a change is made ready. So a text goes in as what
  was there before where the history first hears of the file after its rule went, and a change that was still in line as the
  rule went, or that fell out of the line, is judged by the rules of that later moment or not at all. And a rule with braces,
  such as `{a,b}.key`, is read as a choice, where Git takes the braces as they stand: the file `{a,b}.key` is then kept.
- **Two queries read it.** `versions_at` gives the versions of the smallest definition around a place, the newest first: when,
  who, how it came to be, how many lines came and went, where it was before, and whether that is a guess. `version_lines`
  gives the whole text of one version, each line with whether it is new, gone or as before, 2,000 lines at most and 1,000
  characters of each. The place is the cursor in a block (`bytes_in_file` of `documents` takes it to the file) or a line of a
  file. In no definition, and in a file that does not parse, it is the file itself.
- **They look at the text of now, and nothing private goes along.** The definitions are cut by Leyline's rules, through the
  port `DefinitionNames`, as the store has them by those names. Where the text of now is in no version the answer says so
  (`TextNow`), with the counts, and whether the file is unsaved or its change is still in line. The text itself is not in it.
- **A name with a number is not taken at its word.** The second `fn now` of a file is `now#2` in the store, and `now` in the
  text once the first one is taken out and not saved. So where a name is there more than once in one of the two texts the
  definitions are matched by their text (`found_in`), and what cannot be told that way is said and not guessed.
- **What has no history says why, in words for a person:** a file that Git ignores now, whatever was kept of it before; the
  editor's own files; a definition that is new or was renamed and not saved; a store that cannot be read. A version from
  before a rename whose old path is ignored now is left out, and `version_lines` refuses it as it does one that is not there.
  The one after it goes on from what is not shown (`Before::NotShown`): it has no counts and no line that is new, as nobody
  is to be named for lines that they did not write.
- **They wait for no write.** The adapter `LeylineReading` has a connection of its own to the record, and SQLite lets a reader
  go on beside a writer. Only to open it can take long: 5 s where another program holds the record just then, and up to 2 s
  while our own thread records a change of 60 long files. So a thread of its own opens it (`record_opening.rs`), who asks
  waits 100 ms at most, and then the answer says that it is in use just now. There is one opening at a time: the next
  question takes up the one that goes on, and the end of the core does not wait for it. An opening whose record is deleted
  meanwhile may begin an empty one, and else a question begins none. Once one text of an answer could not be read no other one
  is tried, and the versions after it have no counts.
- **What an answer takes.** For a file of 6,000 lines with 100 versions about 40 ms, most of it for the
  cut of the two texts into definitions, which run at the same time; the lines of a version of that file take 2 ms. Counts are
  left out for texts of over 1,000 lines, and for the oldest versions once 20,000 lines were read. Rare cases take longer, and
  an edit that is typed right after waits for them too: 150 ms for 1,000 versions, 160 ms for 100 versions of one line of
  1.9 MB, 185 ms for a file of 48,000 lines that is not saved, and 75 ms where the person has 300 other histories.
- **One command brings a version back** (`bring_back`). It puts the whole text of a version in the place of the definition,
  as an edit by the person through `type_in_files` of `documents`: one group, so one undo takes it back, and nothing is
  saved. Only the lines that are other are typed, with the line ends of the file. The indentation comes as it was then.
- **It is refused where the person decided on another text.** `versions_at` gives `seen`, the hash of the definition as it
  was read, and the command finds the definition again by its place and compares. So a definition that somebody changed,
  renamed or took out since is refused as `ChangedSinceRead`, and no other one is ever typed over. An edit elsewhere in the
  file does no harm. A version at which the definition was deleted has no text to bring back, and a file that Git ignores
  now is refused as in the queries. For a whole file it is the file's text. A version from when the definition was in another
  file or had another name comes to where the definition is now.
- **A version that came back names the one it came from** (`How::BroughtBack`). The draft knows by the number of the change
  that it was one (`was_brought_back`). What was typed before it goes in line first, as a change of its own, though it was
  not saved. Then the text that came back is one change at once, and the save after it adds none.
- **Who may ask.** The window (`History`, `VersionLines` and `BringBack` of the protocol) and, to read, the command line
  (`history <file>:<line>`). No tool of an agent gives any of it, and no command of the command line brings a version back.

## What `definitions` is, as built

The rules behind it are in section 1 of [the design](superpowers/specs/2026-12-29-find-and-open-anything-design.md).

- **`definitions`** holds the list of the repository that a person searches: each file in path order, and for each its
  text, its definitions with their long names (`FixedClock::now`) and the mark that it had just before it was read. It is
  a value behind one lock (`SharedList`), which is held to take that value or to swap another in, and for nothing else: a
  search goes on with the value it took. The list is in memory alone, so it takes as many bytes as the repository has text.
- **`read_the_repository`** brings it up to date. It lists the files and swaps their paths in, asks each for its mark
  (`file_mark` of `workspace`) and reads those that have another one (`text_and_definitions`), 256 files at a time, and
  swaps each part in. So only what changed is read, whatever changed it, and nobody has to say what that was: a key, an
  agent or another program. The mark is asked for before the file is read, so a file that changes meanwhile is read again
  by the next reading, and the text, its version and the definitions are all of one read. A file that does not parse now
  keeps the definitions that it was last read with, as a person who types has it broken for a moment: one of them is
  refused while it is broken, in the core's own words, and is right again once it is mended. The reading tells its caller
  of other files and of other definitions, and with nothing new it tells nothing. A text over 2 MB is not parsed, and a
  language that has no definitions never is. A file over 16 MB, by the length in its mark, is listed as a file only: no
  byte of it is read. The port `Workers` does many files at once, on half of the machine's threads. A file whose reading
  panics, or that the disk cannot give, ends alone: it keeps what is known of it, `find` names it in `not_read`, and each
  reading tries it again.
- **`find`** gives the best 50 rows for what was typed, with the letters that matched. A name is gone through once for a
  word, in all five ways at once (`fit.rs`), and the letters are looked for only in the 50 rows that are given. A search
  and a reading take no command lock, so no key waits for them, but for the lock of the open files, which each takes
  only to have one of them. Among 200,000 definitions a search takes 18 ms at most, and `benches/find.rs` holds it to
  50 ms ([the measurements](measurements/2026-12-30-find.md)). **Known limits:** a line of many words takes longer, and
  what is typed meanwhile waits for it; a pasted line may be of any length; and a name in another Unicode form than the
  typed one is not found.
- **A file that Git ignores is found by its path and by nothing else.** Each reading takes the paths of `every_file`, and
  keeps the ignored ones apart from the files that it reads. So no ignored file is read, and none has a definition or a
  line. For a person `find` for `files` gives them below every other file, each row with `ignored`, and the window draws
  them fainter. The file whose whole path is typed is always the first row, once (`file_to_git`). That is the way to a file
  in `target/`, which is not listed. An agent's `find` is given none of them (`IgnoredFiles::LeftOut`).
- **`find` for `lines`** gives the first 200 lines that have the typed text, by the rules of `/` and by the same code
  (`kernel/sought.rs`): in the order of the files and then of their lines (`lines_found.rs`). A row has the line's number,
  200 characters of it at most with the first match in sight, the version and the byte of that match, and the smallest
  definition around it. The definitions of a file are kept with the version of the text that they were read from, and a
  line is in one only where that is its own version. So a line of a file that does not parse now is in none. The `Workers`
  search many files at once, and a file is passed over only when it is behind the one that has the row 201, so the rows
  are the same whichever worker ends first. All texts are in memory, so there is no index: in 10,000 files of 10 KB a
  search takes 5 ms at most ([the measurements](measurements/2026-12-30-find-lines.md)).
- **When it reads.** A new list has a reading due. `ask_for_a_reading` makes one due, and `wait_for_a_reading` blocks the
  one thread that reads until one is. Two that ask before it begins get one. `end_readings` ends both. In the program that
  thread is `read_when_asked` of `src/main.rs`. The first reading waits for nobody, and "serving" is printed before it.
  After that only two things ask for one: a window's `look_at_the_disk`, which does not wait for it, and an agent's `find`
  and `search`. So a build that writes many files starts none. The two tools call `wait_for_a_new_reading`, which asks for
  a reading and waits until one that began after the call has ended, done or not. The one that goes on may have passed by a
  file that the agent has just written, so its end is not enough. A reading takes only the files whose mark is another. It
  takes a held file as it is held, so before that the tools call `wait_for_a_new_look` of `workspace`, which has every held
  file looked at on the disk: another program, such as `cargo fmt`, may have written one a moment ago. No
  key and no reply to a window waits. A guard calls `end_readings` once `serve` has returned: the reading ends at its next
  part, and nobody waits any more.
- **On the wire.** `{"ask":"find","what":"definitions","typed":"now clock"}` gives `found`: the rows, whether there are
  `more` than those, and whether they are `complete`, which is false until the first reading has ended. The push
  `{"push":"list_read","what":"files"}` goes to every connection that watches, once another list is there. The one for
  `definitions` says that the lines may be others too, and `lines` is never told. The list is swapped in before the push
  is made, and a push waits behind the reply that is being made. So whoever searched the list before hears of the new one
  after the answer, and asks again. When the files cannot be listed the first time, that is told as well, and the next
  search says why. No command of the command line searches.
- **What is inside a folder or a file, on the wire.** `{"ask":"inside","folders":["","src"],"files":["src/lib.rs"]}` is
  asked by a window that shows a tree. It gives what is in each folder and no deeper (`folder` of `workspace`), and what
  is defined in each file with the node that `add_block` takes. A file whose mark is that of the last reading is answered
  from the list of the repository (`definitions_as_read`), so nothing is read or parsed again for a tree that opens again.
  Any other is parsed for the reply (`definitions_in`), and no reply waits for a reading. A file of a language without
  definitions and one over 2 MB say `has_none`, and no byte of them is read. A path that is gone or refused says so for
  itself, so one that went does not hide the others. Only more than 256 paths are refused as a whole. **One reply is a
  moment's work.** The core answers the folders and then the files until it has parsed 200,000 bytes, which is about
  20 ms, and always one path at least. Each entry and each definition counts as 10 bytes. What it has not come to is not
  in the reply: it is still due, and is asked for again. One file of nearly 2 MB takes its 155 ms where it changed since
  the reading. It is answered with no command lock and changes nothing.

## The view and the window

Two more crates sit beside the core, in the same Cargo workspace. They rest on the core as a
library (for its message types, for the kernel's matching of a text that is looked for and its making of a text from words,
and to build one in memory
for the view's tests); the core never names them.


- **The view's one rule: no I/O outside `view/src/link/`.** Everything else in the view takes its
  input as a value and gives a frame as a value: there is no toolkit type in it and no clock
  read; the only threads it starts are the in-process core's, inside the link. `spellbook check`
  finds the I/O (`view-does-no-io`) and any name of the toolkit
  (`toolkit-only-in-the-window-core` and `-view`).
- **`sorcerer-ide-view`.** `View` takes `Input` (a line from the core, a link that closed or
  opened, a key, a click, a drag, the wheel, the text of an input method, what the clipboard holds, a new
  size, that the window became the active one, the colors of a long block) and gives a `Frame`: the
  visible rows as runs of text in a
  color, the columns
  selected in each row and those of each match of a search, the cursor (row, column and shape, or none), the open
  composition, what a begun
  sequence of keys has typed, the key list and the prompt when open, the list to add from or that of the document's
  lines when one is open
  (at most 10 rows, those around the chosen one; the key list is not shown with it), the panel in place of the rows
  when one is open, the tree beside them when it is (`Frame::side`), the start page of an empty document, and the status
  row. It
  gives the core's next request (`next_request`), and
  beside the frame **effects** (`next_effect`): what only the window can do, which is to put a text on
  the system clipboard (`ToClipboard`: every copy, and what is taken out, goes there), to read it
  (`ReadClipboard`: every paste asks, and waits until the
  window has said what it holds), to close the window, and to work out the colors of a long block while
  the keys go on (`ColorBlock`). Its parts:
  - the **copy** (`copy.rs`: it applies the changes the core pushes, and takes what it tells of the list of the
    blocks, each in the order of their numbers, and has the document read again when one is missing). It works
    out by itself whether a block is
    unsaved, from the version on the disk. That version is not known where the block came unsaved in the
    document and nobody has saved it since. An agent's change then leaves the mark as it is. A person's may
    be an undo back to the saved text, so the document is read again once, 250 ms later
    (`Input::AMomentPassed`). The **layout** (`layout.rs`: rows from
    blocks, a header row for each block and a gap before the header of every block but the first, only the
    visible rows made, a line longer than the window on several (`selections/row_starts.rs`), broken after a blank
    where there is one, and in code hung two columns further in than the line, a tab drawn
    as spaces up to the next multiple of 4 columns, a `\r` before a line end not drawn) and the
    **scroll** (`scroll.rs`) are held with the copy by `shown_document.rs`. The first row of the window is
    always the header of the block that the top row belongs to (a gap belongs to the block above it), and the
    rows below it are those from the one after the top on. So text is seen only below the top row, and a
    header stays in sight while its block is scrolled. The window tells how many columns fit (`Input::Width`). A new
    width leaves the row of the cursor as far down the window as it was, or with the cursor out of sight the first row
    of text, and counts as no scrolling. The next width or height holds on to that same place (`HeldPlace`) until the
    text, the cursor or the window has moved otherwise, so a drag there and back shows the same rows again. The column
    that `j` goes by is then the one where the cursor is drawn now. Until a width is told each line has one row. Each
    block is drawn without its
    **hidden indentation**, the run of blanks that all its lines with text shared when it came
    (`selections/hidden_indent.rs`); what is typed here does not change it, and a text from elsewhere has it
    worked out again. The **color** (`color/`: the
    grammars' own highlight queries, with more rules for Rust in `rust_highlights.scm`, as its grammar's own
    tell too few kinds of code apart; behind a trait; worked out once for each version of a block's
    text; a file over 512 KiB is shown uncolored). A block under 16 KiB is colored at once. A longer one is
    shown at once in the colors it had, moved over the edit (`carried.rs`), and the view asks for its own
    with the effect `ColorBlock`. It takes the answer (`Input::Colored`) if the block is still of that file,
    at that version and on those lines, and the spans fit its text. Answers may come in any order;
  - the **selections** (`selections/`): a position is a block and a byte, a selection an anchor and
    a head (`selection.rs`, `selection_set.rs`), and the targets of a motion (`targets.rs`,
    `words.rs`) and the objects (`objects.rs`, `pair_objects.rs`) are pure functions of the text,
    which also say what an operator takes from them. A position is in the file's text. A line has two
    places where it begins (`text.rs`): its start, which whole lines are taken by, and its left edge behind the
    hidden indentation, which columns count from and which motions and objects do not pass. Movement is by
    `char`, not by grapheme. A block keeps where each of its rows begins beside where each line does, and works both
    out again with each change of its text. A byte is on one row, the one that begins with it, and the blanks that a row
    hangs by are no text (`row_of_text.rs`). `up`, `down` and half a window go by rows. With a count, behind an operator
    and with whole lines selected `up` and `down` go by lines of the file (`Steps` in `targets.rs`), as those are what is
    acted on. All other targets are of the text, however it is broken.
    `indentation.rs` has the one rule for how deep a new line begins, and how wide a
    level is in a block: it goes by the drawn lines above and by brackets, not by a syntax tree, as the code
    does not parse while a line is broken, and no other file knows what a language has to do with it. The layout
    keeps the level beside the hidden indentation, and as long. A
    change that somebody else made leaves each selection on its text (`following.rs`), and so does a change
    of which blocks there are (`through_the_list.rs`);
  - the **actions** (`actions/`): an action is a value with a text form (`move next_word_start`),
    the registry says what each does and needs (`registry.rs`), and `run.rs` runs it. A key is bound to a
    **row** of them, which pauses at one that asks the core for something and goes on with the answer
    (`row.rs`). `typing.rs`, `operators.rs`, `shifting.rs` and `pasting.rs` work out the edits of the actions
    that change text, as plain values (`edits.rs`), and `last_line.rs` keeps a line to type on at a text's
    end. A shift of whole lines leaves what is selected on its text, so that it can be shifted again. They
    say the edit of the text as it is drawn, and `in_the_file.rs` turns it into the edit of the file, in one
    place for all of them: a line with text gets the hidden indentation, and a line with nothing drawn on it
    stays empty. An edit from one block into the next is one edit where the two are neighbors in the file, and
    leaves one line of the two; with more of the file between them it is two (`over_blocks.rs`). Copied text goes
    without the hidden indentation. Only actions that work are in the registry;
  - **what an agent at work does** (`progress.rs`, `below.rs`, `doing.rs`, `clock.rs`): below a question or a task that is at work
    stands one line, such as `reading src/clock.rs`, or the words so far. These are rows of no block: no cursor goes there and
    nothing copies them. The words are made into a text by the kernel (`words.rs`), as the core does with the answer, and are laid
    out as a block, so that no row moves when that comes. They stay until it is there. A task that failed or was stopped has
    nothing there, and a closed block shows its header alone. What comes leaves the row of the cursor where it is, or with the
    cursor out of sight the first row seen. Half a window goes through the words as through any text. The cursor stays behind at
    the question, and comes along once text is in sight again (`heads_after_a_half_window`). With the cursor out of sight half a
    window goes on from what is seen, in any text. A click on these rows gives the pane the keys and moves nothing, and a drag from
    there selects nothing. The header says how long the agent works (`0:04`), and the status row the time of the
    one that began first. The window tells the time (`Input::TimeIs`); until it has, no clock is shown;

  - the **keys** (`keys/`): a **mapping** is a TOML file of layers, each with a condition, bindings
    and settings (`read_mapping.rs` reads and checks it whole, `mapping.rs`, `condition.rs`). A key
    is its typed character, or its name with modifiers (`key.rs`). `lookup.rs` finds the action of
    a sequence of keys through the layers (the later first, five rules, one default). The settings
    of the layers in force (`cursor`, `rests`, `selection`, `move`, `typed`) say what the editor's
    cursor and selections are and whether a typed character goes into the text, so that the visual modes
    and the one that types are rows and settings, not code
    (`settings_in_force.rs`). `key_list.rs` lists the bindings that could be reached; while the list
    is open the view works it out after each input, not for each frame. The built-in mapping is
    `vim.toml`, named in `built_in.rs` and nowhere else; `mapping_at_start.rs` takes a person's own
    mapping when there is one, or sets it aside whole, with the first fault as a notice;
  - what waits and what is held: `waiting.rs` (a count, whether a register was named, and an operator with the rest
    of the row it stands in; counts multiply), `register.rs` (the text last copied here and whether it was
    lines, which the clipboard does not say; `"+` and `""` are names of the clipboard, and there are no more
    registers), `view/pasting.rs` (what goes to the clipboard and comes from it: `paste` puts it in by the
    rules of `p`, and `insert_clipboard` has the row go on with an `insert_text` of it, so that `cmd-v` is
    typed text and has no rules of its own),
    `context.rs` (the mapping's contexts and the editor's own: `waiting`, which is `nothing`, `copy`,
    `delete`, `change`, `shift_right` or `shift_left`, and `count`, `register`, `prompt`, which is `closed`, `open`
    or `question`, `list`, and `panel`, which is `closed`, `review` or `tree`), `prompt.rs`, `question.rs`,
    `composition.rs` (text of the input
    method that is not typed yet), `pointed.rs` (where the pointer or the wheel was, while its actions
    run), `key_target.rs` (which block the keys in line were typed for) and `effect.rs`;
  - the **changes** (`changes.rs`): which edits are one undo, what `repeat` does again, and the
    **given indents**. `break_line`, `open_line` and a `change` of whole lines give the new line the
    indentation that `selections/indentation.rs` says. While nobody has typed after such an indent it is
    given, and it goes out again when the change closes or no cursor is on its line, so that no line of
    blanks is left (`view/given_indents.rs`);
  - the **view** itself (`view/`): `the_view.rs` (the value, the input it takes, the line),
    `from_core.rs` (replies, changes and a closed link), `for_actions.rs`, `operators.rs`, `pasting.rs`,
    `searching.rs`, `listing_lines.rs`, `making_a_file.rs`, `deleting.rs`, `reviewing.rs`, `browsing.rs`, `past.rs` and
    `whole_file.rs` (what the
    actions have it do), `panels.rs` (which panel is open, and the columns that it leaves for the text), `starting.rs`
    (the page of an empty document), `composing.rs` and `given_indents.rs`;
  - the **link** (`link/`), the one place that does I/O: `CoreLink` is the trait, and gives replies
    and pushes in the order the core sent them; `SocketCoreLink` speaks to the core's socket,
    `InProcessCoreLink` to a core built `in_memory()` in the same process (`InProcessCore` owns its
    four threads: one serves, one follows, pushes, settles and looks at changed files, one tells of the tasks and one
    reads the definitions, as `src/main.rs` does), and `find_core` and `settle` find the repository's socket and make the
    opening exchange.
    `own_files.rs` finds a file that a person wrote for the program, their mapping (`keys.toml`) or the settings of
    the window (`window.toml`), in the folder `sorcerer-ide` of
    `$XDG_CONFIG_HOME`, else `~/.config`, on Windows of `%APPDATA%`, and reads it; reading a mapping
    or the settings from text is pure.


  The opening exchange is `watch`, `nodes` of the file asked for, `add_block`, `document_text`; the view waits
  for the core's document first. The document is read at the end because the reply to `add_block` has the
  block and not its place among the others. Where the document has a block of the file, nothing is added,
  and the first time the window opens its cursor goes to the first such block that shows its text. With no
  file asked for, the document is shown as it is. A refusal is shown with its text in the status row, and the
  window still opens.

  **A block is added from a list, and the list is the prompt with rows under it.** `add_to_document` opens a
  prompt whose line narrows the rows (`choosing.rs`, `narrowed.rs`): the files of the repository, then the
  nodes of the one that was accepted. The editor's own context `list` is then `open`. A typed character, a
  composition and a begun sequence go into the line as in any prompt, so what a person's mapping binds in
  the prompt holds in the list too. `prompt_accept` takes the chosen row, and `prompt_cancel` or
  `prompt_delete_back` on an empty line goes back from the nodes to the files and then closes. A node that a
  block is in or around is marked `(in the document)`. A refusal closes the list and is said. A node that is chosen is
  added below the block with the first head, or at the bottom where there is no cursor. The document is read once, and
  the cursor is where the reply says that the text begins, in the new block or in the one that showed it. This is a
  jump, so nothing slides. `remove_from_document` takes out the block that the cursor is in, and the document is read once
  again. `remove_all_from_document` takes out all of them, and the undo of it puts the cursor at the top. Keys pressed
  while any of these is awaited are taken after it, in order; those typed for a block
  that does not come, or behind a refusal, edit nothing.

  **One key shows the whole file, and the same key the blocks of before.** `whole_file` asks `add_block` for the file of
  the block that the cursor is in, and in a block that is a whole file it asks `shrink_block` (`whole_file_step.rs`,
  `view/whole_file.rs`). The cursor stays on its line of the file, as many bytes into it, and as far below the top of the
  window as it was, or as near to that as the rows allow. All of that is noted as the key is pressed and looked for in the
  document that is read after the answer, and it counts as no scrolling, so nothing slides. Where no block that came back
  has the line, the cursor goes to the first of them, and where there is nothing to go back to that is said and nothing
  changes.

  **A window has two views, and shows one or both side by side.** `view/src/buffers.rs` holds the view of the document
  `main` and that of the notes, each on a connection of its own, and says which has the keys. So the notes hear of an
  answer, and the code of a change, also while the other has the keys. `other_buffer`, `to_the_code` and `to_the_notes`
  leave the rest of their row and the keys behind it to the other view (`view/going_over.rs`), and what was copied goes
  along. `both_panes` opens and closes the second pane. Neither view reads the other's state. The context `buffer` is
  `code` or `notes`, and the mapping has a layer for the notes. They are saved as they are left, where something in them is
  unsaved (`save_notes`), and code that they show is not: only the save key saves that. Nothing waits for that save, and only
  a refusal of it is said.

  **What was sent is to read.** The view tells from the role of a block whether its text is kept as it is
  (`is_kept_as_it_is`), and asks the core for no edit there: the row ends, and the status row says why
  (`view/kept_as_it_is.rs`). Before each key is looked up the context `text` is set to `to_read`, `to_change` or `closed` by the
  block that the cursor is in. The mapping has a layer for `to_read`, where `i`, `a`, `I`, `A`, `o` and `O` begin a text below the
  exchange, also where the block is closed. A cursor that would be a block is hollow there (`CursorShape::Hollow`), which no
  mapping asks for.



  **The columns of the window are shared out in that one place** (`Buffers::share_the_columns`). The window tells how many
  it has. Two panes take two of them for what is between, and the code gets half of the rest, rounded down: 59 of 121, and
  the notes 60. Each view breaks its lines and scrolls by its own number. A pane has 40 columns at least. A window opens with
  both (`Buffers::open_with_both`), the keys in the code, or with the code alone where it has fewer than 82, and nothing is
  said of that. Where a key asked for both (`both_panes`) a window of fewer says why it shows one. Either has two
  once it is wide enough. A click in the pane without the keys
  (`go_by_a_click`) gives it the keys first, and what was begun in the other one is given up. The wheel goes to the pane
  under the pointer.

  **No panel is seen without the keys.** The review and the tree are panels of the code's view, and stay in its pane.
  Whatever gives the notes the keys, a key or a click, closes an open one, and lets go of what is still in line for its
  rows. So does an answer that opens one after the click (`Buffers::close_a_panel_without_the_keys`). `both_panes` leaves
  the keys and the panel where they are, and so does the wheel over the notes.

  **A block of the notes is made, given and read where it stands** (`view/noting.rs`). `insert_note`, `insert_question` and
  `insert_task` ask the core for a block, and what is typed meanwhile is for it. Its header says what it is and how far its agent
  is (`role_header.rs`). `delete_back` in an empty one takes it out, as a line would go, and the cursor is at the end of the one
  above. `give_block` waits only until the core has started the agent; the state and the answer come as changes of the list,
  like any other, and no cursor moves. On a question or a task that is done it first shows what the agent offers, where it offers
  anything. Else a task hands `code_of_task` to
  the view of the code, which goes to the first change to review that the task's agent made. Where there is none, a task
  that was given in the code leads to the place it was given at, and any other to the first block that its
  agent brought and that is still shown. A question leads to the place in the code that it was asked at (`code_at`), as does a
  task of an earlier run of the core. One with no place says that its answer is below it. On code it goes to that code in the
  code buffer, with the cursor on the same line: in the block that shows it, or in a new one at the bottom.


  **Code comes to where the person looks for it.** `find_definition` and the other lists, a file that is there already and a row
  of the tree all ask for a block through `View::ask_to_show`. In the code that is `add_block`, below the block with the cursor,
  and in the notes `put_code_here`, where the core says the place. What is typed behind `enter` is for the new block in both.
  The built-in mapping has `space a` find for the pane that it is pressed in; `space f`, `space e`, `space n` and `space s p` go
  to the code first.


  **A block is moved and closed where it stands.** `move_block` with `up` or `down` and `fold` ask the core for it
  (`arrange_step.rs`): a move takes the whole exchange along, and `fold` closes or opens one block. The document is read again
  after the answer, as after a block was taken out, so a key pressed behind one finds the new order. The undo of a move is read
  so too, where its list has not come yet. The cursor stays on its character, or is on the header of a block that it closed. At
  the end of the list the status row says so. A closed block has `▸` at the end of its header.


  **A closed block is one row.** To all that reads positions it is an empty text whose one row is that of its header
  (`Shown::ItsHeaderAlone` in `selections/text.rs`), so the cursor can be on the header, `up` and `down` take it as one row, and
  nothing in it is selected, copied, found or changed. The copy has its text all along, so opening it never waits. Only the
  layout knows that the row is a header's, also where that is the top row of the window. Before each key the context `text` is
  `closed` in one that can be typed in: the mapping has `i` and its like open it first. Any other edit there is refused with
  the key that opens it, and `give_block` opens it and does no more.

  **What an agent offers is shown by `give_block`.** The header of an answer says `3 places`, or that of the question or the task
  where there is no answer (`places_told_on` in `role_header.rs`). From any of them `show_offered` goes to the code, asks the core
  to show the places, and lands on the line of the first. The status row says how many are gone by then. A task that changed
  something and has an answer leads to its first change, and its answer to the places. One that failed or was stopped tells of
  no places, as `give_block` gives it again.


  **A question is asked in the code as a task is given there.** `ask_question` opens the prompt of `give_task` with another
  label, and its agent has only the tools that read. As nothing in the code shows that such a question is over, the status
  row does: `task 3 answered: space p`, or `space r` where no notes have it. It says so until the person goes there, or
  comes back from the notes where they were as it came (`tasks.rs`).

  **A core can be older than the window**, as it goes on serving when another program is installed. It refuses a request
  that it does not know as `bad_message` and goes on. For each such request, whichever it is, the view says that the core is
  older and is to be restarted (`older_core.rs`). It asks no second time by itself, and the line of a prompt stays. So what an
  older core would do wrongly has a request of its own, and is no field that it would leave unread.

  **The core is told which block the cursor is in, and no key waits for that** (`cursor_told.rs`). Where it is another one
  than was told last, `next_word_of_the_cursor` gives the request `cursor_in`, once, and each new connection is told anew.
  It goes before the next request, so before an edit typed after the move, and only while no other answer is awaited. The
  next request goes right behind it: the replies come in the order of the requests, so the first is to the word. `settled`
  does not count it, so the window does not wait for it as for an echo. No answer to it is said to the person. A core that
  does not know the request is told nothing more on that connection.

  **What is marked under the cursor is decided on there** (`view/deciding_here.rs`). `keep_here` and `take_back_here` note
  the marks of the lines and the last change of the text as the key is pressed, ask the core for the list, and accept or
  reject the hunks that these marks stand for, each as a row of its own: a hunk on the wire has the `seen` that such a row
  has. Where the file has another change by then, nothing is decided and that is said. Nor is anything where one of the
  hunks has a new line in no block shown, as changes on touching lines are one hunk, and it may go on into the next
  function. A file that an agent made is decided on as a whole, where blocks show all of it. To reject it is to delete it,
  so the person is asked first. Shown in part, or marked together with something else to reject, it is for the panel.

  **The header of a block with a role says what it is** (`role_header.rs`): `■ task  done 12-31 15:52 · 2 changed`. The number
  is how many definitions and files the agent changed, and it is there whatever became of the task. Code among the notes has
  its file and its first line: `code  src/clock.rs  fn now(&self) -> SystemTime {`.


  **What is found in the repository follows from the line that is typed.** `find_definition` and `find_file` open the
  same prompt with another list under it (`finding.rs` has the value, `view/finding.rs` what the view does with it). The
  list knows the line that its rows are of. While that is not the line in the prompt, the rows are due, and the next
  request that nothing else goes before is a `find` for the line as it is at that moment. So of `n`, `o` and `w` typed
  fast there are two searches at most, and there is none to take back. The old rows stay until others come. No letter
  waits for the core; a key that takes or chooses a row waits until the rows are of its line. The push `list_read` makes
  the rows due as well, but no key waits for that: `enter` takes the row that is shown as chosen, with the file and the
  node it carries, and the core refuses a node that changed. The core is told to look at the disk when the list opens and
  when a row was refused.
  Where no row is chosen, none is drawn as the chosen one. It is so where there is no row, while the rows are not
  `complete`, and where the chosen row went. A key can choose one then; otherwise the first is once all rows are there: of
  another line, or of the same in a later answer. A chosen row stays chosen when other rows come. Of two that look the
  same it is the second still if it was, and it went if there are more or fewer of them now.
  `prompt_accept` adds as from the other list, but the prompt stays open until the block has come. A refusal is said in a
  row below the others, and the line stays, so that the person can choose again. A refused search is said there too, and
  its line then has no rows: only another line or a push has the core asked again. After each of these, and after an
  `enter` with nothing chosen, the keys in line behind it are let go: they were for the block. A search that is refused
  while a block is awaited lets go of nothing. The marked letters have the color of a match, over the list's own ground.

  **A line of the repository is found in the same list.** `find_text` opens it for the kind `lines`, and all of the above
  holds. A row carries the place of its first match, as a byte and the version of the text that it was found in.
  `prompt_accept` sends that place along, so the cursor lands on the match, and the core refuses it where the text is
  another by now. The core reads the texts and the definitions together, so a `list_read` of `definitions` makes these
  rows due too. Once the place is shown the view goes on as if a search had been accepted with the typed text: its
  matches are marked and `n` goes to the next. Where the place is refused, the text of the last search stays. The list
  says so where the core has found more lines than it gave, and where no line has the text; of a refused search it says
  neither.

  **A new file is one more line in the prompt.** `new_file` opens the prompt with the folder of the file at the first
  cursor (`view/making_a_file.rs`). `prompt_accept` sends `create_file` with no text, and `add_block` for the whole file
  once that is answered. A refusal because the file is there already goes the same way on, so a file that somebody else
  made, and one whose block was refused a moment ago, need no case of their own, and nobody remembers what was made. The
  prompt stays open until the block has come, as for what is found: any other refusal, of either request, is said in the
  row above the line, and the keys in line behind it are let go. So they are behind a line that names no file, for which
  nothing is asked. The core writes the file with the next save of the document. **Known limit:** a file that was made
  and whose block did not come, as it was refused or the link closed, stays in the core with no text until its block is
  added or `sorcerer-ide discard` drops it: `escape` does not take it back, and a save of the document passes it over.

  **Whatever opens a prompt gives up an operator that waits, and then opens it** (`ToAnOperator` in `actions/run.rs`).
  What is typed after `d /` or `d space n` is for the line. Run as commands it would change the code.

    **A pane with no block has a page that says what it is for.** It is `Frame::start_page` (`start_page.rs`), and there are
  no rows and no cursor beside it. Both pages have the same rows, so that they are level side by side: a drawing with stars, a
  greeting, what the pane is for and six keys, each in the middle of the page. The code has a hat under a sky, and the notes a
  spellbook that sparks climb out of. It shows while the document
  has been read and has no block, but not behind a panel (`view/starting.rs`), so nothing opens it and nothing closes it. The
  notes count as read once `open_note_blocks` is answered: notes that are on their way show no page first. The page names the
  key that the mapping in force has for each of a few actions when nothing has been pressed, or `:find_file` where there is
  none, and for the other pane the key that leads there from one pane or from two. What the pane is for stands back where
  that does not have the keys. Where the page stands follows from the height of the window alone: a list that opens covers
  its end and does not move it. In a window too low for all of it both have it without the drawing. It has 40 columns at most
  with the built-in mapping, as the narrowest pane. On the page of the notes `first_note` makes the first one. With a block
  there it cannot run, so its keys, `i`, `a` and `o`, do what they do in any text.

  **On the start page an instruction is about no code** (`AboutWhat::NoCode`). `give_task` and `ask_question` open the
  same prompt there, `task: ` or `question: `, and `prompt_accept` sends `give_at_no_code`. It stays about no code when a
  block comes while it is typed. The page stays until the first block is there, whose first letter has the cursor then.
  With blocks and no cursor in them there is still nothing to give a task for.

  **Deleting a definition is a question that one key answers.** `delete_definition` asks the core for the definition
  at the first cursor (`view/deleting.rs`). A file that is still being read, or a text that is not there any more, is
  asked about 3 times in all, the second after a reading of the document. The answer opens the question
  (`question.rs`, which also has what a yes does: the review panel asks in the same way), which stands in the status row
  before anything else there is to say, and the context `prompt` is
  then `question`. One that shares a line with other code cannot be deleted, so the row says that and nothing is
  asked. While it is open only `answer_yes`, `cancel` and the wheel run: whatever else a key or a click is
  bound to, it is `cancel`. Every question opens in one place, `open_the_question`, which lets go of all that was pressed
  before the question was there. A push or a reading leaves it
  open, as the core refuses a definition that changed; the close of the connection closes it. `answer_yes` sends the
  node that was named, with the hash of its lines. Until the answer comes what the core tells is passed over, and the
  document is read after it, so the cursor is at one place whatever comes first: on the nearest line of the file, else
  in the block that took the place. A redo that leaves the cursor's block blank reads the document too. An undo does not:
  what it leaves blank was so before the text was typed, and the core leaves it there. An undo or a redo that is answered
  after the list lands through that list (`lists_in_flight.rs`).

  **An instruction to an agent is typed in the prompt, at once.** `give_task` opens the prompt with no word from the
  core (`view/giving_a_task.rs`), so what is typed ahead goes into its line. What the task is about is one value
  (`code_of_a_task.rs`): the bytes that were selected, or the cursor, in one block, and the definition around them. The
  bytes are moved by each edit and carried through each reading of the document as the selections are, and the label
  before the line is worked out from them for each frame: `task for lines 36-37 of fn now: `. **A definition is named only
  for the text that the core was asked about.** When that text changes, the name goes, the label says the lines, and the
  core is asked again once it has nothing else to do. An answer to a question that would not be asked now is not used. An
  agent that writes the code anew leaves the task on what came in its place, and code that is gone is said to be gone.
  After a new connection the code is gone too, but where all the text of its block is still there, as another core may
  give the block's number to other code. `prompt_accept` sends the place as it is at that moment. The prompt closes when
  the core says that the task began and not before: after a refusal, or a link that closed, the line is still there, with
  why on the row above it. A refusal lets go of the keys in line, which were for the code behind the prompt. Nothing is
  sent a second time by itself but after `not_read_yet` and the like, 3 times in all. An instruction is one line: the
  lines of a text that is pasted are joined by blanks. How many tasks are at work comes from the core's push, taken even
  while a definition is being deleted, and is the last thing in the status row.

  Two limits are known. The window shows the end of a line that is longer than it is wide, so with a long instruction the
  start of the label is out of sight. And code that is gone stays gone, also after an undo that brings it back: the line
  that was typed can then only be thrown away.

  **The matches of a search follow from a block's text and from the search.** The search is one value
  (`searching.rs`): the text accepted last, whether its matches are marked, and while a prompt of it is open the
  place that the person came from. The matches of a block (`selections/matches.rs`) are kept beside its layout, so
  after an edit they are found again in the new text and no list of them is moved. A line is searched as it is in the
  file, which is what the core searches too, and a match is within one line. What is drawn of a match is marked: ` fn`
  is marked as `fn` where the blank is hidden indentation, and a match in such blanks alone is none. While the text is
  typed after `/` the view goes to the first match at or after that place, and `prompt_cancel` goes back to it.
  `hide_matches` takes the marks away and cannot run without them, so the built-in mapping has it on `escape`, below
  every other use of that key.
  The search also has whether the last key went to a match. While it did, the status row says `3 of 17`, worked out
  for each frame from the matches and the cursor, unless there is a message to show.

  **The lines to review are marked in the margin** (`to_review.rs`): `ToReview` before a line that an agent wrote, and
  `TakenOutAbove` on the line below a place where agents only took lines out. Where no block shows that line, as at the
  end of a file, the last line of the block above has `TakenOutBelow` (`MarksOfABlock`). So a place between two blocks
  is marked and counted once. The marks are part of the block in the
  copy, as the core gave them for the whole file. The core tells of each change twice, first the change and then what
  is to review after it. In between the view takes the marks through the change by the rule for what a person types:
  they move with the lines, a line that was touched has none, and those above the block are left out. So no mark is on
  another line, and one that is missing
  comes a moment later. The push `to_review` names its change. Where a block is at that very change it has those marks.
  Where the block is behind, as after an accept that caught up with a change nobody was told of yet, it has none until
  the change is there. Where the block has a later change the marks stay, as the core says them again after that one;
  but when nothing is left to review it says nothing more, and so the block then has none. A block that is out of date
  has no marks. `move next_to_review` and `move previous_to_review` go over them (`] c` and `[ c`), and the status row
  ends with how many places there are in the shown blocks.

  **What is to review is a panel over the document** (`review_panel.rs`, `view/reviewing.rs`). `review` asks for the
  list, and the frame then has a `Panel` and neither rows nor a cursor: a title, and as many rows as fit, each with its
  text and what it is (`PanelRowIs`: a header, a change, one that changed since, an old or a new line). A header and its
  changes, and a change and its lines, open and close with `open_row`. `review_rows.rs` cuts long names and has the
  columns under one another. The list stays as it was read. Another reading keeps the cursor and what is open on the same
  rows, which are known again by their hunks (`are_the_same_row`). `accept` and `reject` send the row as it was read, with
  the `seen` that the core checks, and only the rows that the reply names as done go. After a reject the rows below it in
  the file have the lines that they are on now. One that changed or was refused stays
  and is marked, and the keys in line behind it are let go. Each row has the change of its file that it was read at, so
  the title says that the code changed since after any other change of those files or of one with something to review,
  but not after the person's own accept or reject. `review_step.rs` has each request and what its answer is for.
  `go_to_code` reads the list once more, as the lines may have moved, closes the panel and goes to the row's first line.
  Where no block shows it, the definition or the file is added at the bottom, or the smallest node with the line where a
  block is in the way. A header, and a new file that is rejected, are asked about first (`question.rs`).

  The editor's own context `panel` is `review` while it is open, `tree` while the tree of the files is, `history` while the
  versions of a definition are, and else `closed`
  (`view/panels.rs`). While it is not `closed` only the
  layers whose condition names `panel` are in force (`lookup.rs`), so no key of the document reaches the code behind it.
  With a mapping that has no layer for that panel, `review`, `tree` and `history` open nothing, and the status row says that
  no key would close it.
  What the cursor and the selections are is still said by the layers of the document. In the review and the history, which
  cover the text, a click and a drag are `cancel`.
  The wheel takes the cursor of the panel along, so it has its turn in line behind the keys pressed before
  it. Over the text, also beside the tree, it changes only what is shown and never waits.
  In the review `undo` and `redo` run, and the status row says what they turned. The panel stays open when the connection
  closes, and
  says that the code changed since. The day and the time of an earlier run are those of the person's zone. The window
  gives the view the function for it (`local_time.rs`), and `link/time_zone.rs` reads the zone from the system.

  **The versions of a definition are a panel over the document** (`history_panel.rs`, `history_rows.rs`, `view/past.rs`).
  `history` opens it on the definition at the first cursor: at once, with `history` as its title and before anything is
  asked. A star comes behind the title where the answer takes more than 250 ms.
  The request goes behind all else, as that for the tree does, and has the block, the version and the byte of the
  moment that the key had its turn. No row of actions pauses for it: what is pressed for the rows is kept in the panel
  itself and done once they are there, and `close_panel` closes it at any moment. Each opening has a number, and an answer
  for another one, or for none, changes nothing. An edit that is typed right after the panel closed waits for the answer
  that is on its way, as one request is in flight at a time: about 40 ms for a file of 6,000 lines with 100 versions, and
  longer in the rare cases that are named with [the core's half](#what-history-is-as-built).
  The rows are a list that was read once. A save, a push or an agent's change moves none of them: `read_again` does, and
  `row down` on the last one where the core has older ones, which asks for 1,000 in the place of 100. The cursor and the open
  row then stay on their versions. One row is open at a time, with the whole text of that version and what it changed in it.
  Where that goes by, the version's own row stands in the first line, so the row that a key acts on is always seen. Every row
  is cut to the columns of the window (`columns.rs`). `today` is the day on which the list was read, and the days are those
  of the person's zone. A refusal stands in the title, or below the open row, also that of an older core, which does not know
  the request; what was read stays there when the connection closes. While it is read again after an answer with no version
  the title is `history` again, as the old reason may not hold any more.

  `bring_back` is the one action in it that changes code. It pauses its row, so what is pressed behind it waits in line and
  is for the code. Where the panel still reads, it waits for that first and is then for the row that the cursor has got to
  (`versions_awaited` of the exchange). The question has the place and the `seen` that the rows were read with. The panel
  closes only once the core has done it, and the cursor goes to the first line of the definition (`LineKept::beginning_of`).
  In every other case, a refusal, another answer or a closed connection, the panel stays and its title says why, and the
  keys in line are let go: so none of them is ever a command in code that the person did not mean. On the newest version,
  where the text of now is that, there is nothing to ask: the panel closes and the status row says that the code has this
  text already. Once the block has changed since the rows were read the core is asked there too, as only it can tell.

  A row never waits for a panel that is gone. Every panel comes and goes through `set_the_panel` (`view/panels.rs`), and
  that ends a row which waits for the tree's rows or for the versions, and lets go of the keys behind it. So a click in the
  notes closes the panel, and what waited for it does nothing. Where the core was asked for the version already, it comes
  back all the same, and a refusal is said in the status row of the code.

  **The tree of the files is a panel beside the document** (`tree.rs`, `tree_rows.rs`, `view/browsing.rs`). `tree` opens
  it. The frame then has a `Side`, and no cursor in the text: the keys are for the tree until `close_panel` takes it off
  the screen. `View::columns_for_the_text` takes its columns, 32 or a third of a narrow window, from those the window
  told, and the text is broken anew for the rest in the same input. The place that a new width holds is held here too, so
  the same rows are there once the tree closes. The value holds the open paths, what the core said is inside each, and the
  rows, which are worked out when one of these changes and not for each key. It is kept while the tree is closed.
  It opens on the code under the cursor: the folders down to its file and the file are open, and each answer takes the
  tree's cursor nearer, to the smallest definition around the line, else to the file, else to the deepest folder there.
  That place is wanted until all of the way there is read or a person goes over the rows; from then on the cursor stays
  on its row, whatever changes, and that row on its height of the screen.
  An open path is **due** when it opens, when the tree opens, at `read_again`, when the window becomes the active one, at
  another list of the repository, and after a new connection. A push that names a file, or a block of one, makes that file
  due and the nearest open folder above it, unless that shows the file's folder as a closed one already. A row that was
  refused does the same. What is due is asked for in one request (`inside`, 256 paths at most), behind all else and only
  while the tree is open. A path that the reply leaves out is due again. Where a reply has nothing at all, or is a
  refusal, each path that was asked for says why, and is asked for no more.
  **A key waits only for rows that were never here** (`RowsAwaited`). `go_in`, `open_row` or `take_row` on a path of which
  the core has said nothing yet pauses its row of actions until it has, as `take_row` does for its block, and what is
  pressed meanwhile is in line: `l j enter` typed at once does what it does typed slowly. `tree` does the same for the way
  to the code, from the root down to the file, where the core never said what is in some of it: so does `space e j enter`.
  With no cursor in the text that way is the root alone. The tree is on the screen meanwhile. What is waited for is asked
  for in one request and nothing else with it, which is about 1 ms for a folder. Where a folder or a file that was opened
  is gone or cannot be read, what is in line is let go, as it was for the rows in there. Where the way to the code ends
  early, also at a folder with more than 1,000 entries, the line goes on from the row that is nearest. When the connection
  closes the line is let go, and is no typing in doubt.
  A path that was read once has its rows at once, also after it was closed (`Tree::closed`), and is read again behind
  them, as is all that is open when the tree opens: nothing waits for that. `take_row` on a folder opens or closes it and
  ends its row of actions.
  The mark at the right of a row, `●` for all of it and `◦` for a part, comes from the blocks of the copy each time it is
  drawn: the tree keeps no list of what is in the document. It is apart from the text of the row (`SideRow::mark`), and
  the window paints it in its column.

  **`enter` toggles a row, and `cmd-enter` takes it.** `toggle_row` opens or closes a folder or a file, as `tab` does. For a
  definition it is `take_row`, but where a block shows that definition and no more (`Tree::block_of_the_row`), it has the
  core take the block out. A definition that is seen only inside a larger block has no block of its own to take out, so the
  cursor goes to it. `take_row` never takes out, and is the one that puts a whole file in the document.

  **The mouse goes to what is under it, the tree or the text.** The window says which (`Input::ClickBeside`,
  `Input::WheelBeside`, or the click, the drag and the wheel over the text), and the mapping says what each does. A click
  on a row is `row_at_pointer` and `toggle_row`, so it does what `enter` does there. It is on the row that was seen under
  the pointer (`pointed.rs` keeps its name), wherever that is when the click has its turn, and does nothing where the row
  is gone. A click on the text cannot run `row_at_pointer`, and falls to the layer above in the file: it puts the cursor
  there and closes the tree. What a click opens is not scrolled into sight, as it is for a key (`Hand`), so a second
  click is on the same row. A drag is not bound: it would select in a text that has no cursor.

  **A row is found again by its name** (`Tree::row_of`), for the cursor and for a click. The name of a definition has the
  hash of its node, and that is asked first: with the cursor on the second `fn new` of a file, it stays there when an
  agent writes another `fn new` above. Only where nothing in the file has that text any more is it the one of the same word,
  name and number among those.

  **A block that an agent brought says so in its header, and the status row says once that it came.** Behind the header's
  text, two blanks apart and in its color, stands `task 1: reads the time`, or the first 24 columns of the agent's name
  where the core names no task. It is cut with a `…` at the last column of the window (`brought.rs`). A `blocks_changed`
  with an agent's name in `by` is told in the status row until the next key (`view/said_of_agents.rs`): `task 1 brought 4
  blocks`, or `task 1 took out 2 blocks: u brings them back`, with the key of the person's own mapping, and without it where
  the agent had brought one of them itself. A question and a notice are shown before it, and the close of the connection
  takes it away. After the undo or the redo of an agent's step it is a notice, `2 blocks went: ctrl-r brings them back`. The
  list is taken as any other: no block that comes takes the cursor, but in a document that had none, where the cursor is at
  its first byte. An agent's blocks go below all others, so nothing in sight moves.

  **Any list leaves the line that the person is on in its row of the window**, whoever changed it, and so does a document
  that is read again on the same connection (`hold_the_first_that_is_left`). It is the line of the cursor, or with that out
  of sight, or its block gone, the first row seen of a block that is left. With a block of 40 lines taken out above, the
  cursor on row 4 is on row 4 after it. So is the line that is typed on when its block is divided and gets a header of its
  own. Where too few rows are left above the line it goes up by as much as it must, as the window begins with the first row
  there is. Where the cursor's own block went, its new place is brought in sight if the old one was. Nobody has scrolled, so
  `Frame::scrolled` is as it was and nothing slides.

  **The tasks stand first in that panel, and only their headers go with what the core tells** (`tasks.rs`,
  `task_header.rs`). Each is a header, the newest on top, with the rows of its group behind it or with none: `starting`,
  `working since 14:05: replace_node`, `stopping`, `done: ` or `stopped: ` with the first line of the agent's words, or
  `failed: ` with why. `open_row` shows the instruction and all the words above the rows, wrapped at 100 columns; a wide
  character takes two of them (`columns.rs`). A push
  of the tasks says each header anew and puts a new one on top. It takes no header and no row away, and the window moves
  along, so the row with the cursor stays where the person sees it: a key is never for another one than was read. A task
  that the core does not have any more, as when it ended or another window had the task forgotten, stays as `forgotten`
  until the list is read again. A task is known by its number, its time and its instruction, so task 1 of another core is
  another one, and the same core has the same after a lost connection. `stop_task` runs on a header that is `starting` or
  `working` and does nothing elsewhere. The program may take up to 4 seconds to end, and the header says `stopping` until
  then. `accept` and `reject` on a header with rows are for those. With none, on a task that is over, they ask
  `forget task 1? y/n`, and a yes has the core forget it. So a key that was meant for the last row and comes to the header
  forgets nothing by itself.

  What begins a line to type (`give_task`, `add_block`, `search_lines`, `find_text`, a search, a command) closes the panel
  first. The built-in mapping says so, as two actions of one key: else what is typed next would be keys of the panel.

  **The lines of the document are a list that is not kept.** `search_lines` opens a prompt whose line holds words,
  and `line_list.rs` works out after each input which lines around the chosen one have them all. It stops when the
  rows of the window are full. What the view holds is a place on the chosen line, which follows changes as a
  selection does, so the rows are always of the text now and `prompt_accept` goes to the line that is shown as
  chosen (`view/listing_lines.rs`). The core is asked nothing. The context `list` is `open` here too.

  **The menu of keys is the list of keys, shown because the keys that have begun have waited.** The view reads no
  clock: it numbers each wait, says which one it wants, and marks the keys when the window gives that number back
  (`Input::KeysHaveWaited`). The number of an earlier wait changes nothing. A key that goes on with the sequence
  keeps the mark, so an open menu narrows at once, and the mark goes with the sequence. Keys that are text do not
  wait: the `j` of `j k` where a person types has no menu. A binding may have a `name` in the mapping file, which
  the list shows in place of the text of its actions. A list opened by hand (`show_keys`) takes the rows it needs
  and leaves the text at least 3; so does the menu, which takes at most 23. The view works that out
  (`KeyListState::most_rows`)
  and the frame says it (`key_rows`), so the window has no limit of its own. `hide_keys` closes a list opened by
  hand and cannot run without one, so the built-in mapping has it on `escape`, above what `escape` does otherwise.

  **One request is in flight at a time, and only the core's text is shown.** A key that types asks the core
  for the edit, and the text changes when the core has made it. What the view has of a block is two facts,
  and neither depends on the other. One is the text, which only a text from the core takes the place of.
  The other is whether that is the text of its file now, and if not, why: the block is not found in its file,
  which may be gone or broken, or the file cannot be
  read (`out_of_date.rs`, the one place that names these states).
  Moving, selecting, copying and painting ask for the text alone. An edit asks for the second fact alone:
  in a text that is out of date it is refused in one place, `refuse_an_edit_of_a_text_out_of_date`, with the
  reason in the status row, and never sent. A block that the window never had a text of has no lines. The
  header of a block that is out of date also has its label, the kind and the first line, unless it is a whole
  file. Two
  things are painted that the core does
  not have, both at the cursor and underlined, and neither is part of the rows: a composition that is still
  open (`composition` in the frame), and what a begun sequence of keys has typed where typed text goes in,
  such as the `j` of `j k` (`typed_so_far`). They are apart so that the system's input method is told only of
  the composition; with one open, that alone is shown. While something is awaited the row of actions waits,
  and what is pressed meanwhile is in line (`exchange.rs`): each key is looked up in its turn, once what came
  before it is done. A refusal ends its row, and the line goes on. The changes of others are taken in at
  once, by their numbers. Where one is missing, the document is read again. A change that is pushed for a
  block that is lost, or whose file cannot be read, is passed over, as it was made before that: the list that gives
  the block again has its text. The reply to the window's own edit can come once the file is back, so its
  changes go on from the text that was kept, and show the block. For any other reason a change has the
  document read again, and so does a reply where the window never had a text.

  **A block that an agent took out stays while somebody is in it.** An agent may take out the block that the cursor has
  just come into, as the core can hear of the cursor too late. The keys that the person presses next were then for text that
  is gone, and would go into other code. So the window shows one text that the core's document does not have. It is one more
  state in `out_of_date.rs`, `taken_out`, which no core gives, and it makes all of these cases one:
  - Every block that an agent's list leaves out stays in its place, with its last text (`kept_blocks.rs`). After each input
    the view lets go of those that no end of a selection is in (`view/taken_out.rs`), once nothing is in line and no
    operator, count or sequence has begun. So a block that nobody is in goes with the list that says so, and the other goes as
    the cursor leaves it. The line that the cursor goes to is where it is with the block there.
  - It is read, searched and copied. An edit in it, or in a selection that reaches into it, is let go and the row goes on: after
    `o` the letters go nowhere, and none of them is a command. A key that opens a prompt opens it, also from the line, or its
    letters would be commands. The header says `taken out by task 1`. The status row says once that the block went and which
    key brings it back, and why an edit did nothing.
  - An edit may be on its way as the block goes. The core refuses it as `no_such_block`, often before the list comes. That is
    let go in the same way, whoever took the block out.
  - The core has no such block, so it is asked nothing about it: `cursor_in` names none, a new block goes below the nearest one
    above that the document has, and `space x` only takes it off the screen. While the cursor is in it the core knows of no
    block that the person is in, and lets no agent take out any other.
  - `u` brings it back as a block of the document, and the cursor stays where it is in it. Where another block shows all of it
    again, the cursor goes on there. The block of an empty file stays like any other. One that this window never had a text
    of does not (`shows_a_text`). Nor does one that the person took out, here or in another window, as such a list names no
    agent.
  - A document that is read can come before the list that says what it leaves out. Where its list has a higher number than the
    window was told of, the block of the cursor stays in the same way, and the header says `taken out` with no name.
  - After another connection no list says who left a block out. One that went while there was none does not stay, and the
    keys pressed before the document came change nothing, also behind an `escape` that closes a prompt or a panel first, or
    that goes back from a match in another block. A prompt for a task that they open is about code that is gone: its line
    stays, and nothing is given.
  - The header does not say `unsaved`. The core tells of a file's changes by the blocks that are shown, so the window would not
    hear that another author changed or saved it since.
  - Three limits are known. The keys of `k j x` are for what they come to: `k` leaves the block, which goes, and the `x` is for
    the block that is drawn under the cursor then. The person's other window on the same document keeps the block only if
    their cursor is in it there too. And nothing says that a text was copied from a block that the core does not have.

  **The view has the core look at the disk when the window becomes the active one**
  (`Input::BecameActive`): it asks `look_at_the_disk`, as a person who comes back may have changed files
  in another program. The request goes after edits and before a reading. It is no key: a sequence that has
  begun goes on, and a key pressed meanwhile is taken in its turn. While the document is on its way, or the
  core is gone, an activation asks nothing.

  When the core closes the connection (`Input::LinkClosed`) the view gives up all it waited for,
  sends nothing again, and says in the status row that the core is not answering. An edit that was in
  flight may have landed or not, so the row also asks to look at the last thing typed, until the document
  has come again and a key is pressed after that. Until there is another connection (`Input::LinkOpened`)
  only what needs nothing of the core runs. **A prompt that a person types in stays open with its line**, for a new file
  and for the lists of the repository too: closed, the letters typed next would be commands in the code. The keys in line
  behind an `enter` are let go. With another connection an open list has its rows asked for once more, and `enter` works
  again. Only the list of `add_to_document` closes: its rows were asked for once, by the row that opened it, and nobody
  asks another core for them. Then the opening exchange is made again. A core that died took
  its unsaved edits with it. The one started after it counts lists and changes anew, so the view tells it by a
  lower number in the first document (`copy.rs`, `files_whose_edits_went`). Where the copy has unsaved edits
  at a version that this document does not have, the status row names the file, or says how many there are, until
  the next key. `link/reading.rs`
  reads a link for as long as a window runs, and connects again; a core that takes a connection and gives
  no document within 5 seconds is tried again. `link/asked_on_a_thread.rs` writes what is asked on a
  thread of its own, so that a core that does not read holds up no key; a request it cannot write closes
  the link, as if the core had, and a link closed from this end refuses what is asked later.

- **`sorcerer-ide-window`.** The only code that names GPUI, on macOS (elsewhere the program says
  it runs on macOS only and ends with 2). `start.rs` finds the repository and the core, makes the
  opening exchange before the window opens (5 seconds for each reply), reads the person's mapping
  through the view's link and gives its text to the view (`view_with_the_mapping` is pure and
  tested), and opens one window, titled with the repository's name, with
  `inactive_frame_interval: None` (see
  [the missed-frame finding](measurements/2026-12-26-missed-frame.md)). `frame_element.rs` is the
  one element: it asks the view for a frame of as many rows and columns as fit (a fixed 20 px for each row, and
  the width of a space for each column),
  and paints a band behind each header over the whole width (stronger for the block with the cursor),
  the marks of the lines to review in a margin of 8 px left of the text,
  the colors behind code, the selected columns, the cursor, the rows of text
  (`painted_rows.rs`), the open
  composition or what a begun sequence has typed (both drawn in one way, and further left where they would go past the
  edge), the key list or the list to add
  from, just above the status row, and the prompt in the status row. An open panel is painted in place of the rows of
  text, in the colors that the palette has for a header, for plain code and for the status row, with the stronger band
  behind the row with its cursor. `shaped_rows.rs` turns a pixel into a
  column and back through the shaped row, so a wide character does not throw it off; a row of the list has
  no text to point at. `listeners.rs`
  turns GPUI's key, mouse and wheel events into the view's inputs: a key press becomes a `KeyPress`
  (name, modifiers and the character typed, never a control character), a left press a click and a move
  with the button held a drag, sent only when the character under the pointer changes. A drag begins once the pointer
  is more than 3 px from where the button went down, so the shake of a hand after a click selects nothing.
  `document_window.rs` passes every input to the view, then carries out the effects it gives (the
  clipboard through GPUI, another theme, closing the window) and follows the system's light or dark setting. It decides
  nothing about what a key means. A **theme** (`theme.rs`) is data: a name and two palettes, one for a
  light system and one for a dark one. A palette has every color of the window, and for each kind of code
  the color of its letters and, if the theme wants one, a color behind them. What paints is given the
  palette alone. The themes that come with the window have a file each in `built_in_themes/`. Everforest, zenburn and
  catppuccin show each kind of code as flatwhite does (`code_in` in `flatwhite.rs`), in colors of their own.
  `choosing_a_theme.rs` has the themes in order. A window opens in the one that the person's `window.toml` names, else
  in flatwhite. The view knows the themes by name alone, which the window tells it with the one that is shown
  (`Input::Themes`), so the list of `choose_theme` (`view/src/theme_list.rs`) opens at once. The view asks for the one that
  is taken (`Effect::PaintIn`), and the window gives back what to say of it (`Input::Notice`). It writes no file, so the
  next window opens in the theme of the settings again.

  - **A theme is tried on while it is chosen.** As long as the list of themes is open, both panes are painted in the
    chosen one (`View::theme_to_try_on`), and the window's own stays as it is. So nothing is put back when the list
    closes, however it does.
  - **Four threads.** One reads the link for as long as the window is there (`messages.rs`,
    `read_on_a_thread`), and connects again once a second when the core has closed it. One writes what
    is asked (`AskedOnAThread`). One works out the colors of long blocks (below). The window's own thread
    takes what was read (`Arrivals`), gives it to the view, and never waits for the core longer than the echo
    below. It takes messages for 4 ms at a time, then pauses for 1 ms, so that a flood of changes does not
    hold up a key or a frame. A window that is covered gets no frames, and takes in changes all the same. The
    threads end when the window closes its link and drops its ends of their channels.
  - **The colors of a long block** (`coloring.rs`, `color_on_a_thread`). The window sends each
    `ColorBlock` to the thread, which has a `GrammarColors` of its own, and never waits for it. Before each
    text the thread takes in all that was asked meanwhile and keeps the newest of each block. It answers in
    the order it was asked. A task on the window's own thread gives each answer to the view as
    `Input::Colored`, and the window then paints again. A text on which the coloring panics gets no answer
    and is not tried again: the block keeps the colors it has until its text changes, and the thread goes on
    with the next.
  - **The echo.** After an input that asked the core for something, the window waits up to 4 ms for the
    reply, so that the next frame has what was typed. When it is later, the frame shows the text as it
    is, and the reply is painted when it comes.
  - **The tree is painted beside the text.** `Frame::side` has as many columns as the text's rows were broken for less, so
    it takes that many widths of a space at the left edge (`width_of_the_side`), and the margin comes after it.
    `beside_the_side` gives what is left, and the rows of the text and all that is drawn with them, the start page and the
    way from a pixel to a column go by that. The lists and the status row have the whole width. The tree has the ground of the
    lists, with the stronger band behind the row with its cursor, and a row that stands back has the color of the status
    row. It opens, closes and scrolls in place. A press left of the margin is on a row of the tree (`row_beside_at`), and
    any other is as ever. After a press on the text beside the tree nothing is dragged: the tree has closed, and other text
    is under the hand. For the same reason the second press of a double click there is not told to the view.
  - **Two panes are two frames painted by one element.** `parts_of_the_panes` gives each its part of the window, with a
    line of one pixel between them, and nothing is painted out of its part. The wheel, the click and the drag are listened to
    in each part, the keys once, and the input method in the part of the pane with the keys. The other pane's cursor is not
    painted. What moves, the rows that slide out and the part of a row that the wheel has turned are kept for each pane
    (`pane_motion.rs`). They begin anew when a pane opens or closes, so nothing slides then, and are left alone when the
    keys only go over. The next frame of the display is asked for while something in one of the two is on its way.
  - **What moves is a distance that goes to 0** (`moving.rs`, `away.rs`; the numbers are in `timings.rs`). The window
    keeps how far the text and each corner of the cursor are drawn from where the frame has them. When a frame moves
    their places the distance takes up the difference, so nothing on the screen jumps, and a spring then closes it.
    Nothing starts or ends, so nothing is interrupted. While a distance is left the window asks for the next frame of
    the display, and at rest for none. The text slides only by what the view says it was scrolled
    (`Frame::scrolled`): an edit, a push or an open list moves the rows and counts nothing. The rows that leave are
    drawn as they were painted last (`kept_rows.rs`). The first row, the lists and the status row do not slide. The
    cursor belongs to its line as that is drawn, so it rides with the text. What was not on the screen has no distance:
    that is the first paint, a panel, and the text once the panel closes. A new width counts the cursor as not on the
    screen before, as nobody has moved it. A click goes to the line that is drawn under
    the pointer. A typed letter is in the first paint; only the cursor comes after it. With `movement = "none"` in the
    person's `window.toml` (`settings.rs`), or with macOS set to reduce motion (`system_motion.rs`, asked at the start
    and when the window becomes the active one), every distance is 0. See
    [the design](superpowers/specs/2026-12-30-smooth-movement-design.md).
  - **The start page** (`start_page.rs`) is painted on the rows that the view gives it, with the widest of its lines in the
    middle of the window. Its rows are in their places, as those of a list are: it is no text, so nothing slides as it
    comes or goes.
  - **The stars** (`messages.rs`, `follow_the_stars`) are one of the two things that move by themselves: those of the start page,
    that of an agent at work and that of a wait for the core. One timer gives the view one
    input per step (`Input::StarsMoveOn`, every 700 ms: `STAR_STEP`), only while a star was painted last
    (`Frame::has_a_star_in_sight`: a list can cover the drawing, and a low window has none), the window is the
    active one and movement is on. This is looked at after each paint, and when the window becomes the active one or
    stops being so. A step that is timed goes on, so a key does not hold it up; at any other time there is no timer. The
    view has no clock: it counts the steps, and the page follows from their number. Each turns one star of the page bright
    and another faint, and after 8 steps all is as it was. All other stars are bright and faint together
    (`Frame::stars_are`). A step is painted once and asks for no frame of the display.


  - **What shows an agent at work** (`glowing.rs`, `lines_pushed.rs`) moves by itself too. The header of what it works on has a
    band and letters in the accent color of the theme, and a light goes over it once in 2.6 s (`LIGHT`). A new line of what it does
    pushes the one before up and out of its row in 220 ms (`LINE_PUSH`), and both are cut to that row. Once it has ended the glow
    fades in 500 ms (`GLOW_FADE`). `PaneMotion` keeps, by the number of the block, the line and the glow that were painted last. So
    what was not on the screen neither pushes nor fades, and a line that was cut to another width pushes nothing. While one of
    these is seen each frame of the display is asked for, only in the active window and with movement on. A key takes as long as
    without them (see [what a key costs while an agent works](measurements/2027-01-01-agent-at-work.md)).
  - **The clock** is the view's text and the window's time. The window tells the time with each second (`Input::TimeIs`, `A_SECOND`)
    while a header or a status row that counts was painted last and it is the active one, also with movement off. Before each
    paint it looks at the time, so none shows a clock that is behind.
  - **The wait for the core** (`messages.rs`, `follow_the_waits`). Most answers take milliseconds, and a sign that comes and
    goes at once is a flicker. So nothing is shown of a wait for 250 ms (`CORE_WAIT`). The view names what it waits for
    (`View::core_waits`, `core_wait.rs`): an answer, by the number of its request; the versions for the history, by the
    opening and the question; and the first reading of the repository, by the opening of the list or of the link behind it.
    The window times each that it has not seen before and gives it back as `Input::CoreWaitedFor`. The timer of one that is
    over is dropped. Each request has its own number, so one that goes out behind another has its own 250 ms. Then a star
    stands for the wait: behind the title of the history or below its open version, before `reading the repository` in the
    search, and else in the margin left of the status row, where it moves no text. There it stands also for the answer to a
    history that was closed, as what is typed waits for that. There is none there where a long line of the prompt has its
    letters in the margin, and then no timer turns it.
  - **The wait for the menu** (`messages.rs`, `follow_the_keys`). After each input the window compares the wait
    that the view wants (`View::wait_wanted`) with the one it times. The same one goes on, so a pushed change does
    not begin it again. For another one the old timer is dropped, and after 250 ms the window gives the new one
    back as `Input::KeysHaveWaited`.
  - **Which keys the system gets** (`text_input.rs`). A key stops at the window, but one pressed with
    Command, and one that would only type a character (`View::press_would`). That one goes on to the
    system's input method, which knows the layout, caps lock and the dead keys, and gives its text back
    once. A key held down stays, or the system would offer the accents of its letter. While something
    waits for the core nobody knows yet what a key will do, so it stays and waits its turn; only an
    accent goes on, which is told by a short list of characters, as GPUI does not say that a key is
    dead. The system counts text in UTF-16 units, and only that file turns them into bytes and back.
  - **The measurement of typing** (`measuring.rs`) is started by a hidden argument, and types only in a
    repository in the system's temporary folder (see
    [what a key costs in the window](measurements/2026-12-27-window-typing.md)).
- **Keys are the mapping's.** No key, click, drag or wheel is handled in the view's or the window's
  code: each is looked up in the layers of the mapping. The editor has one default of its own. A
  typed character that no mapping binds is `insert_text` where typed text goes somewhere: with the
  prompt open, or with the setting `typed = "into_the_text"` in force. Anywhere else it is `cancel`, as
  any other unbound key is. An open question takes every key but one bound to `answer_yes` for `cancel`, bound or
  not. Where typed text goes somewhere, a sequence that comes to nothing is not
  lost either: with `j k` bound, `j a` types both. There is no time limit on a sequence, so the `j`
  is drawn at the cursor while it waits (`typed_so_far` in the frame), and is text only when the next key
  makes it so. The word "Vim" is only in `view/src/keys/built_in.rs`, which names the built-in
  file, and no mode's name (`normal`, `visual`, `insert`) is in the code: a mode is a context that a
  mapping declares. `spellbook check` finds the name (`no-editors-name-in-the-view` and
  `-in-the-window`). The modes, and a key handled in code under another name, are left to scry
  (`no-key-outside-the-mapping`), and the opening comment of `rules.toml` says so. The built-in mapping
  is measured against a headless Neovim: `view/tests/neovim/cases.toml` lists the cases, `record.lua`
  records `expected.json`, and a test of the view plays each case and compares (see CONTRIBUTING.md).
- **Dependencies added**, each permissive and behind one module or crate: `gpui` and
  `gpui_platform` (Apache-2.0), only in `window/`; `tree-sitter-highlight` (MIT), behind the
  color trait; `toml` (MIT or Apache-2.0, without `serde`), behind the mapping reader and the window's `settings.rs`;
  `objc2-app-kit` (Zlib, Apache-2.0 or MIT), behind the window's `system_motion.rs`; `jiff` (Unlicense or MIT),
  behind the view's `LocalTime` and `link/time_zone.rs`; `log` (MIT
  or Apache-2.0), in `window/`; `notify` (CC0-1.0), in the core, behind the adapter `WatchedFolder`;
  `ignore` (Unlicense or MIT), in the core, behind the adapter `DiskFiles`; `sorcerer-leyline-record` (Apache-2.0, from
  Git), in the core, behind the adapters of `history`, which brings SQLite, built from its C code; `gix` (MIT or
  Apache-2.0), which came with it, behind the adapter `persons_ignore_file`. The
  grammars the view uses are the core's own. GPUI brings two packages under MPL-2.0, which is allowed (see
  CONTRIBUTING.md). `notify` stays at version 8 while the core is to build with Rust 1.90: version 9 asks
  for 1.91.


## The boundaries (planned, not built)

None of these exists yet except `kernel`, `workspace`, `agents`, `documents`, `definitions`, `protocol`, `review`,
`tasks`, `history` and `tool_server` (built, as above) and `platform` (the clock and the core's sockets).
They arrive one at a time, each made with the `feature` generator.

- **kernel**: text, the syntax tree, node ids, versions and edits, each edit marked exact, moved
  or guessed. Plain types and pure functions, used by everything above.
- **workspace** (built): the code as it is right now, saved or not. Every change to code goes
  through it, whoever makes it, and it refuses a change to a node that changed since the author
  read it.
- **documents** (built, as above): the single buffer you edit, an ordered list of blocks, each a live
  reference to a node in the code. It holds no code of its own; it shows the workspace's. The window adds
  blocks from a list and takes them out.
- **history** (built, as above): what the code was. Saves and the changes of agents are
  kept between commits, and a node can be followed back through both. An old version is brought back by an edit made
  through `documents`, so it is undone like any other.
- **agents** (built, as above): the sessions connected now, what each may call, and the program
  behind a session that the core started. Which model or provider is
  behind a session is to be known only to this feature's adapters, so other providers can be
  added.
- **tasks** (built, as above): something you hand to an agent through the IDE, and how it went. Its
  changes are in `review`, to accept or revert. Your own edits belong to no task; history records them.
- **protocol** (built): the messages a window or the command line sends and receives. Each message
  maps to one command or one query; it holds no rule of its own.
- **tool_server** (built, as above): the agent API. Each tool is one command or query, called on
  behalf of a session, checked against what that session may call. The tools are the way in that
  is known by session: each call is recorded as that session's. They are not yet the only way. An
  agent that also has a shell can run `sorcerer-ide replace`, `save`, `discard` or `stop`, which
  reach the core through the requests socket, and is then recorded as `person`. So in this step
  `person` means whoever typed at the command line, and what a session may not do (discard, stop)
  holds only for the tools. A tool has no free-text channel.
- **platform**: what the whole project shares: ports for common utilities, such as the clock and
  the core's sockets (both built), and later the shared database connection and Git access.

## Open questions

These are not settled. A proposal that answers one is welcome (open an issue).

- **The name `workspace`.** It owns the live code; `code` may say that better.
- **Search and the code index.** Whether they are a port of `workspace` or a feature of their
  own.
- **Edits made with Claude Code's own tools.** Its Edit writes to the disk, and the core takes
  that in as an outside change. A session with unsaved edits in that file then cannot save it
  (`changed on disk since it was opened`) and cannot discard; the person settles it with
  `sorcerer-ide discard`. `CLAUDE.md` says how to stay clear of it. Switching off the plain file
  tools now waits for the last part of the missing edits.
- **Whether a task has a document of its own.** `tasks` rests on `documents`, so it could hand it
  finished blocks. Today a task is shown in a panel, and `documents` knows nothing about tasks.


