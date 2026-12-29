# Blocks apart, drawn from the left edge: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans, one task at a time. Steps use checkboxes.

**Goal:** Blocks are visibly separate, the one with the cursor is marked, and each is drawn from the left edge while
its file keeps its indentation (issue #33).

**Architecture:** All of it is in the view. A block's layout knows its hidden indentation, and a `Line` has a left
edge beside its start. Motions and drawing use the edge, whole lines the start. The rows get a gap, and the first row
of the window is always a header.

**Tech stack:** Rust 1.100 (view and window). No new dependency.

**Spec:** [the design](../specs/2026-12-29-comfortable-to-edit-in-design.md), section 1.

## Global constraints

- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools; save before `cargo` and `git`.
- The core is not changed.
- No file of `view/src/` or `window/src/` names a mode.
- After every task these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast`, `spellbook check`, `spellbook sync --check`.
- One signed-off commit for each task (`git commit -s`), with the attribution lines of the session.

## Review focus

1. A block indented with tabs, and one that mixes tabs and blanks: only the run that is the same in all lines is
   hidden (task 1).
2. An agent's change takes the shared indentation away, or adds to it, while the cursor or an open composition is in
   the block: they stay on their character (task 1).
3. A line in the block that is shorter than the hidden indentation and blank: the cursor rests on it at column 0, and
   a click and `j` reach it (task 1).
4. `j k` typed on an empty line of an indented block: neither the `j` nor the hidden blanks are left (task 2).
5. A window of 0, 1 or 2 rows: nothing panics, and with 2 rows the cursor's line is shown under its header (task 3).

## Task 1: The hidden indentation, and motions from the left edge

**Files:** `view/src/selections/text.rs`, `view/src/layout.rs`, a new `view/src/selections/hidden_indent.rs`, and each
caller of `Line::start`, `characters`, `back`, `forward`, `column_of`, `byte_at`, `columns_in` and `nearest` (about 50
in 15 files; `selections/targets.rs`, `objects.rs`, `pair_objects.rs`, `spots.rs`, `through_the_list.rs`,
`actions/typing.rs`, `operators.rs`, `pasting.rs`, `changes.rs`, `view/composing.rs`).
Tests: a new `view/tests/hidden_indent.rs`; `view/tests/neovim/cases.toml`; `view/tests/support/documents.rs`.

**Produces:**

```rust
/// The run of blanks that every line of a block starts with, lines of only blanks not counted.
pub struct HiddenIndent(String);
impl HiddenIndent {
    /// That of `text`, or `before` where every line is blank and the block had one. A block that was never seen
    /// with text has the blanks its blank lines share.
    pub fn of(text: &str, before: Option<&HiddenIndent>) -> HiddenIndent;
    pub fn as_str(&self) -> &str;
}
// in text.rs
pub struct BlockText<'a> { /* as now */ pub hidden: &'a HiddenIndent }
impl Line<'_> {
    pub fn start(&self) -> usize; // in the file, as now: whole lines
    pub fn edge(&self) -> usize;  // where it is drawn from: start, and the hidden blanks it has
}
```

`column_of`, `byte_at`, `columns_in`, `characters`, `back`, `on_a_character` and `first_position` count from the edge, tabs
too. `character_before` at the edge is the end of the line above. `nearest` never gives a byte before the edge.
`columns_in` of a stretch that begins in the hidden part begins at column 0.

- [ ] Write the failing tests in `view/tests/hidden_indent.rs`, on a block `    fn now() {\n        1\n\n    }\n`:
  the frame's runs start with `fn`, `    1`, nothing and `}`; `0`, `^` and `h` pressed ten times stop at column 0 on
  the `f`; `j j j` passes the empty line at column 0; `v` over a line gives columns from 0; a click at row 2,
  column 4 is on the `1`; `i w`, `a w`, `i {` and `d 0` leave the hidden blanks of lines that stay. Then the lines of
  the review focus 1 to 3, a line at column 0 (nothing is hidden), and `cc` on a block of one line, which keeps
  its place.
- [ ] Run them: they fail, as the blanks are drawn.
- [ ] Add `HiddenIndent`, keep it in `BlockLayout` (made in `BlockLayout::of` from the text and the layout before), and
  draw the runs from the edge.
- [ ] Give `Line` its edge and go over every caller. The rule: what a person sees or moves on is the edge; what is
  taken or put in as whole lines is the start. Say which in the caller's name or doc comment where it is not plain.
- [ ] Give each Neovim case whose lines are all indented a last line at column 0, and record again as
  `CONTRIBUTING.md` says. No case gets a `differs` for this.
- [ ] All checks pass. Commit: `Blocks are drawn from the left edge`.

## Task 2: Editing the text as it is drawn

**Files:** `view/src/actions/typing.rs`, `operators.rs`, `pasting.rs`, `edits.rs`, `view/src/selections/hidden_indent.rs`.
Tests: `view/tests/hidden_indent.rs`.

**Produces:**

```rust
impl HiddenIndent {
    /// `text`, whole lines of a block, as it is drawn: without this at the start of each line. A line with less
    /// loses what it has. `first_is_whole` says whether the first line is there from its start.
    pub(crate) fn taken_from(&self, text: &str, first_is_whole: bool) -> String;
    /// `text` as it goes into the block: with this after each line end that a line with text follows, and before
    /// the first line when that goes in at a line's start.
    pub(crate) fn put_into(&self, text: &str, first_is_whole: bool) -> String;
}
```

- [ ] Write the failing tests, on the block of task 1. The bytes sent to the core are asserted, and the text after:
  - `y y` on line 2 has `    1\n` in the register, and `y y p` puts `        1\n` below it.
  - `V G y` copies the block without its hidden blanks; pasted into a block with nothing hidden it is as it was drawn,
    and into one with 8 blanks hidden each line that has text gets 8.
  - `v` from the `f` over two lines, then `y`: the second line has lost its hidden blanks.
  - `x` typed on the empty line sends `    x`; `backspace` then leaves the line empty again.
  - `backspace` at the left edge joins the line to the one above, and no hidden blank is left between them.
  - `0 D` on `}` leaves an empty line with no blanks, and `u` brings `    }` back.
  - `o` and `enter` still give the indentation of the line, and what nobody typed after goes out whole.
  - A copy from a CRLF block and a paste into one keep their line ends.
  - Review focus 4, with `j k` bound as `escape` where a person types.
- [ ] Run them: they fail.
- [ ] Copy with `taken_from`, paste and insert with `put_into`. Text put in at the edge of a line with less than the
  hidden indentation brings what is missing. Backspace at the edge takes the hidden blanks and the line end.
- [ ] An edit that leaves a line with its hidden blanks and nothing else takes those too, in the same edit. An indent
  that the editor gave is left alone, as it has its own rule.
- [ ] All checks pass. Commit: `Copying, pasting and typing go by the text as it is drawn`.

## Task 3: A gap, and a header that is always there

**Files:** `view/src/frame.rs`, `layout.rs`, `selections/text.rs`, `shown_document.rs`, `view/the_view.rs`.
Tests: `view/tests/frame.rs`, `pointer.rs`, `moving.rs`, and those whose rows move.

**Produces:**

```rust
pub enum Row {
    /// The blank row above every header but the first.
    Gap,
    Header { text: String, has_the_cursor: bool },
    Line { /* as now */ },
}
```

**The model:** a block's rows are its header and its lines, and then a gap when another block follows. The first row of
the window shows the header of the block that the row `scroll.top()` belongs to, whatever that row is. The rows below it
are those from `top + 1` on, as now. So a line is in the window when its row is *below* the top, `rows_showing` gives a
line and the row above it (which is the header for the first line), and `Scroll` is not changed.

- [ ] Write the failing tests. Two blocks give header, lines, gap, header, lines, with `has_the_cursor` on the one where
  the first selection's head is, and `j` over the gap moves the mark. A block of 38 lines in 10 rows, scrolled to its
  middle, has its header on row 0 and nine lines below. Going up with `k` never puts the cursor on row 0. A click on
  row 0 goes to the first line shown below it, and one on a gap to the first line below. Half windows end where the
  cursor is shown. With the top on a gap, row 0 is the header of the block above it. Review focus 5.
- [ ] Run them: they fail. Then build it, and bring the rows in the other tests up to date by their meaning: no
  assertion is dropped.
- [ ] All checks pass. Commit: `Blocks have a gap between them and keep their header in sight`.

## Task 4: The bands

**Files:** `window/src/theme.rs`, each file in `window/src/built_in_themes/`, `painted_rows.rs`, `frame_element.rs`.
Tests: `window/tests/window.rs` and the theme tests.
Documents: `docs/architecture.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `.sorcerer/scry.toml` where they describe rows, columns or
copying; the status line of the design.

**Produces:** `Palette::header_band: Hsla` and `Palette::header_band_here: Hsla`, behind a header over the whole width of
the window. In flatwhite: light `0xece5da` and `0xdccfb8`, dark `0x2e2a24` and `0x453c2e`, with the header's letters as
they are, or darker (lighter in dark) where the contrast to the stronger band is under 4.5 to 1. The other themes get
colors of their own family by the same rule.

- [ ] Write the failing tests: a header row is painted with its band from the left edge to the right one, the one with
  the cursor in the stronger color, a gap in the background; the bands are behind the letters; in every theme the
  letters of a header have a contrast of 4.5 to 1 on both bands.
- [ ] Run them: they fail. Then build it.
- [ ] Bring the documents up to date.
- [ ] All checks pass. Commit: `Headers are bands, and the one with the cursor stands out`.
