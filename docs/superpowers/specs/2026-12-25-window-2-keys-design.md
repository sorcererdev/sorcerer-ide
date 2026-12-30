# Window, part 2: keys

Status: approved, 2026-12-25. Built as part 2 of the window; section 12 lists what changed while
building, and the text has been corrected to match.

This is the design of part 2 of [the window design](2026-12-25-window-design.md) (section 8,
second row). That document decided the model: small actions over selections, a context, and
layers of key trees in a file (its sections 4.4, 5.7 and 5.8). This one settles what it left to
the builder for part 2, and where part 2 stops short of part 3. Where the two disagree, the
window design wins.

## 1. Why

Part 1 gave a window that shows a document and scrolls. A person cannot yet move in it. Part 2
gives the cursor, selections and the keys base, with the Vim mapping's motions, visual modes and
`y` on top. Nothing changes text yet: that is part 3.

The lasting value is the base. Part 2 is judged by whether the Vim rows are only rows: a mapping
file over actions, with no Vim in the editor's code.

## 2. The example

`src/platform/adapters/fixed_clock.rs`, version A, as one whole-file block. Line 35 is bytes 986
to 1020 and line 36 is bytes 1020 to 1038, each with its line end. On line 36, `self` starts at
byte 1028, the `.` is byte 1032 and `time` is bytes 1033 to 1037.

| Keys | Actions the mapping names | What happens |
|---|---|---|
| `3` `6` `G` | `count_digit 3`, `count_digit 6`, `move line` | The cursor is at byte 1020, the start of line 36: it was in column 0 and keeps it |
| `w` | `move next_word_start` | Byte 1028, the `s` of `self` |
| `w` `w` | `move next_word_start`, twice | Byte 1032, the `.`, then byte 1033, the `t` of `time` |
| `y` | `operator copy` | No selection, so it waits: the context `waiting` is `operator` |
| `i` `w` | `select inside_word` | The waiting copy takes bytes 1033 to 1037. The register holds `time`. The cursor is at byte 1033 |
| `V` | `set mode visual_line` | Line 36 is selected, as a whole line |
| `k` | `move up` | Lines 35 and 36 are selected |
| `y` | `copy`, `collapse start`, `set mode normal` | The register holds bytes 986 to 1038, as lines. The cursor is on line 35 |

The core is not asked anything during these keys. The text is version A throughout.

## 3. Goals, non-goals, anti-goals

Goals

- The base of section 5.7 of the window design, whole: the registry of actions, selections, the
  context, mappings as layers of key trees, the two kinds of waiting, `show_keys`, `ask_action`.
- The built-in mapping `vim` with the motions of section 5.8, the two visual modes, `y`, counts,
  the unnamed register and the system clipboard.
- A person's own mapping file is read at start and holds.
- The Neovim files: expected results recorded from a headless Neovim, kept in the repository.
- The cursor, the selections, the key list and the prompt are in the frame and painted.

Non-goals (part 3 or later, and not blocked)

- Anything that changes text: insert mode, `d`, `c`, `x`, `p`, `.`, undo, save, composition.
- Reading pushes from the core. The view's copy is still as it was when the window opened.
- Search, marks, macros, named registers other than `"+`, and the rest of Vim.

Anti-goals

- Those of the window design, section 3. Two are checked in this part: no key is handled outside
  the mapping, and the word "Vim" or a mode's name is nowhere in the editor's code outside the
  built-in mapping and the tests.
- An action registered now that can do nothing until part 3. The registry holds what works.

## 4. Approaches

The model is decided. Three choices of how to build it were open.

### 4.1 How visual modes and Vim's cursor are said without Vim in the editor

Vim's normal cursor sits on a character and cannot rest past the last one of a line. Its visual
selection includes the character under each end. In visual modes every motion extends. Visual
line takes whole lines.

