# Sorcerer IDE: notes for agents

The core of an IDE that edits code as definitions and works with agents through a fixed API.
One Rust crate, laid out by feature. [docs/architecture.md](docs/architecture.md) explains it in
full; this file is the short form.

## The architecture rules

- **Features first.** A feature is `src/<feature>/` with `mod.rs`, `main.rs`, `commands/`,
  `queries/` and a private `internals/` holding `domain/`, `ports/` and `adapters/`. The path says
  what the code is for.
- **Commands change, queries read.** A command is the only code that changes state. A query
  changes nothing and never calls a command; a command may call a query of its own feature.
- **`domain/` uses the kernel and std only, and the vocabulary a lower feature re-exports.** No
  ports, adapters, commands, queries or platform. (`agents`' domain names `workspace`'s
  `SessionNumber`; `spellbook check` does not see this exception.)
- **Ports speak domain and kernel types.** A port is a `Send + Sync` trait named for what the
  feature needs, not the technology behind it.
- **Only a `main.rs` names an adapter.** Commands and queries depend on port traits; the
  feature's `main.rs` builds the adapters (`real()`, `in_memory()`) and injects them.
- **No I/O outside adapters.** No files, processes, environment, network, console, clock or
  randomness in the kernel, a domain, a command, a query, a port or a feature's `main.rs`. Only
  adapters (a feature's, or `platform/`'s) do I/O. Read the time through the `Clock` port.
- **The kernel is pure and alone.** Deterministic and fast, no ports, and it uses nothing else in
  the crate.
- **Features are reached through their commands and queries.** Never through `internals/`. Calls
  go down the stack of features, never sideways or upward; what travels up is an event a command
  returned.
- **`mod.rs` and `lib.rs` hold declarations only.** `lib.rs` exists so `tests/` can reach the
  features; `src/main.rs` is the program and the composition root. This holds everywhere,
  including the test support under `tests/`: every `mod.rs` holds module lines and re-exports.

`src/cli/` is the command line as pure queries (arguments to a request, a reply to text): no
ports, no adapters, no I/O. `src/main.rs` is the program and reads, prints and composes. A
feature's open files are state behind one lock (`workspace`); its public vocabulary is
re-exported by `mod.rs` with `pub use`, and `protocol`'s message types are the public
`messages.rs`.

`spellbook check` enforces the mechanical half (`.sorcerer/spellbook/rules.toml`); scry reviews
the rest (`.sorcerer/scry.toml`). Keep CLAUDE.md, scry.toml, rules.toml and
docs/architecture.md in step.

## Changing code through the core

When the `sorcerer` tools are there (ten of them, `mcp__sorcerer__nodes`, `read_node`,
`replace_node`, `insert_node`, `delete_node`, `create_file`, `delete_file`, `rename_file`,
`save_file` and `unsaved_files`; `.mcp.json` starts them, and a core must be serving with
`sorcerer-ide serve`), change Rust, TOML, Markdown, JSON and YAML files with them: `nodes` to
find a node, `read_node` to read it, `replace_node` to change it, `insert_node` to put new code
beside a node (`after` or `before`, with the id you read), `delete_node` to take a node out,
`create_file` to make a new file, `delete_file` to remove one, `rename_file` to move one,
`save_file` to write a file.

- The tools know five kinds of file, by name: `.rs`, `.toml`, `.md`, `.json` and `.yml` or
  `.yaml`. A file of any other kind (a `.txt`, a `LICENSE`), or one that does not parse, is one
  node: replace it whole. Ask `nodes` for the kind you want: `section`, `paragraph`,
  `list_item` and `pipe_table_row` in Markdown; `table` and `pair` in TOML; `block_mapping_pair`
  and `block_sequence_item` in YAML; `pair` and `object` in JSON. For a table row, a dependency
  or a list item, give the id of its neighbour and use `insert_node`.
- Only the first line of a text you put in is indented for you. Every later line must carry the
  indent it is to have in the file, as `read_node` shows the lines of the node beside it. In YAML
  the indent says what a line is part of, and text that would land outside the place you gave is
  refused: after `      - name: b`, give `- name: c` and `        run: z`, not `  run: z`. In JSON,
  a new last member goes before the last one, with its comma.
- New functions and new files go through the core: `insert_node` and `create_file`. A new file is
  not on the disk until `save_file`, and a node put in is not either.
