# Missing Edits, Part 4: Ready for Daily Use. Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every change an agent makes to a file of this repository goes through the core, with Claude Code's Edit and Write switched off, and the two important limits left by part 3 closed first.

**Architecture:** Two rules join the domain of `workspace`: an id is judged by the hash its node had in the version it was read in, and a YAML edit is refused when a line of it lands outside the place asked for. Then the repository itself changes: a committed deny rule, and the documents. The kernel does not change.

**Tech Stack:** Rust 2024; Claude Code's project settings.

**Spec:** `docs/superpowers/specs/2026-12-24-missing-edits-design.md`, sections 5.4, 5.8, 5.11, 5.12, 5.13, 7 and 8.

## Global Constraints

- The kernel (`src/kernel/`) must not change, and learns nothing of languages, file names or parsers.
- The rules of `CLAUDE.md` hold: `domain/` uses the kernel and std only; a fact about a language comes from the parser port (`LineFacts`) and no kind of node is named in the domain; no I/O outside adapters; features reached through commands and queries; "How the code reads"; `mod.rs` with declarations only; module lines by `spellbook sync`.
- Every id keeps the form and the digits it has today. No test of a Rust file changes its expected values.
- No new crate. No test calls a model or the network.
- Nothing private in the repository, British spelling, plain words, signed-off commits.
- Checks that must pass at each commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `spellbook check`, `spellbook sync --check`. Tests must pass on Windows too: a path in a test is written with `/`.

## Decisions

1. **An id counts only when its hash is the hash of the node at its position in the version it was read in.** `Steps` keeps the node hashes of every version it knows. This replaces the special case for a rename (`starting_again_as`). It needs no kernel change and no new digits in an id; the cost is about 16 bytes for each node of each kept step, beside the map each step already keeps. The other way, a version that covers the language, would change the kernel and every id.
2. **In YAML, an edit whose lines land outside the place asked for is refused**, as `LandsElsewhere`. The core does not indent the later lines itself: the maintainer's rule is that they stand as given (spec 5.3).
3. **The deny rule is `Edit(/**)` in `.claude/settings.json`**: Claude Code applies an Edit rule to every tool that edits files, and `/` is the folder the session was started in. No hook: `CLAUDE.md` and the tools' instructions name the way.

## Review Focus

- An id read before a rename made outside the core (`git mv`), in a file that was not open (Task 1).
- An id read in a version the text later returns to, under the same language, still works (Task 1).
- YAML text with several items or pairs at the right indent is accepted, also at the end of a mapping, in a list that is not indented under its key, and with a comment last (Task 2).
- Replacing a YAML node by two siblings, or by a longer or shorter one, is accepted (Task 2).
- With the rule on, `cargo fmt`, `spellbook sync` and `git` still write files, and a session's own notes outside the repository can be written (Task 3).

---

### Task 1: An id is judged in the version it was read in

**Files:**
- Modify: `src/workspace/internals/domain/steps.rs`, `open_file.rs`, `src/workspace/commands/rename_file.rs` and whatever makes a `Steps`
- Test: `tests/workspace_rename.rs`, `tests/workspace_languages_edits.rs`

**Interfaces:**
- Produces: `Steps::starting_at(tree: &Tree) -> Steps`; each `Step` carries the node hashes of the tree it led to; `starting_again_as` and its special case are removed. `Steps::check` and `followed_for_certain` keep their signatures.

**The rule.** After `place_of` finds the version of a held id, the hash is compared with the one kept for its position in that version. A position past the end is `NoSuchNode`, as now; a hash that does not fit is `ReadAgain(VersionNotKept)`. Only then is the position followed. When a version is known at several places, the latest place whose hash fits is taken; with none, the refusal. The hashes are shared, not copied, when `Steps` is cloned.

- [ ] **Step 1: Write the failing tests.**
  - The reviewer's sequence: `a.md` holds `"a: 1\n\nb: 2\n"`; read the id of the paragraph `b: 2`; edit; rename to `a.yaml`; put the text back by `replace_node`; edit again. The old id is refused by `read_node`, `insert_node`, `replace_node` and `delete_node`, and the text is unchanged.
  - The same with `discard` in place of the replace, followed by an edit.
  - A file read, closed by the core (or never edited), and moved on the disk to a name of another language: the old id is refused, also after an edit under the new name.
  - An id read in version A still reads its node after A, B, A again, C, in one language.
  - An id with a wrong hash and a right version and position is refused by `read_node` and `insert_node` (today they take it).
  - A property test: random edits, renames between `.md`, `.yaml` and `.txt`, puts back and discards; every id ever read is either refused or answers with a node that had the id's hash in the version it was read in and was followed from there.
- [ ] **Step 2: Run them.** Expected: the first three and the wrong hash FAIL.
- [ ] **Step 3: Implement.** If a rename no longer needs to open a file that was not open (part 3 added that for the old check), take that out, so that section 5.8 says again that such a file is not opened.
- [ ] **Step 4: Measure** `insert_node` on `src/kernel/kept.rs` as before (p50 was 3.14 ms), and the memory of 256 steps on that file, for the report.
- [ ] **Step 5: Run the checks; commit**: `Workspace: an id is judged in the version it was read in`.