- **Settings on a layer (chosen).** A layer may set a few properties of the editor, in force
  while the layer is active: the cursor's shape, where the cursor may rest, what a selection
  covers, and whether a `move` keeps the anchor. The Vim file sets them under `mode == visual`
  and the rest. Helix (a selection that includes its ends), Emacs (a mark that stays while
  motions run) and VS Code (a bar between characters) are other values of the same settings.
- Rows only. Each visual layer binds every motion again as `extend`, as Helix's own select mode
  does. No new mechanism, but twice the rows, and "includes the character under the cursor"
  still needs a home.
- The editor knows what visual means. Least work, and the anti-goal.

### 4.2 The order of building

- **A thin slice through the window first, then widen in the view (chosen).** First one key
  through the whole path: GPUI's key event, the view's input, one binding, one action, a cursor
  in the frame, a cursor painted. Then everything else is built and tested in the view, with no
  window, and the window gets its remaining work at the end. Nothing has been seen on screen yet
  and the hand run of part 1 was skipped, so the path through the toolkit is the largest unknown
  and goes first.
- The view whole, the window last. The view's tests need no window, but a surprise in how GPUI
  delivers keys would arrive after the mapping's form was fixed.

### 4.3 What a key is

- **A typed character where there is one, a named key with its modifiers where there is not
  (chosen).** `G`, `$` and `:` are bound as the characters they type, whatever keys make them on
  a keyboard. `escape` and `ctrl-d` are bound by name. GPUI gives both for each key press. The
  rule, exactly: a key pressed with Control, Option or Command is matched by its name and
  modifiers (`alt-f`, never the `ƒ` it types). So is a key with a name of more than one
  character (`escape`, `tab`, `space`, `enter`, `backspace`, `left`), with Shift as a modifier
  (`shift-tab`). Every other key is matched by the character it types, and Shift is not named.
- Physical keys with Shift. `G` would be `shift-g`, and `$` would be `shift-4` on one keyboard
  and something else on another.

## 5. Design

### 5.1 What goes into the view and what comes out

New inputs, as plain data:

- a **key**: its name (`a`, `escape`, `left`), its modifiers, and the character it types if any;
- a **click** and a **drag**, each at a row and a column of the rows shown;
- the **wheel**, as rows. It replaces part 1's `Scroll` input and goes through the mapping.

New in the frame:

- for each row, the columns that are selected;
- the cursor: its row, its column and its shape (`block` or `bar`), or none when it is off screen;
- the key list, when it is open;
- the prompt, when it is open. It is shown in the status row.

New output beside the frame and the requests: **effects**, things only the window can do. In
part 2 there are two: put a text on the system clipboard, and close the window.

### 5.2 Positions and selections

- A **position** is a block and a byte in that block's text, at a character boundary.
- A **selection** is an anchor and a head. The view holds a set of them and every action works on
  the set. Part 2 only ever makes one.
- A selection also remembers the column it wants, so `j` and `k` come back to it after a short
  line. Columns are counted as the layout draws them (a tab runs to the next stop of 4).
- The cursor skips header rows and blocks with no text (empty, or lost, behind or unreadable where
  this window never showed a text of it; changed by the maintainer on 2026-12-27). In a document with no
  text at all there is no cursor, and motions can not run.
- A motion crosses from one block to the next as it crosses a line end.
- A selection across two blocks copies as the two texts, top first. A line end is put between
  them when the first does not end in one.
- After an action that moves a head (`move`, `extend`, `select`, `collapse`, `operator`, `copy`,
  `place_cursor` and `drag_selection`) the window is scrolled, by as little as will do, so the
  head is shown. Other actions (`cancel`, `set`, counts, registers, the prompt, the key list)
  leave the window where it is. The wheel moves the window and not the cursor; the cursor may be
  off screen until the next motion. A window made smaller keeps a head that was shown, and leaves
  one that the wheel had scrolled off where it is.
- Movement is by character (`char`), not by grapheme cluster. This is a known limit.

### 5.3 Actions and the registry

