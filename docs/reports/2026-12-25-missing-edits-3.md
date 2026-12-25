# The missing edits, part 3: report, 2026-12-25

What part 3 built, what trying it with the installed Claude Code showed, the measurement, and the
choices the build made. The design is in
[the missing-edits spec](../superpowers/specs/2026-12-24-missing-edits-design.md) (sections 5.11
and 9, calls 23 to 33); the reports of the earlier parts are
[part 1](2026-12-24-missing-edits-1.md) and [part 2](2026-12-24-missing-edits-2.md).

## What was built

- **Four more languages.** TOML, Markdown (blocks only), JSON and YAML files have nodes, picked by
  the file's name: `.toml`, `.md`, `.json`, `.yml` and `.yaml`. Any other file, and any text that
  does not parse cleanly, is still one node. Four crates were added: `tree-sitter-toml-ng`
  0.7.0, `tree-sitter-md` 0.5.4, `tree-sitter-json` 0.24.8 and `tree-sitter-yaml` 0.7.2. The
  kernel did not change, and no expected value of a Rust file did.
- **The trees fit the rules of lines.** The adapter tidies what each grammar gives: a node ends at
  its last character that is not white space; a comment is moved to the node it is written beside
  (the comments above a TOML table go with it, a YAML comment goes with the pair below it); wrapper
  nodes are left out. Markdown gets at least one blank line beside a block, except beside the
  lines of a list, a table and a code block.
- **Containers keep their id.** Add a dependency to `Cargo.toml` and the id of `[dependencies]`
  still works. In these languages the one exact edit replaces the white space between the text
  above and the text below, with the white space that belongs there put back. Rust keeps its way.
- **A rename to another grammar refuses old ids.** `a.md` to `a.yaml` gives other nodes, so an id
  read before is refused by every command. Such a rename opens a file that was not open, so that
  there are steps to refuse with (spec 5.8).
- **A guard in front of the YAML grammar.** Its scanner aborts the whole process on a text whose
  blocks are nested 254 or more deep, which would take a serving core, and every unsaved edit,
  with it. A text that may open more than 140 blocks inside one another has one node, and the
  parse stops at its first error.
- **A new refusal, `ChangesANodeBeside`** (wire name `changes_a_node_beside`), for a YAML edit
  that would give a value beside it another text, as when deleting `# off` turns a comment into a
  line of the script above it.
- **The words.** The instructions at `initialize` say that the tools work on the five kinds of
  file and that any other is one node, and name the kinds `section` and `pair`; the descriptions
  of `insert_node` and `delete_node` no longer talk of doc comments only. `CLAUDE.md`,
  `CONTRIBUTING.md`, `README.md` and `docs/architecture.md` say the same.
- **Tests.** 614 in all, none calling a model: the trees of each language, the edits in each (with
  `\r\n` line ends and a property test over the repository's own Markdown, TOML, JSON and YAML
  files), ids across a rename, the new refusal in the protocol, the command line and the tools,
  and `an_agent_changes_a_table_and_a_manifest`, which adds a table row and a dependency through
  the running program and checks both files on the disk.

