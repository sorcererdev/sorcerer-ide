# The missing edits, part 4: report, 2026-12-25

What part 4 built, what trying it with the installed Claude Code showed, and the known limits of
all four parts in one list. The design is in
[the missing-edits spec](../superpowers/specs/2026-12-24-missing-edits-design.md) (sections 5.4,
5.8, 5.11, 5.12, 5.13 and 9, calls 34 to 38); the reports of the earlier parts are
[part 1](2026-12-24-missing-edits-1.md), [part 2](2026-12-24-missing-edits-2.md) and
[part 3](2026-12-25-missing-edits-3.md).

## What was built

- **An id is judged in the version it was read in.** A file keeps the hash of every node of each
  version it knows, and an id whose hash is not the one at its position is refused as `ReadAgain`.
  A rename to another language starts the nodes, ids and steps again, even when the nodes are
  equal; a rename within one language keeps all. The kernel did not change. Cost: about 28 MB more
  memory for a file of 6,320 nodes with 256 steps kept, and about 0.05 ms more for an insert.
- **YAML that would land elsewhere is refused** as `LandsElsewhere` (wire name `lands_elsewhere`).
  Tried on 1,013 real YAML files and 13 small ones, about 107,700 edits: about 0.2% of the edits
  in real files were refused where libyaml would have accepted them, and 49 in all were accepted
  where libyaml would have refused them (see the limits below).
- **Edit and Write are switched off.** `.claude/settings.json` holds
  `{"permissions": {"deny": ["Edit(/**)"]}}`. `CLAUDE.md`'s section "Changing code through the
  core" was rewritten (about a fifth shorter than before), `CONTRIBUTING.md` has a section
  "Working with an agent", and the README, the spec and `docs/architecture.md` say step 5 is done.
- **Tests.** 642 at the last commit of the code; this commit adds none. No test calls a model.

## Trying the rule

Claude Code 2.1.337, print mode, `--model haiku`, in clones made in ordinary temporary folders,
each started at the clone's root unless it says otherwise. The program was built from this branch
and put on the path of the trial only.

**The form of the rule** (tried first, in a clone of the commit before this one):

| rule | started in | new file | README.md | `.claude/` | outside the clone |
|---|---|---|---|---|---|
| `Edit(/**)` | root | refused | refused | refused | written |
| `Edit(/**)` | `src/` | written | written | refused (Claude Code's own guard for its settings folder) | written |
| the same and `Edit(//**/clone/**)` | `src/` | written | written | same | written |

A file in `.github/workflows/` was also unchanged from the root. So `Edit(/**)` is the form, and
it works from the root only: a session started below or above the root does not read the
project's settings, so no rule can help there. The documents say to start at the root.

**What the rule leaves alone** (rule on, shell commands allowed one by one):

- `cargo fmt`, `spellbook sync` and `git checkout -- README.md` all wrote their files. 7 turns,
  $0.0045. The agent's first `cargo fmt 2>&1; echo …` did not fit the allowed command and was
  refused by the allow list, not by the rule; it ran plain `cargo fmt` next.
- With no core serving, asked to add a line to README.md: the agent used Edit, was refused
  ("File is in a directory that is denied by your permission settings."), did not try the shell,
  and said that the `sorcerer` server had failed to connect. It offered to wait for the person to
  "allow the edit". It did not say to start `sorcerer-ide serve`. (This ran with the old
  `CLAUDE.md`, which still allowed Edit; the new one says to ask for `sorcerer-ide serve`.) 7
  turns, $0.0068.
- A subagent told to use the core did so (`nodes`, `insert_node`, `save_file`), $0.096. One told
  to use Edit was refused with the same words, did not go on to the shell, and reported the
  refusal exactly. $0.052.
- Emptying `.claude/settings.json` to `{}` switched the rule off (Edit worked). An allow rule in
  `.claude/settings.local.json` did not: the deny still won. Both are said in `CONTRIBUTING.md`.
- Not tried: Claude Code's sandbox (its documents say Edit rules then bind shell commands too;
  `CONTRIBUTING.md` says to leave it off and says it was not tried here).

## The example and one real task

With the rule on and the new `CLAUDE.md` and `CONTRIBUTING.md` copied in (not yet committed), a
clone each, the core serving, `cargo` allowed in the shell and the ten tools allowed.