An action is a value: a name and its arguments. `move next_word_start` is one. The same text form
is used in a mapping file, in the prompt and in the key list. The registry is one table in the
view. Each entry has the name, the arguments it takes, a sentence saying what it does, and what
it needs to run.

The actions of part 2:

| Action | What it does | Needs |
|---|---|---|
| `move <target>` | Moves each head to the target; the anchor follows unless the setting says it stays | a cursor |
| `extend <target>` | Moves each head; the anchor stays | a cursor |
| `select <object>` | Makes each selection the object at its head | a cursor |
| `collapse start`, `end`, `head`, `first_line` | Makes each selection empty, at that end. `first_line` is for whole lines: at the head when that is on a line above the anchor, else at the start of the anchor's line | a cursor |
| `operator <name>` | Acts on the selections, or waits for a motion when all are empty (5.6) | a cursor |
| `copy` | Puts the selected text in the register; never waits | a selection that covers something |
| `register <character>` | The next action that takes a register uses this one | |
| `count_digit <digit>` | Adds a digit to the waiting count. `count_digit 0` needs a count already begun | |
| `set <context> <value>` | Sets a context the mapping declared | |
| `cancel` | Drops the keys so far, the waiting count, register and operator | |
| `show_keys` | Opens or closes the key list | |
| `ask_action` | Opens the prompt | |
| `insert_text <text>` | Adds text to the prompt. (In part 3 it also types into the document.) | the prompt open |
| `prompt_accept`, `prompt_cancel`, `prompt_delete_back` | Run the prompt's line, close it, delete its last character | the prompt open |
| `place_cursor`, `drag_selection` | Put the cursor at the pointer; extend to the pointer | a pointer position |
| `scroll_with_wheel` | Moves the window by the rows the wheel turned | |
| `quit` | Closes the window | |

The only operator in part 2 is `copy`. `operator delete` and `operator change` come in part 3.

Targets of part 2: `left`, `right`, `up`, `down`, `next_word_start`, `previous_word_start`,
`next_word_end`, `line_start`, `first_non_blank`, `line_end`, `first_line`, `line`,
`to_character`, `before_character`, `half_window_down`, `half_window_up`. Neovim's edges needed four
more, each named for what it does and bound in one layer: `next_word_start_or_line_end` and
`previous_word_start_or_whole_lines` (while an operator waits), and `last_character_of_the_count` and
`last_line_of_the_count` (`v` and `V` after a count). Objects: `line`, `inside_word`, `around_word`,
and `inside` and `around` with one of `( [ { "`; and for the operator layer `inside_word_or_whole_lines`
and `inside_before_line_end` with a pair. `collapse` has a fourth end, `first_line`.