The full check list passes: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` (614 passed, 0 failed), `spellbook check` and `spellbook sync --check`. Only macOS
was run here; CI proves Linux and Windows.

Also in this part, a few small fixes: text put after a bare `---` in YAML is no longer refused as a
change to a value beside it, the misplaced doc comment in `tests/workspace_insert.rs` moved to its
constant, and the new refusal has tests for its wire name and its words.

## The dry run

Done with Claude Code 2.1.337 in print mode, on a clone in a folder made by `mktemp -d`, checked
out at the commit before this one (`53feb18`), with this part's `CLAUDE.md` copied in (not yet
committed). The release build of this tree was put first on the path for both the core and
`claude`; nothing was installed. Every `CLAUDE_CODE_*` variable and `CLAUDECODE` was unset. The
command was `claude -p --model haiku --no-session-persistence --max-budget-usd 0.50`, with the ten
`mcp__sorcerer__` tools, Read and Grep allowed and Edit, Write and NotebookEdit denied, and this
prompt on standard input:

> With the sorcerer tools only: in docs/measurements/2026-12-24-missing-edits.md, add the row
> `| 4 | 3.15 ms | 3.36 ms | 3.60 ms | 3.04 ms | 3.60 ms |` after the last row of the first
> table; in Cargo.toml, add `thiserror = "2"` after `serde_json = "1"` under [dependencies]. Save
> both.

(The page has two tables, each ending in a row `| 3 |`, so the row has to go in the first.)

| run | what happened | turns | cost |
|---|---|---|---|
| 1 | Did the whole task with the sorcerer tools and said so. The row stands under row 3 of the first table, and `thiserror = "2"` directly below `serde_json = "1"`. Both files are saved; the core said `nothing unsaved` afterwards. `git status` in the clone showed only those two files (and `CLAUDE.md`, copied in). | 10 | $0.0081 |

One run was made, and it worked, so no second was needed. Nothing in the tools' words stopped it,
so no word was changed because of it. This says little about other models or other wording. The
core was stopped, the folder removed, and no `sorcerer-ide` process was left.

README.md has no table, so the hand run asks for a row in a page under `docs/measurements/`.

## The measurement

`nodes`, `insert_node` and `delete_node` on `docs/architecture.md` (422 lines, 256 nodes), 100
calls each, three runs: p50 3.26, 3.26 and 3.33 ms for `nodes`; 3.36, 3.47 and 3.33 ms for
`insert_node`; 3.21, 3.21 and 3.28 ms for `delete_node`. The reply of `nodes` with no filter is a
count of 253 bytes (a file with over 200 nodes); the whole list at the command line is 256 lines
and 27,166 bytes. See [the measurement](../measurements/2026-12-25-missing-edits-3.md). There is no
budget.

## The hand run

To come, by the maintainer, with `cargo install --path .` first. The hand runs of parts 1 to 3 are
put off until the IDE is in daily use, and one session can do all three.

1. `sorcerer-ide serve` in one terminal; `claude` in another, and ask: "With the sorcerer tools
   only: in docs/measurements/2026-12-24-missing-edits.md, add the row `| 4 | 3.15 ms | 3.36 ms |
   3.60 ms | 3.04 ms | 3.60 ms |` after the last row of the first table; in Cargo.toml, add
   `thiserror = "2"` after `serde_json = "1"` under [dependencies]. Save both."
2. `git diff` shows those two lines and nothing else.
3. `sorcerer-ide stop`.
4. `git checkout -- Cargo.toml docs/measurements`; `git status` is clean.

What was seen: _(not yet run)_

## Choices the build made

For the maintainer to confirm or overrule. Each is in the spec, section 9.

1. **A rename may open a file.** Spec 5.8 said a file that is not open is not opened. When the new
   name gives other nodes it is now opened, since `nodes` does not open a file, and "list, rename,
   use the old id" would have named another node. Cost: small.
2. **A YAML file with `|+` and a blank line after it has one node**, as has one with a longer line
   of white space below a block scalar. Those lines are the value, and the rules of lines take
   every blank line between two nodes for spacing. Cost: such a file is replaced whole.
3. **The depth limit of 140 blocks** for YAML, with the stop at the first error. It leans on the
   words of one tree-sitter log message to know an error was met; a test aborts if they change,
   and `Cargo.lock` pins the version. Cost if wrong: a crash after an upgrade, seen by that test.
4. **Containers keep their id** by a different edit in the four languages (spec 5.3).
5. **`ChangesANodeBeside`** is a new refusal in the protocol and the tools, in words of its own.

## Known limits and open items

The spec's section 5.11 has the list. In short:

- A container loses its id when a comment changes sides in an edit (a YAML sequence, a TOML table
  with no pair, and a Rust `where` clause at its end); the reply says the node is gone.
- Deleting a Markdown block can join the blocks around it, and a markup line such as a closing
  fence is a node that can be deleted alone.
- After a rename to another grammar, any return to a text known before it (a discard, an undo by
  `replace_node`, a change taken in from the disk) and one more edit, `read_node` and
  `insert_node` can take an old id for a new one; so can a file that is not open and is moved by
  `git mv` to a name of another grammar. The spec has the example and the fix.
- An error that says the change "would leave the file with a parse error" is also given when a
  YAML text would nest too deep. The words are not quite right for it.
- A YAML file that ends in a block scalar with no line end gets one when text is put after it.
  New text of several lines with `\n` put into a `\r\n` file keeps its own line ends. The YAML
  grammar reads some text lines that start with `#` after `- > # note` as comments.
- A YAML file of more than 32,767 lines has one node (the grammar's line number is 16 bits).
- Only the first line of a text put in is indented for you. In YAML a later line with the wrong
  indent lands in another place with a clean parse and no refusal. The dry run did not meet it:
  both its edits were one line. The words say so; a guard comes later.
- Edit and Write are still allowed. Part 4 switches them off.
