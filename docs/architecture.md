# Architecture

This is how the core of the Sorcerer IDE is put together, for someone opening the code for the
first time. It says what is agreed, what is built, and what is still open. Built so far are the
kernel, `workspace`, `agents`, `protocol` and `tool_server`, the `cli` queries and the program
that joins them; the rest is planned, and the sections on boundaries say so where it matters.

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

- **`domain/`** uses the kernel and the standard library, and the vocabulary a lower feature
  re-exports, and nothing else. (`agents`' domain names `workspace`'s `SessionNumber`, the number
  of a session, which `workspace` records as an author and so must own. `spellbook check` does not
  see this exception.) Its functions take values and return values, so it is tested without
  doubles.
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

  Built: kernel, workspace, agents, protocol, tool_server. Both ways in rest on workspace and
  agents; neither calls the other. agents rests on workspace for one type only (the session's
  number).

   platform (clock, database, Git) sits beside them all; the kernel never uses it.
```

The stack is a first cut: the exact order, and whether `tasks` rests on `documents`, are among
the open questions below. As built, `agents` has no port of its own and uses the clock; it rests
on `workspace` for `SessionNumber`, and both `protocol` and `tool_server` rest on `agents` and
`workspace`.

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
- **`protocol`** has one function from a request to a reply (`answer`), and `serve`, `listen` and
  `send`. Its message types live in `messages.rs`, a public file beside `main.rs`, so `cli` and
  the clients can name them while `internals/` stays private. Its one port, `Link`, has a socket
  adapter (`socket_link`, over the port `CoreSockets` of `platform`; one JSON object per line) and
  an in-memory double. It holds no rule: each message maps to one command or query, of
  `workspace`, or of `agents` for `sessions`.
- **A connection that stays open.** A connection carries one request and its reply, unless its
  first request is a `Watch` answered `Ok`: then the core keeps it, and answers its later requests
  in order, one reply each, with no limit on the time between them. The client's side is the
  commands `watch`, `ask` and `next_reply` (a `Watched` connection). It ends when the client drops
  it or the core stops; the platform's `Listener::stop` ends the core's wait on it, so `serve`
  still returns. A line of 16 MiB with no line end closes that connection only.
- **Closing is a state of `workspace`.** `close_workspace` (what `stop` calls) closes it under the
  command lock, and every command or query after that is refused as `closed`. So a request that
  arrives while the core stops is either done before the close, where it counts as unsaved, or
  refused after it; it is never done and then lost.
- **Where commands are put in order** is settled: one lock inside `workspace`. The second way in
  (`tool_server`) reaches the same commands, so the same lock puts them in order, whoever sends
  them.

- **What the workspace last saw on the disk** is one of three states (`LastSeen`), where it was
  once a version or "nothing". A **version**: the disk held that version, and a save writes over
  it only while the disk still does. **Not there yet**: the file was made here with
  `create_file` and never written, so a save is meant to put it there, and writes it only while
  the path is still empty. **Gone**: the file was there and went missing under unsaved edits, and
  a save never writes over that. A new file whose path has come to mean another file (a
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
  A file that is not open is not opened.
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
  `open_session`, `name_client`, `close_session`. Queries: `sessions` and `may_call`. The client's
  name and version are text from outside: `Client::cleaned` is the only way to make one, and it
  keeps 64 characters each and drops anything that is not a letter, a digit, a dot, a dash or a
  space. What the client says decides nothing; the session is the connection.
- **`tool_server`** speaks the Model Context Protocol (MCP), one JSON object per line, read and
  written by hand with `serde_json` in `commands/answer_message.rs`, `commands/call_tool.rs` and
  `queries/tools_of_session.rs`; `messages.rs` holds only `ToolDescription` (no async runtime).
  One connection is one session: it opens the session, answers each line in order with at most one
  line back, and closes the session when the connection ends. `answer_message` takes a session and
  one line and gives a reply or nothing, so tests need no socket. A tool call goes through
  `agents::may_call`, then one command or query of `workspace` with `Author::Session(n)`. The ten
  tools are `nodes`, `read_node`, `replace_node`, `insert_node`, `delete_node`, `create_file`,
  `delete_file`, `rename_file`, `save_file` and `unsaved_files`. It holds no
  rule about code: a refusal is `workspace`'s, put in words for an agent. The server's name is
  `sorcerer`, so Claude Code shows the tools as `mcp__sorcerer__nodes` and so on.
  - A refusal is an ordinary answer with `isError` set. `arguments` that is not an object, and an
    unknown tool, are the MCP error -32602; a line that is not JSON is -32700; a line that is
    not a request (a `result` with no `method`, say) is -32600; any other method with an id is
    -32601. U+2028 and U+2029 are escaped in every reply.
  - `nodes` answers a list of more than 200 nodes with a count for each kind, and asks the agent
    to narrow by `kind` or `lines`. The command line's `nodes` is unchanged. `nodes` lists the
    root twice, as `file` (node 0) and `source_file`, as `workspace` does.
  - A message may be 16 MiB, room for a whole file; a longer line is answered with one error
    and ends that session. A panic while answering a message ends that session only.
  - Its one port, `SessionLink`, has a socket adapter and an in-memory double. `bridge` is the
    client's end, run by `sorcerer-ide tools`: it copies standard input to the socket and the
    socket to standard output, and prints anything else on standard error. It ends when its
    input ends or the core closes the connection (`the core closed the connection`; not "stopped",
    since a line over the limit or a panic also ends one session while the core goes on).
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
  its replies can hold `stop` up for 30 seconds for each write the core makes to it; one that
  reads a little every 29 seconds can hold it for longer.
- **Subagents share their parent's session.** A subagent Claude Code starts sees the tools, and
  its calls arrive on the same pipe with nothing to tell them from the parent's, so there is one
  session for each Claude Code process (found by an experiment, 2026-12-23). Whether a subagent
  should be known apart is left to the step that gives sessions different grants. The deny rule
  for Edit and Write (`.claude/settings.json`) binds a subagent too: tried with Claude Code
  2.1.337, one told to use Edit was refused.

## The boundaries (planned, not built)

None of these exists yet except `kernel`, `workspace`, `agents`, `protocol` and `tool_server`
(built, as above) and `platform` (the clock and the core's sockets). They arrive one at a time,
each made with the `feature` generator.

- **kernel**: text, the syntax tree, node ids, versions and edits, each edit marked exact, moved
  or guessed. Plain types and pure functions, used by everything above.
- **workspace** (built): the code as it is right now, saved or not. Every change to code goes
  through it, whoever makes it, and it refuses a change to a node that changed since the author
  read it.
- **documents**: the single buffer you edit, an ordered list of blocks, most of them live
  references to nodes in the code. It holds no code of its own; it shows the workspace's.
- **history**: what the code was. Saves are kept between commits, and a node can be followed
  back through both. Restoring an old version is an edit sent to `workspace`, so it can be
  undone like any other.
- **agents** (built, as above): the sessions connected now, and what each may call. Still to
  come: running a session, and the port for the provider behind it. Which model or provider is
  behind a session is to be known only to this feature's adapters, so other providers can be
  added.
- **tasks**: something you hand to an agent through the IDE, and the record of how it went: its
  questions and its changes, with reasons, to accept or revert. It rests on `agents`. Your own
  edits belong to no task; history records them.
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
- **Where events are passed on.** Commands are put in order by the lock in `workspace`. Events
  a command returns reach only the reply for now; a feature that asks for them (`history`) needs a
  channel, which could live in `main.rs` or be a boundary of its own.
- **Search and the code index.** Whether they are a port of `workspace` or a feature of their
  own.
- **Edits made with Claude Code's own tools.** Its Edit writes to the disk, and the core takes
  that in as an outside change. A session with unsaved edits in that file then cannot save it
  (`changed on disk since it was opened`) and cannot discard; the person settles it with
  `sorcerer-ide discard`. `CLAUDE.md` says how to stay clear of it. Switching off the plain file
  tools now waits for the last part of the missing edits.
- **Who builds a task's document.** A task is shown in the buffer, but `documents` knows nothing
  about tasks. One proposal: `tasks` rests on `documents` and hands it finished blocks.