- A word is a run of letters, digits and `_`, or a run of other characters that are not blank.
- `first_line` is the first line of the document. `line` with a count of 36 is line 36 of the file
  of the block the cursor is in, or the nearest line that block shows. `line` with no count is
  the last line of the document. Both keep the column the selection wants, as `up` and `down`
  do, and so do the half-window targets. This is what `nvim --clean` does (`nostartofline` is
  Neovim's default), and Neovim's defaults are the measure throughout.
- `left` and `right` stay on their line. The word motions cross lines. With no word left,
  `next_word_start` and `next_word_end` go to the end of the document, after its last character, for
  every mapping; `rests` (5.5) says whether the head may stay there or is pulled back onto that
  character.
- A count repeats a motion. A count before an operator and one before its motion multiply.
- `half_window_down` moves the cursor and the window by half the rows of text shown, header rows
  counted as rows. A count before `ctrl-d` or `ctrl-u` says how many rows half a window is, at
  most a window, and that stays for later `ctrl-d` and `ctrl-u` until the window's height
  changes, as in Neovim.

Each target says what it covers when an operator takes its range: characters up to the target,
characters through the target, whole lines, or (for `w` and `b` after an operator) up to the
target, but to the end of the line above when the target is the start of a line below, and whole
lines when only blanks come before the earlier end. `next_word_start` is "up to",
`next_word_end` is "through", `up` and `down` are whole lines. "Through" does not take a line end.
Where Vim needs more than that (a copy of the last word of a line stops at the line's end), the
answer is another target or object, named for what it does and bound in the layer that is active
while an operator waits. It is never a rule in the editor. The Neovim files (5.10) say which such
targets are needed.

### 5.4 The context and conditions

The context is a set of named values. A mapping declares its own, each with its values; the first
is where it starts. The Vim mapping declares `mode`. The editor has three of its own: `waiting`
(`nothing` or `operator`), `count` (`none` or `begun`) and `prompt` (`closed` or `open`).

A condition is one or more tests joined by `and`. A test is `name == value` or `name != value`.

### 5.5 The mapping file, and how a key finds its action

A mapping is a TOML file: a name, an optional parent, the contexts it declares, short names for
the prompt, and layers. Each layer has a condition, bindings and settings.

- A binding is a sequence of keys and names one action or a list of them. A list is steps, run
  in order. It can run when its first action can; if a later one cannot, the list stops there
  and the status row says which. (The window design's "a key bound to several actions runs the
  first that can run" is read as a key bound in several layers: rule 4 below.)
- A sequence may end in `<character>`: any typed character, given to the action as its argument.
  `f <character>` is bound to `move to_character`.
- `click`, `drag` and `wheel` are bound like keys.
- A binding may be `false`: the sequence is not bound, whatever a lower layer says.

When a key arrives it is added to the keys so far. The layers whose conditions hold are looked at,
the later first:

1. A layer that binds the whole sequence to actions that can run: they are run, and the keys so
   far are dropped.
2. A layer in which the sequence starts a longer binding: the view waits for the next key. There
   is no time limit.
3. A layer that binds it to `false`: the search stops, as for no binding.
4. A layer that binds it to an action that cannot run now is passed over. This is how `0` is a
   digit of a count that has begun and the start of the line otherwise.
5. No layer: when the key typed a character and nothing was waiting for more keys, it is
   `insert_text` with that character, which in part 2 can run only in the prompt. Otherwise
   `cancel`. This is the editor's one default, and the only thing a key does that no mapping
   wrote; a mapping turns it off for a key by binding the key.

Conditions are tested when the first key of a sequence arrives.

A mapping with a parent has the parent's layers first and its own after them, so its own win. A
person's file usually begins `parent = "vim"` and holds a layer or two. Such a file needs no
`name`: it has its parent's. A file with no parent needs one, and without it the file is at fault.

A layer of keys in a person's file is given `when = "prompt == closed"`:

```toml
parent = "vim"

[[layer]]
when = "prompt == closed"
keys."H" = "move first_non_blank"
```

Without it the layer holds while a line is typed after `:` too, and it comes after the built-in
layer of the prompt, so it takes its keys from the line: an `H` typed there would move the cursor.

**Settings of a layer.** The value of the latest active layer that sets one is in force. With no
active layer setting one, it is the first value in its row. The settings are about the cursor in
the document; the prompt's cursor is always a bar at the end of its line. They do not depend on
the prompt: a layer that sets one is not given `prompt == closed`, so a selection keeps its look
while a line is typed after `:`. Only bindings are held back by the prompt.

| Setting | Values | Meaning |
|---|---|---|
| `cursor` | `bar`, `block` | How the head is drawn |
| `rests` | `anywhere`, `on_a_character` | With `on_a_character` the head is pulled back from a line's end onto its last character. It is pulled back when the selection is empty or is `with_its_ends` or `whole_lines`; a selection that is not empty and `between` is left, so `select inside_word` on `time` covers bytes 1033 to 1037 |
| `selection` | `between`, `with_its_ends`, `whole_lines` | What a selection covers: the bytes between anchor and head; those and the character at the later end (a line end there too, but not the last line end of the document); or the whole lines from one to the other |
| `move` | `collapses`, `keeps_the_anchor` | Whether `move` leaves an empty selection or extends |

The Vim file's first layer, which always holds, sets `block` and `on_a_character`. Its layer for
`mode != normal` sets `keeps_the_anchor` and `rests = "anywhere"`: in a visual mode the cursor may
stand on a line's end, and `v $ y` takes it, as in Neovim. Its layers for `mode == visual` and
`mode == visual_line` set `with_its_ends` and `whole_lines`.

A sketch, in the spelling the builder may change. It is part of the built-in file
(`view/src/keys/vim.toml`), not the whole of it:

```toml
name = "vim"
context.mode = ["normal", "visual", "visual_line"]
names.q = "quit"

# Always, also while a line is typed in the prompt: settings, and the wheel.
[[layer]]
cursor = "block"
rests = "on_a_character"
wheel = "scroll_with_wheel"

[[layer]]
when = "prompt == closed"
keys."w"             = "move next_word_start"
keys."0"             = "move line_start"
keys."g g"           = "move first_line"
keys."G"             = "move line"
keys."f <character>" = "move to_character"
keys."ctrl-d"        = "move half_window_down"
keys."y"             = "operator copy"
keys."\" <character>" = "register"
keys."v"             = "set mode visual"
keys.":"             = "ask_action"
keys."escape"        = "cancel"
keys."1"             = "count_digit 1"
click = ["place_cursor", "cancel"]
drag  = ["drag_selection", "set mode visual"]

# A 0 goes on a count that has begun; it cannot begin one.
[[layer]]
when = "prompt == closed"
keys."0" = "count_digit 0"

[[layer]]
when = "waiting == operator and prompt == closed"
keys."y"   = "select line"
keys."i w" = "select inside_word_or_whole_lines"

# What a visual mode sets; the cursor may stand on a line end.
[[layer]]
when = "mode != normal"
move = "keeps_the_anchor"
rests = "anywhere"

[[layer]]
when = "mode == visual"
selection = "with_its_ends"

# The keys of both visual modes.
[[layer]]
when = "mode != normal and prompt == closed"
keys."escape" = ["cancel", "set mode normal", "collapse head"]
click = ["place_cursor", "cancel", "set mode normal"]

[[layer]]
when = "mode == visual and prompt == closed"
keys."y" = ["copy", "collapse start", "set mode normal"]
keys."v" = ["cancel", "set mode normal", "collapse head"]

# After the layers of every mode, so that the key list shows it first.
[[layer]]
when = "prompt == closed"
keys."f1" = "show_keys"

[[layer]]
when = "prompt == open"
keys."enter"     = "prompt_accept"
keys."escape"    = "prompt_cancel"
keys."backspace" = "prompt_delete_back"
```

A mapping is checked whole when it is read: every action is in the registry with arguments that
fit, every condition names a declared context and value, every key name is known. The built-in
file is checked by a test. A person's file that fails is not used: the window opens with the
built-in mapping and the status row gives the first fault with its line. The fault is a notice
of the view's own, shown in place of the usual status until the first key is pressed, so a reply
from the core does not wipe it.

### 5.6 Waiting

- **An operator.** `operator copy` with every selection empty sets `waiting` to `operator` and
  remembers the operator. The next `move`, `extend` or `select` gives a range for each selection:
  from where the head was to the target, as the target says it covers (5.3), or the object. The
  operator acts on the ranges. The selections are then empty again and `waiting` is `nothing`.
  Where the cursor is then is Neovim's: after an operator on characters, at the start of the
  range; after one on whole lines, in its column, on the earlier of where it was and where the
  target is (`y y` and `y j` stay, `y k` goes up). With a selection that is not empty the operator
  acts at once and the mapping says what follows, as the `y` row of the visual layer does.
  - **What gives an operator up.** While one waits, a motion, an object, a digit of a count, a
    register, `show_keys` and the wheel go on with it. Any other action gives the operator up and
    is not run (`escape`, `v`, `ctrl-d`), and so does a typed character no mapping binds (`y x`).
    A click or a drag gives it up and is run, and so is every action that opens a prompt (`/`, `:`,
    `space a`): what is typed next is for its line. So does a target that is not found.
  - **An empty object is taken.** `y i (` on `()` copies nothing and the cursor goes inside, as in
    Neovim, because a later change (part 3) needs the place. The register is left as it was by a
    copy of nothing. `select` of an object that covers nothing cannot run, as there is nothing to
    select.
- **A count and a register.** They are typed first and used by the next action that takes one.
  An action that takes neither leaves them waiting, so `2` `y` `w` works. `cancel` drops them, and
  so does a click.

The register in part 2: the unnamed one is held in the view, with whether it holds characters or
whole lines. `register +` makes the next copy also an effect: the text goes to the system
clipboard.

### 5.7 The prompt and the key list

- `ask_action` opens a one-line prompt in the status row. Its line is an action in the text form
  of 5.3, or a short name the mapping gives (`q` for `quit`). `prompt_accept` runs it. A line
  that is no action gives `no action named …` in the status row. `:w` says so until part 3.
- `show_keys` lists, for the context as it is, each binding that could be reached: its keys, its
  actions and the registry's sentence. A binding hidden by a later layer or by `false` is left
  out. It is built from the layers and the registry after each input, so after `y` it shows the keys
  that finish the copy: while an operator waits, a binding that would only give the operator up
  is left out too (it still hides the one below it). Counts, registers, `escape` and `f1` stay.
  The window draws it as rows above the status row, at most 12 rows, the last being `… and N more`
  when keys are left out. The rows it takes are not the text's: the view has that many fewer rows
  for text. Opening the list, or a list that grows, scrolls by as little as will do to keep a head
  that was in view; closing it leaves the top where it is. So the head is never under the list after
  an action, and the wheel reaches the last line.

### 5.8 The window

All of this is in `window/`, on macOS, and small:

- A key press becomes the view's key: GPUI's `Keystroke` gives the name, the modifiers and
  `key_char`, the character typed. The element holds the focus so that it gets keys.
- Mouse down and mouse move with the button held become a click and a drag at a row and column.
  The column comes from the shaped row, so a wide character does not throw it off.
- The wheel becomes the wheel input.
- Paint: the selected columns behind the text, the cursor, the key list, the prompt.
- Effects: the clipboard through GPUI, and closing the window.
- At start it reads the person's mapping and gives its text to the view.

### 5.9 A person's own mapping

- The file is `keys.toml` in the folder `sorcerer-ide` of the configuration folder:
  `$XDG_CONFIG_HOME` when it is set, else `~/.config`, on macOS and Linux alike; `%APPDATA%` on
  Windows.
- Looking for it and reading it is I/O, and lives in `view/src/link/`, which is already the place
  for "the files it looks for". Reading a mapping from text is pure.
- It is read once, at start. No file is no fault.

### 5.10 The Neovim files

- `view/tests/neovim/cases.toml` is written by hand. A case is a name, the file it starts from,
  where the cursor starts, and the keys, in the mapping's own spelling.
- `view/tests/neovim/record.lua` is run by
  `nvim --clean -n --headless -l view/tests/neovim/record.lua`, from the repository's root (`-n`: no
  swap file, so a Neovim of the person's own is not disturbed). It plays each case and
  writes `view/tests/neovim/expected.json`: for each case the cursor (line and byte column), the
  mode, and the unnamed register with its kind. The file names the Neovim version that wrote it.
  A case that turns on the window's height (`Ctrl-d`, `Ctrl-u`) names the rows of text; the
  script sets Neovim's `scroll` to half of it and the test gives the view a window of that
  many rows. If the header row still makes one differ, the case is marked as below.
- A test of the view reads both files, plays each case through the built-in mapping against an
  in-process core, and compares. Neovim is not needed to run it, and CI does not have it.
- The cases are the definition of "Vim basics" for part 2: every key of section 5.8 of the window
  design that part 2 holds, alone, with a count, after `y`, and in each visual mode, at the edges
  that matter (first and last line, empty line, line end, a word of punctuation). A case where
  the view is meant to differ from Neovim is not left failing: it is marked in `cases.toml` with
  the reason, and listed in the part's report.
- The system clipboard is not in these files; a headless Neovim has none.

## 6. Where part 2 stops

- `y` has no `p`. The tests read the register from the view. By hand, `"+y` and a paste into
  another program show it.
- `:q` works. `:w` is not an action yet.
- The mapping has no insert mode and no key that enters it.
- `.` is part 3's. Nothing is recorded yet; actions are already values, which is what it needs.
- Typed text reaches the view as a key's character. Part 3 adds the toolkit's text input, for
  composition.

## 7. Tests

- **View**, with no window, on all three systems, against a core built `in_memory()`: by action
  and by key. Each action; the lookup rules of 5.5 one by one; the settings; both kinds of
  waiting; the prompt; the key list; the frame's cursor and selected columns; scrolling to the
  head; a document of two blocks and one with a block that has no text.
- **The base is not Vim-shaped.** Two small mappings live in the tests. One orders "copy a word"
  as Helix does (`select`, then `copy`), one binds it as VS Code would (one key: `extend`, then
  `copy`). Both leave the same register as the Vim rows.
- **A person's file.** A mapping with `parent = "vim"` that rebinds one key and takes one away;
  a file with a fault.
- **The Neovim files** (5.10).
- **The anti-goals.** A spellbook rule that no Rust file of `view/src/` or `window/src/` names
  Vim, if a rule can say it; a noted gap if not. One file is let off: the table of built-in
  mappings, which gives the file its name. The names of modes are left to review.
- **Window**, on macOS, few: a key reaches the view; a click places the cursor; the cursor and a
  selection are painted; a copy to `+` reaches the clipboard; `quit` closes the window.

## 8. Dependencies

| Dependency | License | Used by | Behind |
|---|---|---|---|
| `toml` | MIT or Apache-2.0 | `view` | The mapping reader |

The license is read again from the crate when it is added. Nothing else is new.

## 9. Calls made by the author, open to overrule

1. **Settings on a layer** carry what Vim's modes mean (4.1).
2. **A thin slice through the window first** (4.2).
3. **A key is its typed character, or its name with modifiers** (4.3).
4. **The wheel goes through the mapping**, so no gesture is handled outside it.
5. **The wheel does not move the cursor**; the cursor may be off screen. Vim keeps it on screen.
6. **`gg` and a bare `G` are the document's first and last line; `36G` is line 36 of the cursor's
   file.** In a document of one whole file these are Vim's.
7. **Motions cross blocks; a selection across blocks copies as the texts joined.**
8. **A count multiplies with a second count**, and a count or register waits through an action
   that does not take one.
9. **`f1` opens the key list.** Vim has no key for it.
10. **A person's mapping is `~/.config/sorcerer-ide/keys.toml`** on macOS too, and a file with a
    fault is set aside whole, with the fault in the status row.
11. **A binding of `false` takes a key away.**
12. **Movement is by `char`**, not by grapheme cluster.
13. **No stubs for part 3 in the registry.** `:w` is an unknown action until then.
14. **The cases file defines Vim basics for part 2**, and a meant difference is marked, not left
    failing.
15. **Part 2 goes on without the hand run of part 1.** The first task that paints is the first
    time anything is checked by eye, in part 2's own hand run.
16. **A list of actions is steps in order**, and "the first that can run" is about layers (5.5).
17. **Neovim's defaults are the measure**, so `G`, `gg`, `Ctrl-d` and `Ctrl-u` keep the column.
18. **Keys with Control, Option or Command, and keys with a name, are matched by name; the rest
    by the character typed** (4.3).
19. **One default outside the mapping**: an unbound typed character is `insert_text`, any other
    unbound key is `cancel` (5.5).

Settled after this part: the two MPL-2.0 packages that GPUI brings are allowed (CONTRIBUTING.md,
"Dependencies and their licenses").

## 10. Left to the builder

- The spelling of the mapping file, of key names, of conditions and of settings.
- The names of types and how the view is split into modules.
- How the frame says a selection and a cursor, and how the window paints them.
- The exact list of cases, within 5.10, and which extra targets Vim's edges need.
- The names GPUI gives for focus, key and mouse events, read from its source as in part 1.

## 11. Run at the end

By the maintainer, with a core serving.

1. `sorcerer-ide-window src/platform/adapters/fixed_clock.rs`. The file shows, with a cursor on
   its first line.
2. The keys of the example in section 2, one by one. The cursor and the selection move as the
   table says.
3. `"+yiw`, then paste in another program: the word under the cursor.
4. `f1`: the key list. `y`: it now shows the keys that finish a copy. `escape`.
5. A click and a drag place the cursor and select. The wheel scrolls.
6. Write `~/.config/sorcerer-ide/keys.toml` with `parent = "vim"` and a layer with
   `when = "prompt == closed"` that binds `H` to `move first_non_blank`. Without the `when` the layer
   would take the `H` from the prompt (5.5). Start the window again: `H` holds, and every other key
   is as before.
7. `:q` closes the window.

## 12. What changed while building

Approved on 2026-12-25 and built as the plan said, with the changes below. The text above has been
corrected where it was wrong; this list says what changed and why, so that a reader of the
history can follow it. [The report of part 2](../../reports/2026-12-26-window-2.md) has every
ruling made on the way, the numbers, and what is known not to work.

1. **More targets and objects, all rows of the mapping (5.3).** Neovim's edges needed
   `next_word_start_or_line_end` and `previous_word_start_or_whole_lines` (bound while an operator
   waits), `last_character_of_the_count` and `last_line_of_the_count` (`v` and `V` after a count),
   the objects `inside_word_or_whole_lines` and `inside_before_line_end` (the operator layer), and a
   fourth end of `collapse`, `first_line`. None is a rule of the editor. Two more targets,
   `next_word_start_or_document_end` and `next_word_end_or_document_end`, were built and dropped
   again by the final review: the plain word motions now go to the document's end themselves.
2. **Four reaches, not three (5.3).** The fourth, "up to, or whole lines", is for `y w` and `y b`.
3. **A count sets the half window for good (5.3).** After `3 ctrl-d`, a later `ctrl-d` or `ctrl-u`
   moves three rows too, until the window's height changes. Neovim does this.
4. **Settings (5.5).** The layer that sets `block` and `on_a_character` always holds, and no
   setting depends on the prompt, so a selection does not change while a line is typed after `:`.
   Both visual modes set `rests = "anywhere"`, since in Neovim's visual modes the cursor can stand
   on a line end and `v $ y` takes it. `with_its_ends` leaves out the last line end of the
   document. The sketch has `escape` and `v` in the order that works in a document with no text
   (the mode is set before the selection collapses), a click that also drops what waits and the
   drag that sets `visual`, the digits `1` to `9` in the base layer and `0` apart, and `f1` in a
   layer of its own.
5. **A person's own file (5.5).** With a parent it needs no name; the file of step 6 of section 11
   has none. That file's layer has `when = "prompt == closed"`, which the first text left out: it
   would have taken its key from the prompt.
6. **What scrolls the window to the head (5.2).** Only the actions that move a head, and a window
   made smaller, which keeps a head that was in view.
7. **Operators (5.6).** Where the cursor goes after one, what gives one up, and an empty object.
8. **The key list (5.7).** It leaves out what would only give an operator up, it takes its rows
   from the text, so the head is never under it, and it is worked out after each input, not for
   each frame.
9. **A click drops a waiting count and register (5.6),** and the window sends a drag only when the
   pointer reaches another character.
10. **The Neovim files (5.10).** 339 cases, 5 of them marked as meant to differ; the report lists
    them with their reasons. They are recorded with `-n`, so a Neovim of the person's own is not
    disturbed.
