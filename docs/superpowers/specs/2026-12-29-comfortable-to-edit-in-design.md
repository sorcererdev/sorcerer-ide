# Comfortable to edit in: design

Issues #33 to #36. Status: approved on 2026-12-29. Section 1 (#33) is built.

## What it is for

The window is used every day to write code, and four things are in the way: it is easy to type into the
wrong block, text does not travel to and from other applications, lines are indented by hand, and a
definition cannot be deleted. After this milestone none of these needs a thought.

Not in it: showing agent changes, long lines (they are still cut off), closing brackets put in for you,
formatting of code, and registers beyond the one there is.

## 1. Blocks apart, and drawn from the left edge (#33)

### What is seen

```
▓ src/clock.rs  lines 35-37  unsaved ▓▓▓▓▓▓     the block with the cursor
fn now(&self) -> SystemTime {
    self.time
}

░ src/main.rs  lines 10-24 ░░░░░░░░░░░░░░░░░
fn main() {
```

- A blank row stands above every header but the first.
- The header is a band over the whole width. The band of the block with the cursor has a stronger color.
  Both colors are new in the theme (`header_band`, `header_band_here`), in light and dark.
- The first row of the window is always the header of the block that the text below it belongs to. When a
  long block is scrolled, its header stays there. The rows for text are one fewer, so the cursor is never
  behind it.
- The left margin stays empty. It is kept for the bars that will mark agent changes.

### The model: the text as it is drawn

**Each block knows its hidden indentation: the run of blanks that all its lines shared when it came**, lines of
only blanks not counted. The text as drawn and the text of the file are translations of each other: a line of
the file is the hidden indentation and the drawn line, and a drawn line with nothing on it is an empty line. A
person edits the drawn text, and each edit is translated once, on its way to the core. So for a person the block
starts at the left edge:

- `0`, `h`, `^` and backspace treat the left edge as the start of the line. The cursor is never inside the
  hidden part. Backspace at the edge joins the line to the one above, as at the start of any line.
- Columns, also the one that `j` and `k` keep, are counted from the left edge.
- Whole lines are still whole lines: `dd` takes the hidden part too.
- Copied text has no hidden indentation. Pasted text gets that of the block it goes into, on each line that
  starts in it. So `yyp` gives the same line twice, and a method copied to another application starts at
  its left edge.
- Text typed on a line that is empty in the file brings the hidden indentation with it, and when the last drawn
  character of a line goes, the hidden blanks go too. Without the first, one letter on an empty line would
  leave the block with nothing to hide, and all of it would jump. Without the second, blanks would be left at the
  ends of lines.
- A block whose lines are all blank keeps the hidden indentation it had last. So `cc` on a block of one line
  types at the same place in the file.
- What a person types in the block never changes its hidden indentation. So `c w static` on `const A: u8 = 1;`
  types at the right place, although the line starts with a blank in between.

The file keeps its indentation; only the edits above ever change it.

Consequences to know:

- A block with a line at column 0, such as one in a raw string, has nothing to hide and is drawn as it is.
- `>` on all lines of a block is seen, as the hidden indentation does not follow. `<` moves nothing further left
  than the left edge: to give a definition less indentation than it came with, open the whole file. An edit
  by somebody else, an undo or a new reading works the hidden indentation out again, and the block may then
  move once.
- Text pasted between blocks of different depth may need a `>>`.

### Where

The view alone knows of it, and the window gets columns, as now. A line in `selections/text.rs` gets two names
for where it begins: its start in the file and its left edge. Some 50 places in 15 files use the start today,
and each has to say which it means: `dd` and `o` mean the start, and `0`, `I`, backspace and the text objects
the edge. Tabs are drawn from the edge.



### Approaches

| | For | Against |
|---|---|---|
| **The indentation all lines share (chosen)** | One rule; no line can be left of the edge | A line at column 0 turns it off |
| The indentation of the first line | Steady while typing | Lines with less have no true place |
| The window moves the block left | Little to change | Every key still acts on columns nobody sees |

## 2. One clipboard (#34)

**The register is the system clipboard.** There is no second one beside it.