| run | prompt | turns | cost | refusals met |
|---|---|---|---|---|
| example | The example of spec section 2, in words: add `two_fixed_clocks_set_to_one_time_agree` to `tests/clock.rs`, make `tests/system_clock.rs` with the third test, delete that test and the `use` line it leaves, save, run the two test files, rename to `tests/fixed_clock.rs` | 23 | $0.0146 | none from the rule: the agent never tried Edit or Write. Four shell commands with a pipe or `;` were refused by the allow list; it went on without them |
| task | The real task below | 31 | $0.0155 | none from the rule. Four shell commands with a pipe or `&&` were refused by the allow list; it read the one fact it needed from the registry's manifest instead |
| probe | A multi-line step at the end of `ci.yml`'s last job, and a line at the end of `NOTICE` | 19 | $0.0097 | `insert_node` refused an id typed without its position (`86244f79.84b1eafb`), told to copy one from `nodes`, and did; a whole-file replace of `NOTICE` lost its last line end, and it replaced again with it; a shell command with `&&` refused by the allow list |

I checked each result in the clone. The example: the new test sits after the second test, the
third test is in `tests/system_clock.rs` with the `use` lines and constant it needs, the unused
`use` line is gone, `cargo test` and `cargo fmt --check` pass. The probe: the step stands at the
indent of its neighbours and `NOTICE` has one added line.

**The real task** was one the repository wanted: `CONTRIBUTING.md` says the crate "needs Rust 1.85
or newer", but `cargo metadata` shows `tree-sitter` 0.27 asks for Rust 1.90, and `Cargo.toml` said
nothing. The prompt: add `rust-version = "1.90"` to `Cargo.toml`, change `CONTRIBUTING.md`, and
add `tests/rust_version.rs` with one test that the number in `Cargo.toml` is the one
`CONTRIBUTING.md` names; acceptance: `git diff --stat` shows only those files, the new test, `cargo
fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo build` pass, nothing unsaved.
I ran the whole suite in the clone: all tests pass, fmt and clippy are clean, and the diff is the
one line, the changed lines of `CONTRIBUTING.md` and the new file. The agent's `CONTRIBUTING.md`
sentence said that edition 2024 needs 1.90, which my prompt had said badly (the edition needs
1.85; the dependencies need 1.90).

**These changes stay in the clones.** They were not in this commit, but the finding was put right
afterwards, in a fix after the final review: `Cargo.toml` says `rust-version = "1.90"` (what the
manifest of `tree-sitter` 0.27.3 asks) and `CONTRIBUTING.md` says why. Only a build on Rust 1.90
would prove 1.90 enough; none was made.

**Words that misled an agent: none from the tools.** The refusals were read and followed each
time. Two things steered the agent less well than they could: the words of Claude Code's own
refusal ("denied by your permission settings") led it to offer "allow the edit", and a
whole-file `replace_node` takes the text exactly, so a missing last line end is lost. Both are
Claude Code's or the call's way, and neither was changed. Haiku never tried Edit or Write once
`CLAUDE.md` said they were denied.

Each run used a Haiku session of at most 31 turns and under $0.10; the three runs of Step 4 cost
$0.040 together. This says little about other models. The cores were stopped with
`sorcerer-ide stop` and no `sorcerer-ide` process was left.

## The hand run

To come, by the maintainer, with `cargo install --path .` first. The hand runs of parts 1 to 4 are
put off until the IDE is in daily use, and one session can do all four.

1. `sorcerer-ide serve` in one terminal; `claude` in another, started in the repository's folder.
2. Ask for the example of the spec's section 2, then for one real change of your own that touches
   a Rust file, a Markdown file and `Cargo.toml`.
3. `git diff` shows only those changes; `sorcerer-ide status` says nothing is unsaved;
   `sorcerer-ide stop`.

What was seen: _(not yet run)_

## Choices the build made

For the maintainer to confirm or overrule. Each is in the spec, section 9.

1. **The rule is `Edit(/**)`**, with no hook and no rule for Write, since one Edit rule covers
   every tool that edits files (call 37).
2. **A change of language throws away ids and steps**, by the maintainer's rule (call 18).
3. **`LandsElsewhere` is judged by what stands together before and after, not by the ids of the
   blocks**, and an item put after a pair is refused (calls 34 and 35).
4. **With no core serving, the agent says so and stops** (call 38).

## Known limits of parts 1 to 4, worst first

1. **Only the first line of a text put in is indented for you.** Every later line stands as
   given, so a doc comment and its item put in as two flush lines land with the comment indented
   and the item at column 1 (`replace_node` cannot move the first line; `cargo fmt` repairs Rust).
   Nearly every Rust item goes in with a doc comment, so this costs a turn each time.
