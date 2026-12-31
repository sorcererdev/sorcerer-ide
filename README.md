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
   both side by side, and `enter` gives a line that was marked as a question or a task to an agent. `space k` keeps what an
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
