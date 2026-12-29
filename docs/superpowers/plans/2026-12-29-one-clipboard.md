# One clipboard: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** Copying and pasting in the editor and in other applications use the same clipboard (issue #34).

**Architecture:** The register stays as the memory of what was copied here last, which only tells lines from
characters. Every copy also goes to the window as `Effect::ToClipboard`, and every paste reads
`Effect::ReadClipboard`. `cmd-v` is an action that asks for the clipboard and then goes on as `insert_text` with
what came, so all the rules of typing hold for it with no code of their own.

**Tech stack:** Rust 1.100, the view and its mapping. No new dependency. The core is not changed.

**Spec:** [the design](../specs/2026-12-29-comfortable-to-edit-in-design.md), section 2.

## Global constraints

- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools; save before `cargo` and `git`.
- No file of `view/src/` or `window/src/` names a mode. Keys are bound in `view/src/keys/vim.toml` only.
- Tests: the files touched while working; before the commit `cargo test -p sorcerer-ide-view -p sorcerer-ide-window`
  once, with fmt, clippy (`--workspace --all-targets -- -D warnings`), `spellbook check` and `sync --check`. The last
  four and the tests do not depend on each other: run them at the same time.
- One signed-off commit, with `Closes #34` in it.

## Review focus

1. A copy and a paste in one breath (`y y p`, and `d d p` while the core is slow): the paste reads what was just
   copied, whole lines as whole lines.
2. The clipboard changed in another application between `y y` and `p`: the other text goes in, by its own kind.
3. `cmd-v` while typing, then `escape` and `u`: the pasted text goes with the typing around it, in one undo.
4. `cmd-v` of three lines into a block with hidden indentation, and of `\r\n` text into a file with `\n`.
5. The connection is lost, or the block is taken out, while a paste waits for the clipboard: nothing is pasted later.

## Task 1: Plain copies and pastes use the clipboard

**Files:** `view/src/register.rs`, `view/src/waiting.rs`, `view/src/changes.rs`, `view/src/actions/operators.rs`,
`view/src/actions/registry.rs`, `view/src/view/operators.rs`, `view/src/view/pasting.rs`, `view/src/view/from_core.rs`,
`view/src/view/for_actions.rs`, `view/src/keys/vim.toml`. Tests: `view/tests/pasting.rs`, `operators.rs`,
`repeating.rs`, `support/`.

- [ ] The test support gets a clipboard that answers as the window does: it keeps the text of `ToClipboard` and gives
  it for `ReadClipboard`. The desk that plays the Neovim cases uses it, and so does every test that pastes and does not
  test the waiting itself. All Neovim cases pass with no change to `expected.json`.
- [ ] Every copy, delete and change gives `Effect::ToClipboard` (`y`, `d`, `x`, `c`, the visual forms).
- [ ] `paste` always asks the window. `has_something_to_paste` is then always true; a clipboard with no text says
  `the clipboard holds no text`.
- [ ] `"+` and `""` are still accepted and mean the same as none. A name has no effect any more, so nothing keeps it:
  `RegisterName` goes, and `Record`, `Waiting` and `FirstEdit` lose their register. Any other name is refused as now.
- [ ] `p` over a selection puts the replaced text on the clipboard once the core has made the edit. `P` over a
  selection leaves the clipboard and the register alone: the visual `P` is `paste before`, and `paste before` over a
  selection copies nothing.

## Task 2: `cmd-c`, `cmd-x` and `cmd-v`

**Files:** `view/src/actions/action.rs`, `registry.rs`, `run.rs`, `row.rs`, `view/src/view/pasting.rs`,
`view/src/keys/vim.toml`. Tests: `view/tests/pasting.rs`, `typing.rs`, `prompt.rs`, `repeating.rs`, `actions.rs`,
`window/tests/window.rs`.

**Produces:** the action `insert_clipboard`. It asks the window, and once the text has come the row goes on with
`insert_text <that text>`, which is what the record of the change holds.

- [ ] `cmd-v` runs `insert_clipboard` in every mode: at the cursor, the cursor behind the text. It takes the place of a
  selection and copies nothing. In the modes that are not for typing it leaves the mode as an edit there does.
- [ ] While typing, the text is in the same undo as the typing around it. `.` types that text again and reads no
  clipboard.
- [ ] The line ends are those of the file, and the hidden indentation is added, as for typed text of several lines.
- [ ] In the prompt `cmd-v` puts in the first line of the text, without its line end.
- [ ] `cmd-c` copies the selection, or the whole line when nothing is selected. `cmd-x` does the same and takes it out.
  Both work while typing too, and leave the person typing. After `cmd-c` the selection stays.
- [ ] The window hands `cmd-c`, `cmd-x` and `cmd-v` to the mapping as any key: a window test for each.
- [ ] The key list (`?`) and the help texts of the registry name them.

## Task 3: The documents

- [ ] `CONTRIBUTING.md` (what the person can do), `docs/architecture.md`, and `CLAUDE.md` or `scry.toml` where they say
  something that is no longer so.
- [ ] All checks pass. Commit: `Copy and paste go through the system's clipboard`, with `Closes #34`.