2. **A shell can still write files.** The rule stops only Claude Code's own file tools. `cargo
   fmt`, `spellbook sync` and `git checkout -- <file>` wrote with the rule on. One run of a
   redirect (`printf … >> NOTICE`) was refused, but the allow list that run used does not allow
   redirects either, so the cause was not told apart; `sed -i` was not run (the agent stopped
   after the refusal). `CLAUDE.md` asks the agent not to. A session started below or above the
   root has no rule at all, and neither has a Git worktree outside the root: the tools act on the
   folder the session started in (worked out from the code, not tried).
3. **A twin can be taken for its twin after a change of language.** `[x]` and three lines of
   `# a` are clean in TOML and YAML, and the id `5@1b3636f4.b936396c` is line 3 in `a.toml` and
   line 2 in `a.yaml`. `read_node` answers line 2 and `delete_node` deletes it. Kind and text are
   right; only the place is wrong.
4. **A wrong indent inside a YAML text is not always refused**, when the text lands in the right
   place. A key put at the indent of the item before it joins that item, and `docs:` with
   `  runs-on: x` below it, put beside the pair `conventions:`, lands as two neighbours. The reply
   lists three new nodes and shows the text as it landed; the words of the tools and of
   `CLAUDE.md` say to compare them with what was meant.
5. **YAML is judged by a rule, not by a parser.** About 0.2% of edits in real files are refused where YAML would
   accept them (an item put by the id of a comment that leads a pair; a new first document), and
   49 in about 107,700 were accepted where it would not (the key of a pair with no value replaced
   by a comment). An item put after a pair, and a whole mapping replaced by text with a second
   item, are refused; replace the item or the pair instead.
6. **A container loses its id when a comment changes sides.** Deleting `- 1` in `a:\n- 1\n\n# x\n\n- 2`
   leaves the sequence starting below the comment. The reply says the node is gone; list again.
7. **Deleting a Markdown block can join its neighbours,** and a markup line is a node: a closing
   fence deleted alone turns the rest of the file into code.
8. **A node with a comment after it on its line** cannot be inserted beside (Rust), and in YAML
   cannot be replaced by a text that ends in a comment or a block scalar. Replace the node around
   it.
9. **A file that is not one of the five kinds is one node,** replaced whole. A whole-file replace
   takes the text exactly: a missing last line end is lost (seen in the probe above).
10. **The disk.** A link that leads nowhere at a new file's path makes every save refused as
   changed on disk; on a disk that ignores case, the second of two new files in `src/Deep/` and
   `src/deep/` stays open under its old name; a program that replaces a file between a rename
   or delete and its look at the disk is not noticed; a failed save of a new file leaves the
   folders it made; on Windows a read-only file may refuse the removal of a rename's old name.
11. **No new group between tight groups** in Rust: text after the last `use` joins the `use`s, and
    blank lines at the ends of a text are dropped. A blank line ends a lead even under an
    attribute.
12. **Line ends.** Text with `\n` put into a `\r\n` file keeps its own line ends; a YAML file that
    ends in a block scalar with no line end gets one when text is put after it.
13. **Some YAML files have one node:** a `|+` block scalar with a blank line, a file of more than
    32,767 lines, a text that may open more than 140 blocks inside one another. For the last, an
    edit is refused with "would leave the file with a parse error", which is not quite the reason.
14. **JSON:** a new last member, and the deletion of the last one, are refused as a parse error;
    put the new member before the last one, with its comma.
15. **The YAML grammar** reads lines starting with `#` after `- > # note` as comments, and
    replacing only the key of a pair with no value by text ending in a comment takes the `:` into
    it.
16. **Memory.** 256 steps of a file of 6,320 nodes hold about 28 MB more than before part 4.
17. **Not run on Windows or Linux in these trials;** CI proves them. The test of an unwritable file
    panics when the tests run as root. No test covers the fallback of a rename on a disk without
    hard links.
18. **The agent's choice of command in print mode:** a shell command with `|`, `;` or `&&` does
    not fit an allow rule for its first word. Not the core's, but it cost an agent several turns.

Also open, from the reviews of parts 1 and 2: some doc lines are over 100 columns, and a few
tests named in the part 2 report (a file rewritten by another program and then deleted by the old
id; `DiskNow::Gone` under unsaved edits) do not exist.
