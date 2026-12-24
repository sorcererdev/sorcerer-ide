# Architecture

This is how the core of the Sorcerer IDE is put together, for someone opening the code for the
first time. It says what is agreed, what is built, and what is still open. Built so far are the
kernel, `workspace` and `protocol`, the `cli` queries and the program that joins them; the rest
is planned, and the sections on boundaries say so where it matters.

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
src/
  main.rs            the program: reads the command line, builds the adapters, injects them,
                     serves or sends one request and prints the reply
  lib.rs             module declarations only, so tests/ can reach the features
  kernel/            pure types and functions: no I/O, no ports, no clock, no randomness
  platform/          project-wide ports (the clock) with their adapters; later the database and Git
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
```

There is one crate for now, with a module per feature. `src/lib.rs` exists so that the tests in
`tests/` can reach every feature; `src/main.rs` is the program.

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

- **`domain/`** uses the kernel and the standard library, and nothing else. Its functions take
  values and return values, so it is tested without doubles.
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

A **command** is the only code that changes state. It returns its outcome: later, the events it
caused, which are passed on to windows and to the features that asked for them.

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
reading and writing Git, which only adapters inside a feature use.

## The pure kernel

The kernel is the vocabulary everything else speaks: text, edits and changes, kept bytes, diff,
the syntax tree, node ids and `carry`, which says which node of an old tree is which node of a
new one. It has no commands or queries, only types and functions. Its design is in
[the kernel spec](superpowers/specs/2026-12-23-kernel-design.md).

- **Pure.** The same input always gives the same output. No files, no clock, no randomness, no
  ports. An id is worked out from what it names, never generated.
- **Fast.** It runs on every keystroke, so each function has a time budget that `cargo bench`
  checks (`benches/kernel.rs`). CI runs it and reports the numbers without failing on them,
  because shared runners are too noisy to judge. The measurements are in `docs/measurements/`.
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

                       tasks                  work handed to an agent
                 /       |       \
           agents    documents    history     sessions / the buffer / what the code was
                 \       |       /
                     workspace                the code as it is now
                         |
                       kernel                 plain types, no I/O

   platform (clock, database, Git) sits beside them all; the kernel never uses it.
```

The stack is a first cut: the exact order, and whether `tasks` rests on `documents`, are among
the open questions below.

- A feature may call the commands and queries of the features it rests on. Calls go down, never
  sideways and never upward.
- What travels up is an event that a command returned. For example, saving a file is a command of
  `workspace`; it returns "file saved", and that event reaches `history`, which asked for it.
  `workspace` does not know `history` exists.
- Every change to code is one call to the command of `workspace` that applies an edit. That is
  the single place for the author, the version check and the node ids.

## Testing

Tests are at the service level: they sit in `tests/`, build a feature with `in_memory()`, and
drive it through its commands and queries, as a window or an agent would. They are:

- **fast**: no disk, no network, no sleeping;
- **deterministic**: a fixed clock, no randomness, the same result on every run;
- **isolated**: each test builds what it needs and shares nothing with another;
- **parallel by default**: `cargo test` runs them all at once.

No test touches the network or calls a model. The kernel, being pure, is also tested with plain
values, and has benchmarks with budgets (`cargo bench`).

## How the rules are kept

- `spellbook check` checks the mechanical rules on every pull request
  (`.sorcerer/spellbook/rules.toml`): which layer may name which, no I/O outside adapters, a
  pure kernel, declarations only in `mod.rs` and `lib.rs`. The file's opening comment lists
  what a syntax match cannot check.
- Scry reviews changed code against the rules that need judgement (`.sorcerer/scry.toml`).
- The generators (`.sorcerer/spellbook/generators/`) make new features, commands, queries and
  ports in the right shape, and `spellbook sync` keeps the module lists.

Where spellbook falls short of a rule, the fix goes into spellbook, not into a script beside it.

## What `workspace` and `protocol` are, as built

