# Sorcerer IDE

An IDE that rethinks editing around definitions instead of files, built for working with agents
through a fixed API.

The aim: you edit one buffer made of live references to the definitions you care about, wherever
they live. Every node of the code has an id that survives edits, so the IDE can follow a
definition over time and say who changed it and why. Agents work through the same core as you
do, by a fixed set of tools: there is no chat and no free-text channel, and each thing an agent
may do is an explicit, named command.

This repository is the core: the part that holds the code, the edits, the history and the agent
sessions, and that windows, the command line and agents talk to.

## Getting started

The window runs on macOS. In this repository:

```sh
cargo install --path .         # the core
cargo install --path window    # the window
sorcerer-ide serve             # in one terminal, and leave it running
sorcerer-ide-window            # in a second terminal
```

The window opens with your code on the left and your notes on the right, and each says what it is for while it is empty.
`ctrl-h` and `ctrl-l` go from one to the other.

The code is one **buffer**. You fill it with **blocks**: a function, a type, a section of a document, or a whole
file. You edit them there, and saving writes each back to its own file. The text has Vim's keys. Press `space` and wait
to see what you can do next; `escape` gives up what you began.

### Find code and put it in the buffer

| Key | What it does |
|---|---|
| `space e` | opens the tree of the files |
| `space a` | finds a definition by a few letters of its name |
| `space f` | finds a file by its name |
| `space s p` | searches the text of all files |
| `space s s` | searches the lines in the buffer |
| `space z` | shows the whole file of a block, and goes back |
| `space x` | takes the block out of the buffer; its file stays as it is |

### The tree of the files

| Key | What it does |
|---|---|
| `j` and `k` | go down and up |
| `enter` on a folder or a file | opens it or closes it; a file opens into its definitions |
| `enter` on a definition | puts it in the buffer, or takes it out again |
| `cmd-enter` | puts the whole file, or the definition, in the buffer |
| `o` | does the same as `cmd-enter`, and takes you to the code |
| `h` | closes the folder or the file, or goes out to the one around it |
| `q` or `space e` | closes the tree |

A `●` beside a row says that all of it is in the buffer, and a `◦` that a part of it is. A click does what `enter` does.

### Edit and save

| Key | What it does |
|---|---|
| `i`, then `escape` | types, and stops typing |
| `u` and `ctrl-r` | undo and redo, also for blocks that you added or took out |
| `space w` | saves |
| `space n` | makes a new file |
| `space h` | shows older versions of the definition; `enter` brings one back |

### Work with an agent

This starts your own `claude` program, which has to be installed and logged in.

| Key | What it does |
|---|---|
| `space t` | gives an agent a task about the code at the cursor |
| `space q` | asks a question, which changes no code |
| `space r` | lists the tasks and what they changed: `a` accepts, `x` rejects, `enter` goes to the code |
| `space k` and `space b` | keep the change at the cursor, or take it back |
| `space p` | goes to your notes, and back to the code |
| `space v` | shows the code or your notes alone, and both again |

In your notes `space o` begins a text, `space q` a question and `space t` a task, each in a block of its own. `enter` gives
the block to an agent, and what it says comes right below. `alt-j` and `alt-k` move a block, a question with its answer, and `tab`
closes one to its header. Where the agent offers to show you code, `enter` on its answer does.