- `y`, `d`, `x`, `c` and their visual forms write to it. `p` and `P` read it. `"+` and `""` still work and
  mean the same.
- `p` over a selection puts the replaced text on it, and `P` leaves it alone.
- Whole lines: the view remembers what it copied last. If the clipboard still has that text, it is lines or
  characters as it was copied. Any other text is lines when it ends in a line end. This rule is there now.
- `cmd-c` and `cmd-x` take the selection, or the line when nothing is selected. `cmd-v` puts the text at the
  cursor and leaves the cursor behind it, replaces a selection without copying it, and is part of the same
  undo as the typing around it. All three work in every mode, and are bindings in `vim.toml`.
- `cmd-v` in the prompt puts in the first line of the text.
- A clipboard with no text, such as one with a picture, pastes nothing and says so.
- `.` after `p` reads the clipboard again, as now. `.` after typing that had a `cmd-v` in it types the text that
  was pasted then.

The cost, which was accepted: `x` replaces what was copied in another application.

## 3. Indentation (#35)

**A new line is indented as the nearest line above it that is not blank, one level more when that line ends
with an opening bracket (in YAML also with `:`), and one level less when the new line starts with a closing
one.** A comment after the bracket does not count. With no such line above in the block, the line below
decides, and with neither it is the left edge.

- It holds for `enter`, `o` and `O`, on a blank line too.
- `enter` between `{` and `}` puts the bracket on a line of its own and the cursor on an indented line
  between. A closing bracket typed as the first character of a line moves the line to the indentation of the
  line that opened it. So does a pasted text of one line, and one of several goes in as it is.
- An indentation that nobody typed after is taken out again, as now.
- One level is the block's, found when its text comes; what is typed there does not change it. It is a tab where
  its lines start with tabs, and otherwise the commonest step from a line to a deeper one below it, steps of 1
  not counted. Of two as common it is the usual one or the smaller. A block that shows none has the usual: 4
  blanks for Rust and 2 for the rest.
- In YAML a key behind a dash begins a mapping, so the line counts as indented up to that key: below
  `  - with:` it is 6 blanks.
- `tab` puts in blanks up to the next stop, or a tab where the block uses tabs. Backspace among the blanks at
  the start of a line goes back one stop.
- `>` and `<` are operators: `>>`, `3>>`, `>j`, and `>` on a selection, which stays selected. `space > >` and
  `space < <` do the same to the line. Blank lines are not moved. One key is one undo.

A known limit: after a chain of calls over several lines the next line stays as deep as the chain, until
`cargo fmt` or a backspace.

### Approaches

| | For | Against |
|---|---|---|
| **The line above and brackets (chosen)** | Works on half-typed code; the same for every language | Does not know chains or long expressions |
| The syntax tree | Exact in whole code | Code is broken at the very moment `enter` is pressed |
| Run the formatter | Exact | Slow, for Rust alone, and moves other lines |

## 4. Deleting a definition, and undo that knows blocks (#36)

### Deleting

`space d` asks in the status row: `delete fn now from clock.rs, lines 35-37? y/n`. Only `y` deletes. Any
other key closes the question and does nothing else.

- What goes is the smallest definition around the cursor, with its doc comment, its attributes and the
  comment after it, as `delete_node` does now. Where there is none, or the file does not parse, the
  status row says so.
- **A definition** is, in Rust, a function, method, struct, enum, union, trait, impl, module, constant,
  static, type alias or macro; in Markdown a section; in TOML a table. JSON and YAML have none. The core
  has one list of these for each language, in `workspace`, and #37 uses the same.
- If the definition or what goes with it changed while the question was open, nothing is deleted and the person is
  told. A definition that shares a line with other code cannot be deleted, and the status row says so.
- The deleted text is not put on the clipboard.

### The model: a block that is taken out is away

Today the core forgets a block that `space x` takes out, and has to forget the undo of its whole file with it,
as an undo could change text that nobody sees. Instead:

**A document has one list of blocks, and a block in it is shown or away. An away block is a block in every other
respect: it follows its file, its node is found again, it is lost with its file, and it keeps its place in the
list. `space x`, `space d`, `u` and `ctrl-r` change only which blocks are shown.**