### Task 2: YAML that lands elsewhere is refused

**Files:**
- Modify: `src/workspace/internals/domain/line_facts.rs` (one fact: the indent decides what a line is part of), `refusal.rs`; one new domain file for the check; `insert_node.rs`, `replace_node.rs`, `delete_node.rs` in `src/workspace/commands/`; `src/protocol/`, `src/cli/queries/reply_text.rs`, `src/tool_server/`
- Test: `tests/workspace_languages_edits.rs`, `protocol_answer`, `cli_replies`, `tool_server_messages`

**Interfaces:**
- Consumes: the map of `OpenFile::changed` and `Insertion::new_nodes`.
- Produces: `Refusal::LandsElsewhere { column: usize }`, the column (from 1) where the text's first line starts in the file.

**The rule**, for a language with that fact, on the file after the edit and before it is kept:

1. The outermost nodes that lie inside the edit's text are children of the node that held the unit named (insert), or the node replaced (replace), carried by the map.
2. A node the edit does not touch has the parent it had, carried by the map.
3. Comments are left out of both, since a comment has no meaning of its own there. A file whose map is missing (a broken parse before) is not checked.

`ChangesANodeBeside` is also checked on a replace (it is not today), and is the answer when both apply.

Words, to an agent: "part of the text would land outside the place you gave: in YAML the indent of a line says what it is part of. The first line starts at column 7; give every later line the indent it is to have in the file." At the command line the same.

- [ ] **Step 1: Write the failing tests**, on this file (`ci.yml`):

```yaml
jobs:
  build:
    steps:
      - name: a
        run: x
      - name: b
        run: y
  test:
    steps: []
```

  - After the item `name: b`, `"- name: c\n  run: z"` is refused with column 7, and nothing changes; `"- name: c\n        run: z"` is accepted.
  - After the pair `run: y`, `"env:"` is accepted or refused by what it does to `test`: text that would take `test` in is refused.
  - `replace_node` of the item `name: b` with `"- name: b\n  run: z"` is refused; with `"- name: b\n        run: z\n      - name: c"` accepted.
  - Two pairs at the right indent after the last pair of a mapping; an item in a list not indented under its key; text ending in a comment; a whole-file replace: accepted.
  - The same edits in TOML, Markdown and JSON never give this refusal.
  - The property test of part 3 over the repository's own files: moving a unit's own text beside its neighbour is never refused for this.
- [ ] **Step 2: Run them.** Expected: the refusals FAIL.
- [ ] **Step 3: Implement.** Then take out of `CLAUDE.md`, the tools' words and the spec's known limits what is no longer true; the advice to indent later lines stays.
- [ ] **Step 4: Run the checks; commit**: `Workspace: YAML that would land elsewhere is refused`.

### Task 3: Edit and Write switched off

**Files:**
- Create: `.claude/settings.json`, `docs/reports/2026-12-25-missing-edits-4.md`
- Modify: `CLAUDE.md` (the section "Changing code through the core"), `CONTRIBUTING.md`, `README.md`, `docs/architecture.md`, the spec (status, 5.4, 5.8, 5.11, 5.12, 5.13, 8, 9)

`.claude/settings.json`:

```json
{
  "permissions": {
    "deny": ["Edit(/**)"]
  }
}
```

- [ ] **Step 1: Try the rule** with real Claude Code (Haiku, print mode) in a clone in an ordinary temporary folder, and record each answer: Edit on a tracked file, Write of a new file, a file in `.github/`, a file in `.claude/`; the words of the refusal; the same in a session started in `src/`; a file outside the clone can be written; `cargo fmt`, `spellbook sync` and `git checkout -- <file>` from Bash still write; with no core serving, what the agent says. If `Edit(/**)` does not stop one of the first four, find the form that does.
- [ ] **Step 2: Rewrite `CLAUDE.md`'s section** as section 5.13 says: every change to a file is made with the tools; save before `cargo`; the generators and `cargo fmt` run from the shell and are the only things that write files there; after one of them has run, list a file's nodes again; with no core serving, say so and stop. Take out the lines that allow Edit and Write.
- [ ] **Step 3: `CONTRIBUTING.md`**: what a person working with an agent needs (`cargo install --path .`, `sorcerer-ide serve` in the repository), in the order to do it; start the agent in the repository's own folder, since a session started in a parent folder does not read these settings; Claude Code's sandbox makes the rule bind shell commands too, so leave it off here; how a person switches the rule off for a while if the core itself is broken; install again after pulling a change to the core.
- [ ] **Step 4: The example of section 2 and one real task**, each in a clone with the rule on, by a real Claude Code: the real task is one small change to this repository that touches a Rust file, a Markdown file and `Cargo.toml` or `ci.yml`. Record prompts, turns, cost and every refusal the agent met. Put right words that misled it.
- [ ] **Step 5: The report**, with the known limits in one list and "The hand run" left for the maintainer. **Run the checks; commit**: `Missing edits, part 4: every change goes through the core`.
