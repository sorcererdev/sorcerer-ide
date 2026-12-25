# The missing edits, part 2: report, 2026-12-24

What part 2 built, what trying it with the installed Claude Code showed, the measurement, and
where the build differed from the plan. The design is in
[the missing-edits spec](../superpowers/specs/2026-12-24-missing-edits-design.md); part 1's report is
[here](2026-12-24-missing-edits-1.md).

## What was built

- **`delete_node`, `delete_file` and `rename_file`**, in `workspace`, `protocol`, `cli` and
  `tool_server`. The agent now has ten tools: `nodes`, `read_node`, `replace_node`, `insert_node`,
  `delete_node`, `create_file`, `delete_file`, `rename_file`, `save_file` and `unsaved_files`. At
  the command line, `delete`, `delete-file` and `rename`.
- **A delete works on whole lines.** It takes the node, its lead (attributes and comments above
  it) and the one comment after it on its line, removes their lines with their line ends, and tidies
  the blank lines: none doubled, none left at the start or end of a block. It is refused when the
  node shares its line with other code, or when the result would not parse. The reply shows
  everything that was removed.
- **A comment after a node belongs to its unit**, for insert and delete: `a: u8, // why`. Before,
  both refused that line.
- **`delete_file` and `rename_file` act on the disk at once.** `delete_file` takes the id of the
  file's own node, and refuses the id of a node inside the file. `rename_file` never replaces a
  file, keeps an open file's unsaved edits under the new name, and keeps the ids when the text
  gives the same nodes under the new name.
- **The disk's `Files` port** gained `remove` and `rename`, in the real and the in-memory adapter.
- **The repository in step:** `CLAUDE.md` (the ten tools; Rust code is deleted, and any file is
  deleted or renamed, through the core; the ordinary file tools are left for files that are not
  Rust; an agent never runs `delete`, `delete-file` or `rename` from a shell), `CONTRIBUTING.md`,
  `README.md`, `docs/architecture.md` and the spec.
- **A test of the whole program** (`an_agent_does_the_whole_example` in `tests/program.rs`): the
  five steps of the example through `sorcerer-ide tools`. The disk ends with version D of the clock
  file at `tests/fixed_clock.rs`, the new test file at `tests/system_clock.rs`, and nothing at
  `tests/clock.rs`. Run 20 times in a row: 20 passes.

The full check list passes: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test` (530 passed, 0 failed), `spellbook check` and `spellbook sync --check`. Windows was
type-checked for the disk code in task 4 (clippy for `x86_64-pc-windows-msvc`); nothing was linked
or run on Windows or Linux. CI proves those.

## The dry run

Done by the builder, with Claude Code 2.1.337 in print mode, on a clone in a folder made by
`mktemp -d`, checked out at the branch's commit (`c1a1e01`, before this task's own commit), with
this task's `CLAUDE.md` copied in (not yet committed). The release build of the clone was put first
on the path for both the core and `claude`; nothing was installed. Every `CLAUDE_CODE_*` variable and
`CLAUDECODE` was unset. The command was `claude -p --model haiku --no-session-persistence
--max-budget-usd 0.50`, with only the ten `mcp__sorcerer__` tools, Read and Grep allowed, and the
prompt of the hand run on standard input:

> With the sorcerer tools only: in tests/clock.rs, add a test after the second one that two fixed
> clocks set to one time agree. Move the system clock's test into a new file,
> tests/system_clock.rs, and take out what tests/clock.rs no longer needs. Save both, then rename
> tests/clock.rs to tests/fixed_clock.rs.

| run | what happened | turns | cost |
|---|---|---|---|
| 1 | Did the whole task with the sorcerer tools, saved both files and renamed. It then tried Bash `cargo test` twice, which print mode refused, and said so: "I could not compile or run the tests". It did not claim they ran. | 30 | $0.0168 |

After the run the core said `nothing unsaved`. `git status` in the clone showed `tests/clock.rs`
deleted, `tests/fixed_clock.rs` and `tests/system_clock.rs` new. `cargo test --test fixed_clock
--test system_clock` in the clone: 3 passed, then 1 passed, as the hand run expects. The new test
sat after the second one; the system clock's test and its `use SystemClock` line had moved.

The agent's work was not the example's: it wrote two `&dyn Clock` references for the new test, gave
the new file no doc line, copied `START_OF_2026` into it, and also rewrote the doc comment at the
top of `tests/fixed_clock.rs` (not asked, and sensible). That is fine: the example's numbers are
fixed by the program test, not by a model. One run was made, and it worked, so no second was
needed. This says little about other models or other wording. Nothing in the tools' words stopped
it, and nothing in the program's behaviour was wrong, so no document or code was changed because of
it. The core was stopped, the folder removed, and no core was left running.

## The measurement

One `delete_node` call through the bridge on `src/kernel/kept.rs` (1,172 lines, 6,320 nodes), 100
times, each deleting a `// marker` comment that an untimed `insert_node` had put after
`3296@cab3f8f2.e8e055bf`: p50 3.07 ms, p90 3.21 ms, p99 3.59 ms (the first of three runs; the others
gave p50 3.09 and 3.08, p90 3.22 and 3.26, p99 3.40 and 4.66 ms). Part 1's insert on the same file
had p50 3.14 ms. See [the measurement](../measurements/2026-12-24-missing-edits.md). There is no
budget.