- What holds between two blocks holds among the shown ones: the order told, that none overlaps another, that a
  blank one joins its neighbor, that a divided one makes new blocks, whose a text is at an edge that two share. An
  away block is alone: a block may be added over it, nobody is told of it, and it is divided only once it is shown.
- A group of the history holds edits, the blocks away while it is made, and those away while it is undone. A turn
  takes the edits back and then swaps the two sets. `space x` makes a group with one block. `space d` makes one with
  an edit, and each time takes out every shown block that the edit left blank. Adding a block is not in the history.
- A text that comes back goes into each block that had it, shown or away. When no shown block that had it is at its
  place, a text of a deletion is in no shown block, unless one has bytes on both sides of it. A typed text goes into the
  shown block that touches the place instead, because a redo may bring back typed code whose own block is gone, and in
  no block nobody would see it.
- An undo of a deletion brings back what the question named, as it was. It says which of its own blocks stayed away,
  and nothing of the lines around them that no block showed before either.
- A block comes back at its place in the list. It stays away, and the person is told, when it is lost, when it has
  nothing but blanks and had more as it went, or when it shares a byte with a shown block that is not inside it.
  Shown blocks inside it go away in its place, as the group's second set. A block is inside another when that one has
  all its bytes and more. So a turn hides no text that is shown, and no undo changes text that is not shown: the group
  that took a block out is turned before any older one. Where a block had to stay away, an older one may still change
  its text, and the person is told each time. A block that is divided is in its group with all its parts, and each
  part counts as having had the texts that the whole of it had. So a deleted text comes back in the part at its place.
- A line that two blocks share goes whole to the one that has something on it, when a finding ends. Where both have
  something on it, each keeps its part.
- After `u` the cursor goes to the top of what came back: the first block that is shown again, or the text above it
  that came back too.
- `space w` saves the files of the shown blocks, and those of blocks that were set aside since the last save, so
  `space x` is not refused on unsaved edits. After that the file of an away block is left alone, until an undo or a
  redo in this document changes it. A save by an agent counts as well. An away block is forgotten when no group names
  it and its file is saved. The store keeps the shown blocks, and no history.

### Messages

- `DefinitionAt { document, block, version, last_change, finding, byte }` gives its node, name, kind and
  lines, for the question, and a hash of the text of those lines. While the core has not yet read what was just typed
  it says so, and the view asks again.
- `DeleteDefinition { document, file, node, lines_hash }` deletes it and gives the group and the changes, as
  `TypeInBlocks` does. The core works out which lines go before it takes the lock, and takes them out as a
  typed edit if the file is still the same. It has to be a typed edit: only those can be undone. It is refused when
  the text of those lines is not the one that the question named.
- `Undo` and `Redo` also push `blocks_changed` when they show or hide a block.



### Approaches

| | For | Against |
|---|---|---|
| **One list, a block shown or away (chosen)** | The block comes back as it was, at the lines it has by then; no undo changes hidden text | What holds between two blocks must leave the away out |
| Keep a note in the history and find the node again | Holds less | The node may have changed or moved, and saving needs its own rule |
| Undo of code only | Least work | `u` changes code that is not on the screen |

## Tests

At the service level, as everywhere. The view's tests drive keys and compare frames: each motion, each
operator, the pointer and a composition in a block with hidden indentation; `j k` in every typing case.

Of the 993 cases that are compared with Neovim, 31 have a text whose lines are all indented, such as `0` on
`'    self.time\n'`. There the window now means something else on purpose. Those texts get a last line at column
0, so that nothing is hidden, and are recorded again with Neovim. The other cases stay as they are. All must
pass.

The core's tests cover the history with blocks: undo and redo of `space x` and `space d`, an agent's change
between the two, a block added over one set aside or inside it, and saving a file whose last block is gone.

Each issue is planned, built, reviewed and merged on its own, in the order above. `CLAUDE.md`,
`docs/architecture.md`, `scry.toml` and `rules.toml` change with the issue that changes what they say.

