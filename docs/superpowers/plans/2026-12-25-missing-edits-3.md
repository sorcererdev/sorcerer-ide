# Missing Edits, Part 3: The Four Grammars. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** TOML, Markdown, JSON and YAML files have nodes, so the tools read and change a section, a table or a mapping as they do a Rust function.

**Architecture:** The tree-sitter adapter of `workspace` picks a grammar by the file's name and tidies what the grammar gives, so that the rules of the domain (lead, unit, spacing) hold for every language as they stand. The domain gains two small things: a least gap between Markdown blocks, and a check that refuses an id read under another grammar. The kernel does not change.

**Tech Stack:** Rust 2024, tree-sitter 0.27, `tree-sitter-toml-ng` 0.7.0, `tree-sitter-md` 0.5.4, `tree-sitter-json` 0.24.8, `tree-sitter-yaml` 0.7.2.

**Spec:** `docs/superpowers/specs/2026-12-24-missing-edits-design.md`, sections 5.2, 5.3, 5.11, 6 and 7.

## Global Constraints

- The kernel (`src/kernel/`) must not change.
- `.rs` files give exactly the nodes, ids and line facts they give today. No test of a Rust file changes its expected values.
- By name: `.toml` TOML, `.md` Markdown, `.json` JSON, `.yml` and `.yaml` YAML. Any other file has one node.
- A file that does not parse cleanly has one node, and an edit may not turn a clean parse into a broken one.
- Kinds that lead and trail: `comment` in TOML, YAML and JSON; none in Markdown. Separator: `,` in JSON and TOML; none in YAML and Markdown.
- Only the four crates above are added. No test calls a model or the network.
- The rules of `CLAUDE.md`: features and layers, "How the code reads", `mod.rs` with declarations only, module lines by `spellbook sync`, nothing private in the repository, American spelling, signed-off commits.
- Checks that must pass at each commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `spellbook check`, `spellbook sync --check`.

## The experiment (done 2026-12-25, with a throwaway program)

- All four crates build with tree-sitter 0.27. All 38 files of these kinds in the repository parse cleanly.
- `README.md` (90 lines) 121 named nodes; `Cargo.toml` (29) 98; `.mcp.json` (1) 21; `ci.yml` (61) 362; `docs/architecture.md` (409) 590.
- 24,000 mutated texts for each grammar: no crash, no hang (worst parse 2 ms), every span nested and on character boundaries.
- **Block ends.** A Markdown section, paragraph, list and list item, a TOML table and the last mapping of a YAML file take in their line end and the blank lines after them. `[package]` of `Cargo.toml` is bytes 0 to 384, up to the `[` of `[dependencies]`. A nested Markdown item even takes in the indent of the next line. In a file with `\r\n`, a TOML pair takes in the `\r`.
- **Comments.** A comment above a TOML table is inside the table before it. In YAML, a comment above the first pair of a mapping is outside the mapping, and one below a nested mapping is inside the deepest mapping, whatever its indent.
- **Wrappers.** YAML gives one word as three nodes over the same bytes (`flow_node`, `plain_scalar`, `string_scalar`); Markdown gives a `block_continuation` for the indent or `>` at the start of a line inside a block.
- JSON refuses a trailing comma and a missing one. Empty text parses cleanly in all four. Markdown has no broken parse.

Sections 5.2 and 5.3 do not fit these trees as the grammars give them. Decisions 1 to 4 make the trees fit the sections.

## Decisions

