# The menu of keys: report, 2026-12-29

A person who pauses in the middle of a sequence of keys now sees what can come next, and `space ?` shows every key.
The design is [here](../superpowers/specs/2026-12-29-space-menu-design.md), the plan
[here](../superpowers/plans/2026-12-29-space-menu.md). [The architecture document](../architecture.md) says how it
works.

**Nobody has run this by hand.** The rows of [the hand run](#the-hand-run) are held by tests, some of them with the
window drawn on GPUI's test platform. A real keyboard and a real screen have not been tried. An attempt to drive the
window with a tool that controls the desktop failed: the tool found no window of the program.

## What was built

| Part | Built |
|---|---|
| The keys | `space ?` shows all keys and `space w` saves, outside typing. `f1` is not bound. |
| The menu | The list of keys is also shown when the keys that have begun have waited 250 ms. The next key narrows or closes it. |
| Text does not wait | The `j` of `j k` while typing, or in the prompt, has no menu. |
| Names | A binding may be written `{ do = "save", name = "save" }`. The list shows the name in place of the actions. |
| The full list | It takes the rows it needs and leaves the text at least 3. The menu takes at most 12. `escape` closes the list once nothing else has begun. |

**Tests:** 2,389 pass and none fail: 1,354 in the core, 938 in the view, 97 in the window. All was run on macOS.

## What differs from the plan

- The constant for the 12 rows is now `MENU_ROWS`, not `KEY_LIST_ROWS`, as only the menu has that limit.
- CONTRIBUTING.md does not say what `space ?` and `space w` do. The list itself does.

## Known limits

- In a window of 20 rows the full list leaves 3 rows of text and still counts some keys in its last row. The list
  does not scroll. A taller window shows them all.
- In a window with 3 rows or fewer above the status row, `space ?` shows no list.

## The hand run

Install both programs (`cargo install --path .` and `cargo install --path window`), and open the window on a file.
The core did not change, so one that serves may go on. Leave typing before each row, and press `escape` after it.

| # | Do | See |
|---|---|---|
| 1 | `space`, then wait | Four rows above the status row: `show all keys`, `add a block`, `remove this block` and `save` |
| 2 | `space w` without a pause | No menu. The status row says that the file is saved, or that there is nothing to save |
| 3 | `space`, wait, `escape` | The menu, then no menu |
| 4 | `g`, then wait | One row: `g g`, `move first_line` |
| 5 | `d`, then wait | No menu |
| 6 | `d i`, then wait | The objects: `i w`, `i (` and the others |
| 7 | With `j k` bound for typing in your own [mapping file](../../CONTRIBUTING.md#keys-and-recording-the-neovim-files): `i`, `j`, wait, `k` | No menu, however long the pause. The `j` is underlined at the cursor, and `k` leaves typing with no `j` in the text |
| 8 | `space ?`, then `escape`. The same with `space ?` in place of `escape` | Every key that can be reached, or as many as leave 3 rows of text. Then the list is closed |

The tests that hold these rows: `view/tests/menu.rs` for rows 1 to 7, `view/tests/key_list.rs` for row 8, and
`window/tests/window.rs` for the 250 ms, the painted names and the painted full list.