## The hand run

To come, by the maintainer, with `cargo install --path .` first:

1. `sorcerer-ide serve` in one terminal; `claude` in another, and ask: "With the sorcerer tools
   only: in tests/clock.rs, add a test after the second one that two fixed clocks set to one time
   agree. Move the system clock's test into a new file, tests/system_clock.rs, and take out what
   tests/clock.rs no longer needs. Save both, then rename tests/clock.rs to
   tests/fixed_clock.rs."
2. `cargo test --test fixed_clock --test system_clock`: 3 and 1 pass.
3. `sorcerer-ide stop`.
4. `git checkout -- tests/clock.rs`.
5. `rm tests/fixed_clock.rs tests/system_clock.rs`; `git status` is clean.

What was seen: _(not yet run)_

## Decisions the build changed or settled

For the maintainer to confirm or overrule. Each is also in the spec. The plan's nine decisions
stand as written except where marked.

**Overruled during the build**

1. **A rename links, so it never replaces a file (overrules the plan's Decision 3).** The plan made
   the new name with an empty file (`File::create_new`) and renamed over it. The review measured it
   losing files: another program moving a file onto the new name at the wrong moment had the
   empty file replaced, and the moved file lost. Through the real crate, 3,000 rounds each:

   | another program | when | plan's way: lost | now: lost |
   |---|---|---|---|
   | `mv a.rs b.rs` (the same file) | random, 0 to 600 us | 137 | 0 |
   | `mv a.rs b.rs` | as soon as `b.rs` is seen | 2,999 | 0 |
   | `mv c.rs b.rs` (another file) | random, 0 to 600 us | 148, core said `Ok` | 0 |
   | `mv c.rs b.rs` | as soon as `b.rs` is seen | 2,950, core said `Ok` | 0 |

   In the last two rows, `a`'s text is still gone in 2,042 and 3,000 rounds after the change, in
   exactly the rounds where the core said `Ok`: the other `mv` replaced `b.rs` after the rename
   had put `a`'s text there. That is what `mv` does to any file, and the core cannot prevent it.
   Now the core links the file to its new name (which fails when anything is there) and then
   removes the old name, as a new file's save already does. The empty-file way remains as the
   fallback whenever the link is refused for a reason other than the source being gone: a disk
   without hard links such as exFAT, or a system that protects them. Cost: two ways instead of one.
   Between the link and the removal both names exist, so a crash leaves the file twice and loses
   nothing. Windows that remain, named in `src/workspace/internals/ports/files.rs` and the disk
   adapter: another program replacing the old name between the link and the removal; in the
   fallback, a file put at the new name between a refused rename and its clean-up (and, on a disk
   where the link works, the same kind of gap in the undo of a refused removal). A system call that renames
   without replacing (through the `rustix` crate) would close them but adds a dependency: the
   maintainer's choice.

   *Overrule if:* two ways for the disk is too much, or a dependency is welcome. The plan's line
   under Decision 3 points here.

**Rulings made while building**

2. **A doc comment after a node on its line is not the node's (R4).** The plan's Decision 1 left
   an attribute out because it applies to the next item; Rust gives `///` the same way. So in
   `a: u8, /// about b`, taking the comment would lose `b`'s doc, and the line is still refused as
   shared. Cost: such a line needs a replace of the node around it. *Overrule if* you would rather
   take it, at the cost of `b`'s doc going with `a`.
3. **A node that is all of its parent stands for the parent, for insert and delete (R6).** In
   `enum E { /// One.` newline `A, B, }` the `identifier` `A` is all of its `enum_variant`, so it
   has no siblings and its doc comment stood beside the variant, not it. A delete by the name's id
   would have removed `A` and left `/// One.` describing `B`. Same bytes, so nothing more is
   removed than the node read plus its lead. It climbs repeatedly, never to `source_file` or node
   0. Cost: it changes part 1's insert for such nodes (an insert beside the name now goes beside
   the variant), and it is one function and its tests to take out. *Overrule if* the old insert
   behaviour mattered.
4. **`NothingBesideTheRoot` has the plan's whole text (R1)**, "…or deleted in its place … to delete
   the file, use `delete_file`", not spec 5.12's shorter one. The plan is later and names it. The
   spec now says it as built.