1. **A node ends at its last character that is not white space** (not in Rust, and not the grammar's root). So replacing a section keeps the blank line below it, and a delete or an insert finds the unit's true last line. A node with nothing left is dropped.
2. **A comment is moved to the node it is written beside**, in the adapter (Task 1, the rules there). The other way, a second rule for leads in the domain that looks across parents, would touch every language.
3. **Wrapper nodes are left out**: YAML `block_node`, `flow_node`, `plain_scalar`; Markdown `inline`, `block_continuation`. Their children stay, under the node around them.
4. **Beside a Markdown block there is at least one blank line**, except beside a `list_item` and the rows of a table. Without it, a paragraph put after one that stands directly under its heading would join it.
5. **An id read before a rename that changed the nodes is refused** as `ReadAgain(VersionNotKept)`, by its hash (Task 2). This closes the note of section 5.11.
6. A Markdown comment (`<!-- -->`, an `html_block`) leads nothing, as the spec's table says.

## Review Focus

- A comment between two TOML tables or two YAML pairs goes with the one below it when either is deleted (Task 1).
- Files with `\r\n` line ends, in all four languages: an edit leaves no lone `\r` or `\n` (Task 2).
- A block quote's paragraph, and a list item's second paragraph: no `>` and no indent is left behind or taken (Tasks 1 and 2).
- A YAML block scalar (`run: |`) keeps its line ends when it is replaced (Task 2).
- Text that is empty, or only comments, or only blank lines, in each language: `nodes` answers and nothing panics (Task 1).

---

### Task 1: The parser reads four more languages

**Files:**
- Modify: `Cargo.toml` (four dependencies), `src/workspace/internals/adapters/tree_sitter_parser.rs`
- Create: `src/workspace/internals/adapters/tidy_spans.rs` (the tidying of decisions 1 to 3; pure functions, with the adapter because they are facts about these grammars), and one file for the languages (which name, which grammar, which line facts) if the adapter grows past one story
- Test: `tests/workspace_languages.rs`

**Interfaces:**
- Produces: `Parser::parse` and `Parser::line_facts` unchanged in signature; `LineFacts` for the four languages.

**The tidying**, for every language but Rust, in this order, on the named nodes as a small tree:

1. Drop the wrappers of decision 3, their children going to the node around them.
2. Move comments. A *run* is comments on lines of their own, each on the line below the one before.
   - TOML: the run at the end of a `table` or `table_array_element` whose last line is directly above the next table's header moves out, to stand between the two. The table then ends at its text before the run, so `[a]` with nothing in it keeps its `]`.
   - YAML, down: a comment at the end of a node moves out while the node around it is a `block_mapping` or `block_sequence` that starts at a greater column than the comment, or a `block_mapping_pair` or `block_sequence_item` that starts at the comment's column or a greater one. It also leaves a `block_sequence` when the pair around the sequence starts at the comment's column: in `c:\n- 1\n# about d\nd: 2` the comment stands beside the pairs c and d, while in `c:\n- 1\n# about 2\n- 2` it is not at the end of the sequence, and stays. Each node it leaves ends at its text before the comment. A comment that shares its line with a node before it does not move.
   - YAML, up: the run directly above a `block_mapping` or `block_sequence`, at the mapping's own column, moves in as its first children, and the mapping starts at the run's start. So does every node between the mapping and the run's old parent that starts where the mapping did (a `document`).
3. Trim each end (decision 1). When a Markdown node then ends with a `block_continuation`, cut that off and trim again. Drop a node with nothing left.

- [ ] **Step 1: Write the failing tests** in `tests/workspace_languages.rs`, through `nodes` and `read_node` on an in-memory workspace. Texts and what must hold:

```
# TOML                                   sections as (kind, lines, first line)
"[a] # head\nx = 1 # why\n\n# about b\n# more b\n[b]\ny = 2\n"
   table 1-2 "[a] # head"; comment 4; comment 5; table 6-7 "[b]"; both comments' parent is the root
"[a]\nx = 1\n# tail\n\n# about b\n[b]\n"      "# tail" stays in table a (lines 1-3); "# about b" moves out

# YAML
"b:\n  # first\n  c: 1\n  d:\n    e: 2 # deep\n# about f\nf: 3\n"
   the comment "# first" and the pair "c: 1" have one parent, a block_mapping of lines 2-5
   "# deep" stays beside "e: 2"; "# about f" is beside the pairs b and f; pair b is lines 1-5
"f:\n  - x\n  # ly\n  - y: 1\n    z: 2\n\n  # after\n  - w\n"      both comments are beside the items
"# top\na: 1\n"      "# top" and "a: 1" have one parent
"# license\n\na: 1\n"      "# license" stays outside the document

# Markdown
"# T\n\npara\n\n## S\n\n- one\n  - in\n  - in2\n- two\n\n> q1\n>\n> q2\n\n| a |\n|---|\n| 1 |\n\n## Last\n\nend\n"
   section "## S" is lines 5-18 and its text does not end with a line end; list_item "- in" is line 8 alone
   no node of kind inline or block_continuation; the first quoted paragraph's text is "q1"
```

  and, with names saying each: JSON nodes of `{\n  "a": 1\n}\n` (`object`, `pair`, `string`, `number` among them); `a.yml` and `a.yaml` alike; `LICENSE` and `a.txt` one node; a broken TOML, YAML and JSON text one node; empty, blank-only and comment-only text in each language; the `\r\n` form of the TOML text (no node's text ends with `\r`); and, over every `.md`, `.toml`, `.json`, `.yml` and `.yaml` file of the repository found under the crate's folder, that it has more than one node and that no node but the file and the grammar's root ends in white space.
- [ ] **Step 2: Run them**: `cargo test --test workspace_languages`. Expected: FAIL, each file has one node.
- [ ] **Step 3: Implement** the languages and the tidying.
- [ ] **Step 4: Run the checks** of Global Constraints. Tests that used a `.md` file as "a file with one node" move to `.txt`; no other expected value changes.
- [ ] **Step 5: Commit**: `Workspace: TOML, Markdown, JSON and YAML files have nodes`.

### Task 2: The edits hold in every language

**Files:**
- Modify: `src/workspace/internals/domain/line_facts.rs`, `insertion.rs`, `steps.rs`; `src/workspace/commands/rename_file.rs`; the adapter's Markdown facts
- Test: `tests/workspace_languages_edits.rs`, `tests/workspace_rename.rs`

**Interfaces:**
- Produces: `LineFacts::blank_line_beside_all_but: Option<&'static [&'static str]>` (Markdown: `Some(&["list_item", "pipe_table_row"])`, others `None`); `Insertion::after` and `Insertion::before` take the least gap for the unit's node (0 or 1) and use the larger of it and the count of today; `Steps::starting_again_as(tree: &Tree) -> Steps`.

**The id check.** `Steps` keeps, after `starting_again_as`, the version and the node hashes of the tree it started again with. An id of that version whose hash does not fit the hash at its position there (or whose position is past its end) is refused with `ReadAgain(VersionNotKept)`, in `check` and `followed_for_certain` alike, however many steps follow. `starting_at` keeps none, so nothing changes for a file that was only opened.

- [ ] **Step 1: Write the failing tests.** Each asserts the whole text after the edit.
  - Markdown: a paragraph after `para` in `"# T\npara\n\n## S\n"` gives `"# T\npara\n\nnew\n\n## S\n"`; a section after a section keeps one blank line on each side; deleting the last section leaves no blank line at the end; a row after the last row of a table; an item after a nested item takes its indent; a paragraph in a block quote is `SharesALine`.
  - TOML: a dependency after a pair of `[dependencies]`; deleting table a of Task 1's first text leaves `# about b` with b; deleting b takes both its comments; a pair with a comment after it goes whole.
  - YAML: a step after a step of a sequence; deleting `c: 1` takes `# first`; deleting `f` takes `# about f`, deleting `b` leaves it; replacing the block scalar of `run: |\n  a\n  b\nnext: 1\n` leaves `next` on its own line.
  - JSON: a member after one that is not the last, with its comma; deleting the last member is `BreaksTheParse`; a node of a one-line file is `SharesALine`.
  - `\r\n`: one insert and one delete in each language; every line end of the result is `\r\n`.
  - Replacing a Markdown section by its text with another heading leaves the blank line and the next heading as they were.
  - Rename: `a.md` holding `"a: 1\n\nb: 2\n"` to `a.yaml`: an id of an inner node read before is refused by `read_node`, `insert_node`, `replace_node` and `delete_node`, before and after a further edit under the new name; an id read after the rename works in all four; `a.yml` to `a.yaml` keeps every id.
  - A property test over the repository's own files of the four kinds: for every node that has a unit, a delete either is refused or leaves a clean parse, removes no line that is not blank outside the lines it reports, and every other id is still followed for certain.
- [ ] **Step 2: Run them.** Expected: the Markdown gap test and the rename test FAIL; note in the report any other that does.
- [ ] **Step 3: Implement.** A failing edit that the tidying of Task 1 causes is fixed there, not by a special case in the domain.
- [ ] **Step 4: Run the checks** of Global Constraints.
- [ ] **Step 5: Commit**: `Workspace: edits beside Markdown blocks, and ids across a rename to another grammar`.

### Task 3: The words, the documents and the dry run

**Files:**
- Modify: `src/tool_server/` (the instructions at `initialize` and tool descriptions, where they say or imply Rust only), `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`, `docs/architecture.md`, `.sorcerer/scry.toml` if it names the languages, the spec (status, 5.2, 5.3, 5.11, 6, 9)
- Create: `docs/reports/2026-12-25-missing-edits-3.md`, `docs/measurements/2026-12-25-missing-edits-3.md`
- Test: `tests/program.rs`, `tests/tool_server_*.rs` where words are asserted

- [ ] **Step 1: A program test** `an_agent_changes_a_table_and_a_manifest`: through the running program's tools, add the row `| c | 3 |` after the last row of a table in `README.md`, add `tempfile = "3"` after a pair of `Cargo.toml`, save both, and assert both files' whole text on the disk.
- [ ] **Step 2: The words.** `CLAUDE.md`, "Changing code through the core": the tools are for Rust, TOML, Markdown, JSON and YAML; kinds worth asking `nodes` for (`section`, `table`, `pair`, `block_mapping_pair`, `list_item`, `pipe_table_row`); a file of another kind is one node. Edit and Write stay allowed until part 4.
- [ ] **Step 3: The spec** says what was built: decisions 1 to 6 where they belong, and as calls 23 onwards in section 9.
- [ ] **Step 4: Measure** `nodes`, `insert_node` and `delete_node` on `docs/architecture.md` through a tool call, as the earlier measurement did: p50, p90, p99, and the size of the whole `nodes` reply.
- [ ] **Step 5: One dry run** with real Claude Code (Haiku), in a clone in an ordinary temporary folder, with the tools only: "add a row to a table in README.md and a dependency to Cargo.toml". Record prompt, turns, cost and what happened.
- [ ] **Step 6: The report**, with a "The hand run" section left for the maintainer, put off until daily use. **Run the checks; commit**: `Missing edits, part 3: the repository in step`.
