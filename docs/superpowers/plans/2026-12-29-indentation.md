# Indentation: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** A new line gets the indentation its place calls for, `tab` and backspace go by levels, and `>` and `<` shift
lines (issue #35).

**Architecture:** One pure module of the view answers two questions about the text as it is drawn: how wide one level
is in this block, and how deep a line at this place is to be. `break_line`, `open_line`, `insert_text`, `delete_back`,
the new action `indent` and the two new operators ask it, and none of them counts blanks by itself. What they say of
the drawn text goes to the file through `in_the_file.rs`, as every edit does.

**Tech stack:** Rust 1.100, the view and its mapping. No new dependency. The core is not changed.

**Spec:** [the design](../specs/2026-12-29-comfortable-to-edit-in-design.md), section 3.

## Global constraints

- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools; save before `cargo` and `git`.
- No file of `view/src/` or `window/src/` names a mode, and none names a language but the new module, which goes by
  the file's extension.
- Tests: the files touched while working; before the commit `cargo test -p sorcerer-ide-view -p sorcerer-ide-window`
  once, with fmt, clippy, `spellbook check` and `sync --check`, at the same time.
- A Neovim case that now gives something else on purpose is marked with `differs` and its reason. `expected.json` is
  not recorded again.
- One signed-off commit for each task; the last has `Closes #35`.

## Review focus

1. A block with hidden indentation: the level is found in the text as it is drawn, and `<` stops at the left edge.
2. The last line of a block, with and without a line end, and a line that goes on in the block below.
3. Brackets that are not code: `{` in a string or a comment at the end of a line, `'{'`, and `// see (`. A wrong guess
   may cost one level and never text.
4. Undo: `enter` between brackets, a `}` that moves its line, and `3>>` are each part of one undo with the typing
   around them.
5. A block with lines of tabs and lines of blanks.

## Task 1: The rule, and new lines

**Files:** a new `view/src/selections/indentation.rs`; `view/src/actions/typing.rs`. Tests: a new
`view/tests/indentation.rs`, `view/tests/new_lines.rs`, `view/tests/neovim/cases.toml`.

**Produces:** `Level` (a tab, or a number of blanks) with `Level::of(block text as drawn, file)`, and
`indent_of_a_new_line(lines above, lines below, what the new line starts with, level) -> String`.

- [ ] `Level::of`: a tab where the first indented line starts with a tab; otherwise the smallest step from a line with
  text to a deeper one next below it with text; 4 for `.rs` and 2 for every other file where there is none.
- [ ] The nearest line above with text decides, and one level more when that line ends with `(`, `[` or `{`, in YAML
  also `:`. A `//` or `#` comment after the bracket and blanks do not count, by the file's language. One level less
  when the new line starts with `)`, `]` or `}`. With no such line above in the block the nearest below decides, and
  with neither there is no indentation.
- [ ] It holds for `enter`, `o`, `O` and a `change` of whole lines, also on a blank line: `o` on the empty line between
  two methods of an `impl` starts at the methods' depth.
- [ ] `enter` between an opening bracket and its closing one makes two lines: the cursor's, one level in, and the
  closing bracket's at the depth of the line that opened it.
- [ ] A closing bracket typed with nothing but blanks before it takes the indentation of the line that opened it. With
  no opening line in the block it stays where it was typed.
- [ ] An indentation that nobody typed after goes out again, as now, and `j k` on such a line leaves nothing.

## Task 2: `tab` and backspace

**Files:** `view/src/actions/action.rs`, `registry.rs`, `run.rs`, `typing.rs`, `view/src/keys/vim.toml`. Tests:
`view/tests/indentation.rs`, `typing.rs`, `actions.rs`.

**Produces:** the action `indent`, which `tab` is bound to.

- [ ] `tab` puts in blanks up to the next stop, counted from the left edge, or one tab where the level is a tab. It
  counts as typed: the indentation it adds to is then the person's.
- [ ] `backspace` with only blanks before the cursor goes back to the stop before; a tab is one step. At the left edge
  it joins the line to the one above, as now.

## Task 3: `>` and `<`

**Files:** `view/src/actions/action.rs`, `operators.rs`, `run.rs`, `registry.rs`, `view/src/context.rs` where the
values of `waiting` are listed, `view/src/keys/vim.toml`. Tests: `view/tests/indentation.rs`, `operators.rs`,
`repeating.rs`, `key_list.rs`, `view/tests/neovim/cases.toml` where Neovim agrees with a `shiftwidth` it can be given.

**Produces:** the operators `shift_right` and `shift_left`, which always take whole lines and copy nothing.

- [ ] `>>`, `3>>`, `>j`, `> i {` and `>` on a selection shift by one level; a count before `>` on a selection shifts so
  many levels. `<` takes at most what is drawn before the text. Blank lines are not moved.
- [ ] The cursor goes to the first character of the first line that is not blank. A selection stays selected, on the
  same text, and `>` again shifts it again.
- [ ] `space > >` and `space < <` do the same to the line, and are named in the key list.
- [ ] One key is one undo, over two blocks too, and `.` does it again.
- [ ] Shifting puts nothing on the clipboard.
- [ ] `CONTRIBUTING.md`, `docs/architecture.md`, and `CLAUDE.md` or `scry.toml` where they say something that is no
  longer so. Commit with `Closes #35`.