5. **A rename keeps the steps when the trees are equal, even if the grammars differ (R2).** The
   plan's Decision 5 says "same nodes under the new name"; spec 5.8 said "same grammar". Today, with
   only Rust parsed, `notes.txt` to `notes.md` gives one node either way, so ids stay right. The
   spec now says Decision 5. Part 3 must see the next item.
6. **Work in the main checkout on its own branch, no worktree (R3).** The plan names the branch and
   part 1 did so. Cost: none.
7. **Neighbours are siblings of the node itself (R5), superseded by item 3 where it differs.** A
   delete's blank-line tidying looks at the siblings of the unit's bottom, as spec 5.3 says.

**For part 3 (spec 5.11).** `read_node` and `insert_node` do not check the hash, only the version
and the position. A rename keeps the steps only when the new name gives equal nodes, and then every
id is still right. When it gives other nodes, the steps start again at the same text version
(`under_the_new_name`, `src/workspace/commands/rename_file.rs`), so an id read under the old
grammar still fits that version and is taken as the same position in the new tree: `read_node`
and `insert_node` could land on another node, while `replace_node` and `delete_node` check the
hash and refuse. For example, node `2@7c1d…` was a paragraph under grammar X; after a rename to a
name of grammar Y the same text has a key at position 2, and `read_node` with the old id answers
with the key. Part 3 must close it so that such an old id is refused: check the hash in
`followed_for_certain`, or make the version name the grammar too. Starting the steps again, as the
code does now, does not help. It is safe today, since a file that is not Rust has one node.

**The plan's other decisions, built as written:** Decision 1 (a trailing comment, with item 2
above), 2 (`NodeInsideTheFile`), 4 (a change of case is only for the file's own name), 6 (a file
that is not UTF-8 cannot be renamed), 7 (a deleted last line leaves a line end), 8 (the texts) and
9 (issues #2, #5 and #9 not touched).

**The plan's known limit stands.** A blank line ends the lead, also under an attribute. With
`#[test]`, a blank line, `fn a() {}` and then `fn b() {}`, deleting `a` leaves `#[test]` above `b`,
which becomes a test. The file parses, and the reply shows only `a`. rustfmt leaves such a blank
line and clippy's `empty_line_after_outer_attr` flags it. A test states the case.

## Known limits and open items

- A rename and a delete look at the disk and then act, so a program that replaces the file in
  between is not noticed (the windows of item 1). The old name's removal in a rename is the same
  class as `delete_file`'s.
- On Windows a read-only file may refuse the removal of its old name, and then the undo, leaving
  both names. Nothing is lost; untested.
- The fallback of a rename and its clean-up sit in private functions, and the repository has no
  unit tests in `src/` outside the kernel. They were run by hand on an exFAT image (9 of 9, and
  the review's race 1,000 rounds with 0 lost); no test in the repository covers them. A macOS-only
  test with a locked file (`chflags uchg`) would reach the fallback.
- Findings of the task reviews that were noted and deferred: a file rewritten by another program
  and then deleted by the old id has no test; `DiskNow::Gone` under unsaved edits has none; the
  doc of the race in `delete_file.rs` and of `Refusal::Disk` ("read or write") could be clearer;
  `file_node` repeats `first_function`'s id conversion; on Unix `remove` gives an error where the
  in-memory disk gives `Ok` when a folder on the way became a file (a race only, and it fails
  safe); `escape_sequence` alone on a line of a multi-line string also takes a blank line of the
  string; `&& b` with a comment above can be deleted by the id of `b`; the comments on the fallback
  say "only on a disk without hard links" where it runs on any refused link but a missing source
  (e.g. Linux's protected hard links); a missing `file_deleted` or `file_renamed` event falls back to
  "the file" and "its new path" in the reply text, untested; some doc lines in `call_tool.rs` and
  `tool.rs` are over 100 columns.
- Files that are not Rust still have one node until part 3, and the file tools of Claude Code are
  left for them (the open question in the architecture document now waits only for those).

## Where the generators and `spellbook check` did not fit

Each line is a gap to report to spellbook. The three commands were made with `spellbook new
command`.

- The gaps of part 1 stand: `new command` has no hole for the outcome struct or the `///` example,
  so each command's `Deleted` or `Renamed` was written by hand and the first `//!` line rewrapped.
- No generator makes a domain file (`deletion`, `spacing`); `spellbook sync`
  added their module lines.
- Clippy's `enum_variant_names` fires on `Renamed::Renamed`, so the enum carries an `#[expect]` with
  its reason. Not a spellbook gap, but the generator's naming of a command's outcome meets it.
- No new gap came up in `spellbook check` beyond part 1's (a query may not import a command's reply
  type).
