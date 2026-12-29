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
- Every block that lies wholly in what was deleted is taken out with it. A block that shows more stays.
- If the definition changed while the question was open, nothing is deleted and the person is told.
- The deleted text is not put on the clipboard.

### The model: a block that is taken out is set aside

Today the core forgets a block that `space x` takes out, and has to forget the undo of its whole file with it,
as an undo could change text that nobody sees. Instead:

**A block that is taken out is set aside: the document keeps it in a list of its own, beside the blocks that
are shown. A group of the undo history holds edits, blocks set aside, or both.**

- `space x` makes a group that sets one block aside. `space d` makes one with an edit and the blocks it took
  out. `u` turns the newest group back: it takes the edits back and shows the blocks again in their places.
  `ctrl-r` does it again. Nothing is forgotten, and no undo changes text that is not shown, as the block comes
  back first.
- Adding a block is not in the history.
- A block set aside follows its file and tells nobody. The rules for shown blocks do not see it: it is in no
  order, it is never joined to another or divided, no text that comes back is put in it, and another block may
  be added over it. The list is separate for that reason.
- It lives as long as a group names it. If its definition is gone from the file when it is to come back, by an
  agent's change, it stays away and the edits are still undone.
- When it comes back over blocks that are shown, the larger one stays: it takes the place of blocks inside it,
  and stays away when it is itself inside one.
- `space w` saves the files of the blocks shown, and those of blocks that were set aside since the last
  save. The document keeps the second as a list of files, so it does not depend on the history. So the file of
  a deleted definition reaches the disk, and `space x` need no longer be refused on a file with unsaved edits.
  Such a file is named in the status row.
- Neither list is kept in the store, as the history is not.



### Messages

- `DefinitionAt { document, block, version, last_change, finding, byte }` gives its node, name, kind and
  lines, for the question. While the core has not yet read what was just typed it says so, and the view asks
  again.
- `DeleteDefinition { document, file, node }` deletes it and gives the group and the changes, as
  `TypeInBlocks` does. The core works out which lines go before it takes the lock, and takes them out as a
  typed edit if the file is still the same. It has to be a typed edit: only those can be undone.
- `Undo` and `Redo` also push `blocks_changed` when they show or hide a block.



### Approaches

| | For | Against |
|---|---|---|
| **Set the block aside (chosen)** | The block comes back as it was, at the lines it has by then; no undo changes hidden text | A second list of blocks, with rules for coming back |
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