[CONTRIBUTING.md](CONTRIBUTING.md#running-the-window) has every key in detail, and how to change them.

## Status

Early. What is here is the layout, the rules that keep it, the generators that add to it, and a
core you can drive from the command line or let a coding agent use. The plan, in small steps,
each ending with something you can run:

1. The repository and its rules (this step).
2. The kernel: text, the syntax tree, node ids and edits, with benchmarks.
3. One thin path through every layer: open a repository, read a node, change it and save it,
   driven from the command line.
4. Agents and the tool server: an agent session edits this repository through the core (built;
   see [the report](docs/reports/2026-12-23-agent-way-in.md)). Try it: run `sorcerer-ide serve`
   in this repository, then start Claude Code in it. `.mcp.json` connects it to the core.
   Step 5 gave the core the edits it lacked, in four parts, and is done: the core can insert a
   node, delete a node, make a file, delete a file and rename a file, as well as replace a node
   (see the reports of [part 1](docs/reports/2026-12-24-missing-edits-1.md) and
   [part 2](docs/reports/2026-12-24-missing-edits-2.md)); TOML, Markdown, JSON and YAML files have
   nodes ([part 3](docs/reports/2026-12-25-missing-edits-3.md)); and in this repository Claude
   Code's own Edit and Write are switched off, so every change to a file goes through the core
   ([part 4](docs/reports/2026-12-25-missing-edits-4.md)). The hand runs are put off until the IDE
   is in daily use.
5. Documents and the window, with basic keys. All four parts are built: on macOS,
   `sorcerer-ide-window` shows a document of pieces of the repository's files in color, moves, selects, copies and
   edits, undoes and saves, and shows what an agent changes as it is made. `space a` finds a definition anywhere in the
   repository by a few of its letters and adds it, `space f` opens a file in the same way, also one that Git ignores,
   `space e` opens the tree of the files and their definitions beside the text, to add from,
   `space n` makes a new file, `space z` shows the whole file of a piece and goes back to the piece,
   `space x` takes a piece out and `space X` all of them, and `space d` deletes the definition at the cursor from its file
   once `y` has answered; in a list `ctrl-n`, `ctrl-p` and the arrows choose,
   `enter` accepts and `escape` goes back. `space t` gives an agent a task about the code at the cursor, and `space r`
   lists what agents changed, to accept or reject. A file may be
   named when the window starts, or none: an empty document has a start page with the keys to begin with, and there
   `space t` asks an agent to bring code. The core and the
   window can be installed from `main`. See the reports of
   [part 1](docs/reports/2026-12-26-window-1.md), [part 2](docs/reports/2026-12-26-window-2.md),
   part 3: [the core's half](docs/reports/2026-12-26-window-3-core.md) and
   [the window's](docs/reports/2026-12-27-window-3-view.md), and part 4:
   [the core's half](docs/reports/2026-12-29-window-4-core.md) and
   [the window's](docs/reports/2026-12-29-window-4-view.md).
6. History. The core that serves keeps what each file was, at each save and after each change of an agent, for good and
   outside the repository. `space h` shows the versions of the definition at the cursor, and what each changed. `enter`
   brings one back into the code, not saved, and one `u` takes that back. CONTRIBUTING.md says
   [where it is and how to delete it](CONTRIBUTING.md#deleting-a-history).
   Tasks dispatched to agents from the IDE are built: `space t` gives one, `space q` asks a question that changes
   nothing, and `space r` lists them with what
   they changed. So are a person's own notes, behind the code or beside it: `space p` goes there and back, `space v` shows
   both side by side, and `enter` gives a question or a task among them to an agent. `space k` keeps what an
   agent changed under the cursor and `space b` takes it back.

## Layout

Three crates in one Cargo workspace. The core is the root crate, laid out by feature: the path
says what the code is for. `view/` is what the window shows, as plain values with no toolkit, and
`window/` draws it (macOS only for now).

```
src/                 the core
  main.rs            the program: serves, connects an agent or sends a request; builds the
                     adapters and injects them
  lib.rs             module declarations only, so tests/ can reach the features
  kernel/            pure types and functions: text, the tree, node ids, edits. No I/O.
  platform/          project-wide ports, such as the clock and the core's sockets, with their adapters
  cli/               the command line as pure queries: arguments to a request, a reply to text
  workspace/         the code as it is now: open files, nodes, edits, saves
  agents/            the sessions connected now, and what each may call
  documents/         named lists of blocks, each a stretch of one file
  protocol/          the messages of the command line's socket
  tool_server/       the agent's tools, spoken in the Model Context Protocol
  <feature>/         one folder per feature, made by the generator:
    main.rs          builds the feature, with real adapters or in memory
    commands/        the only code that changes state
    queries/         read, and change nothing
    internals/       private to the feature: domain/, ports/ and adapters/
tests/               service-level tests, through commands and queries
view/                what the window shows, as plain values; its link to the core is src/link/
window/              the window: the toolkit (GPUI) and one element that paints a frame
docs/                how the core is built (start with architecture.md)
.sorcerer/           the repository's rules and generators, for the Sorcerer tools
```

[docs/architecture.md](docs/architecture.md) explains each part and the rules between them.

## Building and checking

You need Rust (the stable channel; `rust-toolchain.toml` asks for `rustfmt` and `clippy` too).

```sh
cargo build --workspace
cargo run -- serve                         # runs the core for this repository
cargo run -- nodes src/main.rs             # in a second terminal: one request to the running core
cargo run -p sorcerer-ide-window -- src/main.rs   # macOS: a window on that file (the core must serve)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo bench -p sorcerer-ide
cargo bench -p sorcerer-ide-view
```

The layout's rules are checked by `spellbook`, one of the
[Sorcerer](https://github.com/sorcererdev/sorcerer) tools:

```sh
spellbook check          # the architecture rules in .sorcerer/spellbook/rules.toml
spellbook sync --check   # the module lists in mod.rs and lib.rs are up to date
```

CI runs all of these on every pull request. [CONTRIBUTING.md](CONTRIBUTING.md) says how to
install spellbook and how to add a feature.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).