- Code and entries are deleted through the core: `delete_node` with the id you read. Its lead (the
  attributes and comments above it, or the comment above a pair) and a comment after it on its
  line go with it, and the reply shows everything that was removed. Like any edit it is not on
  the disk until `save_file`.
- Any file is deleted or renamed through the core: `delete_file` (with the id of the file's own
  node, from `nodes` with kind `file`) and `rename_file`. Both are on the disk at once, with no
  `save_file`: unsaved edits of that file stay open and unsaved under the new name, and a
  deleted file's edits go with it. A rename never replaces a file.
- Edit and Write stay allowed, for a file of another kind and for any change the tools cannot
  make. They are not forbidden until part 4 of the missing edits.
- After `replace_node` on a whole node, use the id its reply gives to put something beside it: the
  old id is refused.
- Call `save_file` before running `cargo`, and before using Edit on the same file. A change made
  with `replace_node` is not on the disk until it is saved.
- A file that "changed on disk since it was opened" is for the person to settle: stop and say so.
  Do not work round it.
- The command line's `replace`, `insert`, `delete`, `create`, `delete-file`, `rename`, `save`,
  `discard` and `stop` are the person's: an agent uses the tools, and does not run them from a
  shell. In particular it never runs `delete`, `delete-file` or `rename` from a shell.

## Adding code

- Make new features, commands, queries and ports with the generators, then fill their holes:
  `spellbook new feature|command|query|port --set …` (see CONTRIBUTING.md for examples).
  `spellbook holes` lists the holes still open.
- Module lists in `lib.rs` and most `mod.rs` files are spellbook regions
  (`.sorcerer/spellbook/regions.toml`): add a module by creating its file and running
  `spellbook sync`, never by typing the `mod` line. CI runs `spellbook sync --check`.
- Where a rule cannot be checked by spellbook, do not write a script beside it: note the gap so
  spellbook can be improved.

## Tests

- Tests are at the service level, in `tests/`: build the feature with `in_memory()` and drive it
  through its commands and queries.
- Tests are fast, deterministic, isolated and parallel: no sleeping, no shared state, a fixed
  clock (`FixedClock`), no order between tests.
- No test touches the network or calls a model.

## Other conventions

- Commits are signed off (`git commit -s`).
- Nothing private goes in the repository: no paths on one machine, no private notes or
  repositories, no personal names or addresses.
- Plain words, short sentences and British spelling in documents and comments.

## How the code reads

1. **One level per body.** A function either names its steps or does one step's detail. Never both.
2. **A function that tells a story is short.** The top function of a file reads as the list of
   what happens, in order; each line is a call whose name says the step.
3. **Section comments become function names.** A comment such as `// the units to send, in batches`
   marks where a helper belongs.
4. **Log and report text lives in its own functions** (`log_…`, `…_text`), so the logic reads
   without it.
5. **Helpers sit below their caller, private, in reading order.** A reader goes down the file and
   does not leave it. No helper file of unrelated odds and ends.
6. **Arguments that travel together become a small struct with methods.**
7. **Names.** The established word first; a made-up word only where none exists. No abbreviation a
   newcomer cannot expand (`rq`, `cnt`, `res`). A name says what the thing is for, not how it
   is made (`units_not_yet_reviewed`, not `filter_units`).
8. **Doc comments in plain words, with an example.** A newcomer can follow them: full sentences,
   the real numbers ("at most 3 findings per file"), what a return value means, a short worked
   example where the behaviour is not obvious. No CAPITALISED argument names, no jargon. A comment
   inside a body explains a *why* the code cannot (a rule, a trap), never a *what*.
9. **What the code relies on is a type.** An order, or a step's result that is the next step's only
   input, is a type whose constructor guarantees it. A meaningful `bool` is an enum.
10. **Immutable by default, where it stays readable.** Return new values over `&mut self`; a fold
    over a loop with a flag; recursion with what is left over a reassigning loop. Keep a local
    `mut` when the immutable form reads worse.

**The method:** write the function's story as numbered plain comments in its body, then refactor
until each comment is obvious from the code, then move the story into the doc comment and drop
the inline ones the code now says.

What the rules do not ask for: a wrapper that only renames one call; a helper named after
mechanics (`process_item`, `handle_reply_2`); a split so fine that the detail is more than two
jumps from the story; comments that repeat the code.

clippy stops a function over 100 lines (`clippy.toml`); an exception is an `#[expect]` with its
reason. The limit is a tripwire: a shorter function is still held to the rules.
