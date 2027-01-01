# Sizes of the panes

2027-01-01. Status: **a draft, to be approved**. It rests on neither of the two other designs of this day.

## 1. Why

The code and the notes share the window in two equal halves. The person wants to give one of them more, with keys as in tmux or
with the mouse.

## 2. What it is to be

- **`ctrl-w`, then `h` or `l`** moves the line between the panes to the left or to the right by 5 columns. After that `h` and
  `l` alone move it on, and so does a key that is held. Any other key ends this, and does what it always does. `escape` only
  ends it. The line has the accent color meanwhile, and the status row names the keys.
- **`ctrl-w`, then `=`** makes the panes equal.
- **The mouse** drags the line, which can be grabbed 4 pixels to each side. The pointer shows that, and the line takes the
  accent color. Two clicks on it make the panes equal.
- A pane keeps its 40 columns at least: the line stops there.
- The keys work from both panes, but not while typing and not with a panel open. The mouse works always.

`h` and `l` are the sides in this editor already (`ctrl-h` and `ctrl-l` go to a pane). tmux moves the line by the same letters,
behind its own prefix.

## 3. Approaches

1. **A short mode in the mapping** (chosen). `ctrl-w h` begins it, and it is a context that the mapping file declares, as all
   other modes are. A person can bind it otherwise.
2. **A time to repeat in, as tmux has** (500 ms). The view has no clock, and a key would do one thing or another by how fast
   it is pressed.
3. **`ctrl-w` before every step.** The simplest, and four steps are eight keys.

## 4. How

- `Buffers` keeps the **share** of the window that the code has, and not a number of columns. So another size of the window keeps
  the proportion. Only `view/src/buffers.rs` turns it into columns, as now.
- Each step breaks the lines anew. The row of the cursor stays in its place in both panes, by the rule that a new width has
  already. No text slides, and the line itself goes at once to where it was dragged.
- The window tells the view that the pointer is on the line, and the mapping binds the drag and the two clicks there, as it does
  all others. While the line is dragged no click or selection begins in the text, also where the pointer leaves the line.
- A key that ends the mode is then looked up as if the mode had not been there. The mapping has no such fall-through today; it
  is a setting of a layer, as `typed` is.
- With one pane on the screen the keys do nothing, and the status row says so. The share is kept for when the other is back.
- **The share is kept** for the next window, of any repository, in a small file of its own beside `window.toml`, which stays the
  person's alone. It is written when the keys or the drag end. A file that cannot be read means equal halves.

## 5. Tests

In the view: steps, the limits, `=`, the key that ends it, a change of the window's size, and the rows of both cursors. In the
window: a drag from the line, and one that leaves it. The file through its port.

## 6. Left to the builder

The names of the actions and the file, and how the pointer's shape is set.
