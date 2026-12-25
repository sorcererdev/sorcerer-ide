# Contributing

Thank you for helping. The project is early: the layout and its rules are in place, and the
features are being built one small step at a time (see the README). Before a large change, open
an issue so we can agree on the shape first.

## Sign off your commits

Every commit is signed off (`git commit -s`). The sign-off certifies the
[Developer Certificate of Origin](https://developercertificate.org/): that you wrote the change,
or have the right to submit it under the project's licence (Apache-2.0).

## Setting up

- **Rust.** `rust-toolchain.toml` asks for the `stable` channel with `rustfmt` and `clippy`. The
  crate uses edition 2024, which needs Rust 1.85 or newer.
- **spellbook**, one of the [Sorcerer](https://github.com/sorcererdev/sorcerer) tools. The
  repository keeps its architecture rules, its generators and its module lists in
  `.sorcerer/spellbook/`, and spellbook checks and applies them. Install it with
  `cargo install sorcerer-spellbook`, or with the installer from a Sorcerer release (CI uses
  the shell installer of a pinned release; see `.github/workflows/ci.yml`).

## Agents and `.mcp.json`

`.mcp.json` at the root tells a coding agent such as Claude Code to start `sorcerer-ide tools`
when it opens this repository. That connects the agent to a core you run with
`sorcerer-ide serve`, so it reads and changes Rust, TOML, Markdown, JSON and YAML files, makes new
files, deletes nodes and files and renames files through the core's ten tools and not by editing
files. It needs `sorcerer-ide` on your path:

```sh
cargo install --path .
```

Claude Code lists the server as waiting for approval until a person has approved it in an
interactive session. Print mode (`claude -p`) starts it without asking. Running it starts
`sorcerer-ide tools` from your path, which only talks to a core you started yourself. You can
do without it: if you do not approve the server, or never install the program, the agent uses its
ordinary file tools and nothing else changes. A file of another kind (a `.txt`, a `LICENSE`) is one
node for the core, and the agent's own file tools may still change any file. No test starts an
agent.

## The checks

CI runs these on Linux, macOS and Windows:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo bench               # the kernel's time budgets (CI only reports them)
```

and these on Linux:

```sh
spellbook check          # the architecture rules (.sorcerer/spellbook/rules.toml)
spellbook sync --check   # the module lists in mod.rs and lib.rs are up to date
```

Run them all before you open a pull request.

## Tests

Tests sit in `tests/` and drive a feature through its commands and queries, with the feature
built in memory by its `main.rs`. Every test is fast, deterministic and isolated, and runs in
parallel with the rest. No test touches the network or calls a model, and none reads the real
clock where a fixed one would do (`FixedClock` in `src/platform/adapters/`).

## Adding code with the generators

New features, commands, queries and ports are made with spellbook's generators
(`.sorcerer/spellbook/generators/`), so every one starts in the same shape. Each prints the files
it will write and the holes it leaves: places, marked with `todo!` and a short instruction, where
the code needs you. `spellbook holes` lists the ones still open.

```sh
# A feature: src/documents/ with main.rs, commands/, queries/ and a private internals/.
spellbook new feature --set feature=documents \
  --set "purpose=the single buffer you edit, an ordered list of blocks."

# A command and a query in it.
spellbook new command --set feature=documents --set command=add_reference \
  --set "purpose=adds a live reference to a node at the end of a document."
spellbook new query --set feature=documents --set query=document_text \
  --set "purpose=the text of a document as the window shows it."

# A port, with its real adapter and in-memory double, wired into the feature's main.rs.
spellbook new port --set feature=documents --set port=document_store \
  --set adapter=sqlite_document_store --set "purpose=keeps each document's blocks between runs."
```

`spellbook show <generator>` lists a generator's inputs; `--plan` on `spellbook new` shows the
files without writing them. Until its holes are filled, generated code compiles with warnings
(unused arguments, a port no command reads yet), so clippy fails on it until the work is done.

## Module lists

The `mod` lines of `lib.rs` and of most `mod.rs` files are spellbook regions
(`.sorcerer/spellbook/regions.toml`): spellbook writes them from the files on disk. To add a
module, create its file and run `spellbook sync`; never type the `mod` line. Delete a file and
`spellbook sync` drops its line. The generators run the sync for you.

## Style

[CLAUDE.md](CLAUDE.md) holds the architecture rules in short and the ten rules for how the code
reads. It is written for coding agents, and it is the guide for people too.
[docs/architecture.md](docs/architecture.md) explains the architecture in full. Scry, another
Sorcerer tool, reviews changed code against the same rules (`.sorcerer/scry.toml`).

Documents and comments use plain words, short sentences and British spelling.
