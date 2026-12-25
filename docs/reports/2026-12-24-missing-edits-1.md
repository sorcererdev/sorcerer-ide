# The missing edits, part 1: report, 2026-12-24

What part 1 built, what trying it with the installed Claude Code showed, and where the build
differed from the plan. The design is in
[the missing-edits spec](../superpowers/specs/2026-12-24-missing-edits-design.md).

## What was built

- **`create_file` and `insert_node`**, in `workspace`, `protocol`, `cli` and `tool_server`. The
  agent now has seven tools: `nodes`, `read_node`, `replace_node`, `insert_node`, `create_file`,
  `save_file` and `unsaved_files`. At the command line, `create` and `insert`.
- **A node and its lead, and the lines a unit stands on** (`unit`, `line_facts`, `insertion` in
  `workspace`'s domain): the spacing, the indent and the refusal of a unit that shares a line.
- **What the workspace last saw on the disk**, as three states (a version, not there yet, gone),
  and a new file written whole and linked into place, so a save never writes over a file that has
  appeared. Discarding a never-saved file gives `FileDeleted`.
- **A path with nothing at it has a spelling**, so a link in the middle of a new path is refused
  as it is for a file that is there.
- **The repository in step:** `CLAUDE.md` (new functions and new files go through the core; the
  ordinary file tools are left for deleting, renaming and files that are not Rust),
  `CONTRIBUTING.md`, `README.md`, `docs/architecture.md` and the spec.
- **A test of the whole program** (`an_agent_makes_a_file_and_adds_a_test` in `tests/program.rs`):
  steps 1 and 2 of the example through `sorcerer-ide tools`, two saves, and the disk holding the
  expected files.

## The dry run

Done by the builder, with Claude Code 2.1.337 in print mode, on a clone of the repository in a
temporary folder, with a core started there from the release build. Every `CLAUDE_CODE_*`
variable and `CLAUDECODE` was unset. The command was `claude -p --model haiku` with
`--no-session-persistence`, `--max-budget-usd 0.50`, and only the seven `mcp__sorcerer__` tools,
Read and Grep allowed. The clone had this branch's `CLAUDE.md` copied in (not yet committed). The
prompt, as the maintainer's hand run will give it:

> With the sorcerer tools only: in tests/clock.rs, add a test after the second one that two
> fixed clocks set to one time agree. Then make tests/system_clock.rs with a copy of the system
> clock's test. Save both.

| run | what happened | cost |
|---|---|---|
| 0 | Never reached the model: the prompt was read as a value of `--allowedTools`. Not counted. | none |
| 1 | `nodes`, `read_node` of the three tests, `insert_node` after `113@f5742195.5ba67b5e` (the reply: lines 37 to 44, with the two new nodes and the text as it landed), `save_file`, `create_file`, `save_file`. Then Bash `cargo test`, which print mode refused; the agent said so and did not claim the tests ran. 16 turns. | $0.0099 |

After the run the core said `nothing unsaved`; `git status` in the clone showed `tests/clock.rs`
changed and `tests/system_clock.rs` new; `cargo test --test clock --test system_clock` in the
clone: 4 passed, then 1 passed. The new test sat after the second one with one blank line on each
side, as the example shows.

Nothing in the tools' words stopped it. It used no tool of its own for the change. It gave the
whole node id at the first try. It sent its text with a leading blank line; the core dropped it.
The agent's own test is not the example's (it wrote two `&dyn Clock` references), which is fine:
the example's numbers are fixed by the program test, not by the model.

One run was made, and it worked, so no second was needed. This says little about other models or
other wording.

## The measurement

One `insert_node` call through the bridge on `src/kernel/kept.rs` (1,172 lines, 6,320 nodes), 100
times after the same function, took 3.14 ms at p50, 3.38 ms at p90 and 3.59 ms at p99 (the first of
three runs; the others are within 0.2 ms). See [the measurement](../measurements/2026-12-24-missing-edits.md).

## The hand run

To come, by the maintainer, with `cargo install --path .` first:

1. `sorcerer-ide serve` in one terminal; `claude` in another, and ask: "With the sorcerer tools
   only: in tests/clock.rs, add a test after the second one that two fixed clocks set to one time
   agree. Then make tests/system_clock.rs with a copy of the system clock's test. Save both."
2. `cargo test --test clock --test system_clock`: 4 and 1 pass.
3. `sorcerer-ide stop`, `git checkout -- tests/clock.rs`, `rm tests/system_clock.rs`; `git status`
   is clean.

What was seen: _(not yet run)_

## Decisions the build changed or settled

For the maintainer to confirm or overrule. Each is also written into the spec.

1. **The edit goes in at the start of the next line**, byte 1,266 in the example, not 1,265. The
   text is the same. At the line end, 963 of 5,880 inserts lost a comment's id.
2. **The grammar's own root node counts as the file's root** (node 1, `source_file`, in Rust).
3. **`insert_node`'s reply gives the list and then the text as it landed.** The agent reads its
   own text once more.
4. **Discarding a never-saved file gives `FileDeleted`**, so a history does not show a file made
   and never gone.
5. **A new file whose path has come to mean another file is "changed on disk"**, not another
   spelling, so `status` and `stop` still answer.
6. **A path with nothing at it is checked for its folders by every command.** `nodes linked/new.rs`
   now says "use `src/new.rs`" where it said "no such file".
7. **A new file is written whole beside its place and linked into place.** Without hard links it
   is made with `create_new` in place; a crash there can leave half of it. That fallback was tried
   by hand on one kind of disk and no test covers it.
8. **`NothingBesideTheRoot` does not name `delete_file` yet.** Part 2 does.
9. **An empty text, for an insert and a replace alike, gets "the new text is empty. Nothing was
   changed." from the tools.** The command line says "the new text is empty."
10. **`create` and `insert` at the command line take standard input exactly.**
11. **Open issues #2, #5 and #9 were not touched.**

Rulings made while building, beyond those:

- **A node replaced whole is followed by a guess, so its old id is refused for an insert.** After
  `replace_node` on a whole node, the agent must use the id from the reply to put something beside
  it. It costs an agent one step. `CLAUDE.md` says so.
- **A leading sibling leads when it ends on the line just above the next node of the run, or on
  the same line.** So `#[test] // slow` above a function leads, and an insert before the function
  goes above the attribute. This outranks the first draft of section 5.2 and is written into it.
  `#[test] fn a() {}` on one line is one unit.
- **A blank line still ends the lead, also between `#[test]` and its function.** An insert before
  such a function lands between them, so the new function takes the attribute. rustfmt leaves such
  a blank line alone. Section 5.2 records it as a known limit.
- **An insert beside a node in the lead of the node below it uses that node's whole unit.** `after`
  a `#[test]` lands below its function, and `before` the second of two `///` lines lands above the
  first. Before the final review, such a text went in between the two, and the function stopped
  being a test. The rule is the insert's own, so part 2's delete can still take one attribute
  alone. It costs this: `insert_node` cannot put anything between an attribute and its item;
  `replace_node` can. A comment that leads nothing is still a place of its own.
- **`before: ""` beside a real `after` counts as left out, as `null` does**, and the other way
  round, since agents fill in every argument. It costs that an empty id given by mistake is not
  reported. With both empty, the call is refused for having no place.
- **`create_file` accepts a path beneath an open file that is not saved yet**: `src/x/new.rs` while
  `src/x` is a new file. It costs a save in part: once `src/x` is saved, `src/x/new.rs` has no
  folder to be in, so it shows as changed on disk and its save is refused. `status` shows it, and
  a discard clears it.
- **A left-over temporary file is taken away and never written to** (a crash after the link can
  leave it as a second name of the real file).
- **The tools' reply text and the command line's are separate functions with the same words**, as
  before. **`ToolOutcome::{Inserted, Created}` hold fields, not the commands' reply types**, since
  `spellbook check` forbids a query from importing a command's types.

## Known limits

- An existing file with unsaved edits whose path becomes a folder, or lies beneath a file, makes
  `status`, `save-all` and `stop` refuse as a disk error, and blocks its own discard. This was so
  before this step.
- A node with a comment after it on its line (`pub b: u8, // why`) cannot be inserted beside, on
  either side, nor by naming the doc comment or attribute that leads it. Replacing the node around
  it is the way on. Part 2's delete meets it too.
- No new group can be started between two groups that stand tight: text after the last `use` joins
  the `use`s, text before the first `const` joins the `const`s, and blank lines given at the ends
  of the text are dropped.
- A blank line ends the lead even under an attribute (see the rulings above).
- A text with `\n` put into a file with `\r\n` keeps its own line ends inside, so the file has
  both. `replace_node` does the same.
- On a disk that ignores case, of two new files in `src/Deep/` and `src/deep/`, the second saved
  stays open under its old name until the core stops. Nothing is lost: each command on that name
  is refused with the name to use.
- A link that leads nowhere at a new file's path: the create is accepted, and every save is refused
  as changed on disk while `status` says it has not moved.
- A new file's save that fails after making folders leaves the folders.
- An insert after a doc comment that ends a file with no final line end changes that comment's id.
- A file with a byte order mark: its first item is refused as sharing a line. A `\` escape alone
  on a line of a multi-line string counts as a place.
- A file that is not Rust has one node, the file, until part 3 gives the other grammars.
- Windows was only type-checked for the new disk code; CI proves it.
- A test of the unwritable-file case panics when the tests run as root.

## Where the generators and `spellbook check` did not fit

Each line is a gap to report to spellbook.

- `new command` has no hole for the outcome struct or the `///` example, and its first `//!` line
  is over 100 columns with a long purpose; it was rewrapped by hand.
- No generator makes a domain file (`last_seen`, `node_line`, `line_facts`, `unit`, `insertion`);
  `spellbook sync` added their module lines.
- `spellbook check`'s `queries-call-no-command` forbids a query from importing a command's reply
  type, so `ToolOutcome` copies the fields.