- **`workspace`** holds the open files as state behind one lock: each is its text, its tree, what
  the disk held when it was read, and the maps (steps) since it was opened. A command takes the
  lock and replaces the whole state; a query reads a snapshot of it and never sees a command half
  done. The types its commands and queries take and return (`FilePath`, `HeldNode`, `Refusal`,
  `Event`, …) live in `internals/domain/` and are re-exported by `mod.rs` with `pub use`; nothing
  else of `internals/` is reachable. `queries/file_now.rs` is the file as it is now (memory, or the
  disk looked at) and is `pub(in crate::workspace)`: commands and the other queries share it,
  nothing outside does. Its ports are `Files` and `Parser`.
- **One file on the disk is one open file.** A disk can give a file two names: a link, or a
  name in another case on a disk that ignores case (`src/A.rs` for `src/a.rs` on macOS). The
  `Files` port says how the disk spells a file (its own path under the root, links followed),
  and the workspace refuses any other spelling with `another_spelling`, which names the right
  one. A link that leads out of the root or into `.git` is refused as that path typed would be.
- **`protocol`** has one function from a request to a reply (`answer`), `serve` and `send`. Its
  message types live in `messages.rs`, a public file beside `main.rs`, so `cli` and the
  clients can name them while `internals/` stays private. Its one port, `Link`, has a Unix socket
  adapter (one JSON object per line) and an in-memory double. It holds no rule: each message maps
  to one command or query of `workspace`.
- **Closing is a state of `workspace`.** `close_workspace` (what `stop` calls) closes it under the
  command lock, and every command or query after that is refused as `closed`. So a request that
  arrives while the core stops is either done before the close, where it counts as unsaved, or
  refused after it; it is never done and then lost.
- **Where commands are put in order** is settled for now: one lock inside `workspace`. A second
  way in (`tool_server`) would reach the same commands, so the same lock puts them in order.

## The boundaries (planned, not built)

None of these exists yet except `kernel`, `workspace` and `protocol` (built, as above) and
`platform` (the clock). They arrive one at a time, each made with the `feature` generator.

- **kernel**: text, the syntax tree, node ids, versions and edits, each edit marked exact, moved
  or guessed. Plain types and pure functions, used by everything above.
- **workspace** (built): the code as it is right now, saved or not. Every change to code goes through
  it, whoever makes it, and it refuses a change to a node that changed since the author read it.
- **documents**: the single buffer you edit, an ordered list of blocks, most of them live
  references to nodes in the code. It holds no code of its own; it shows the workspace's.
- **history**: what the code was. Saves are kept between commits, and a node can be followed
  back through both. Restoring an old version is an edit sent to `workspace`, so it can be
  undone like any other.
- **agents**: running a session that can make tool calls, and saying what it may call. Which
  model or provider is behind a session is known only to this feature's adapters, so other
  providers can be added.
- **tasks**: something you hand to an agent through the IDE, and the record of how it went: its
  questions and its changes, with reasons, to accept or revert. It rests on `agents`. Your own
  edits belong to no task; history records them.
- **protocol** (built): the messages a window or the command line sends and receives. Each message maps
  to one command or one query; it holds no rule of its own.
- **tool_server**: the agent API. Each tool is one command or query, called on behalf of a
  session, checked against what that session may call. An agent has no other way to act and no
  free-text channel.
- **platform**: what the whole project shares: ports for common utilities, such as the clock
  (built), and later the shared database connection and Git access.

## Open questions

These are not settled. A proposal that answers one is welcome (open an issue).

- **The name `workspace`.** It owns the live code; `code` may say that better.
- **Where events are passed on.** Commands are put in order by the lock in `workspace`. Events
  a command returns reach only the reply for now; a feature that asks for them (`history`) needs a
  channel, which could live in `main.rs` or be a boundary of its own.
- **Search and the code index.** Whether they are a port of `workspace` or a feature of their
  own.
- **Subagents.** Whether a subagent an agent starts inherits the tool server and the ban on
  plain file edits. This needs a short experiment.
- **Who builds a task's document.** A task is shown in the buffer, but `documents` knows nothing
  about tasks. One proposal: `tasks` rests on `documents` and hands it finished blocks.
