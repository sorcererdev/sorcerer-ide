# The menu of keys

2026-12-29. Status: **approved.** Issue
[#32](https://github.com/sorcererdev/sorcerer-ide/issues/32).


## 1. Why

After `space` nothing is shown, so its keys have to be known already. The list of keys is on `f1`, which is
awkward to reach. A person who pauses in the middle of a sequence should see what can come next.

## 2. What a person sees

| Pressed | Shown |
|---|---|
| `space`, then a pause | The menu: `space a  add a block`, `space x  remove this block`, `space w  save`, `space ?  show all keys` |
| `space w` without a pause | No menu. The files are saved |
| `space`, a pause, `escape` | The menu, then no menu |
| `g`, then a pause | One row: `g g  move first_line` |
| `d`, then a pause | No menu: `d` is a whole binding, and its operator waits for a motion |
| `d i`, then a pause | The objects: `i w`, `i (` and the others |
| `j` while typing, with `j k` bound | No menu, however long the pause. The `j` is shown as now |
| `space ?` | Every key that can be reached. `space ?` again closes the list |

While a person types, `space` is text. They leave typing first, as in Neovim, and then press `space ?`.

## 3. The model

**The menu is the list of keys, shown because the pending keys have waited.**

- `PendingKeys` remembers whether it has waited. A key that goes on with the sequence keeps that, so an open
  menu narrows at once. When the sequence ends the mark is gone with it, so nothing closes the menu.
- The list is shown when it was opened by hand, or when the pending keys have waited. The list to add from
  still takes its place.
- **Pending keys that are text do not wait.** They are text when characters are accepted where the person is
  and each of the keys typed one. That is the `j` of `j k`.

Nothing here names `space` or a mode. A mapping with no modes, where typing is always on, can bind
`ctrl-k ctrl-s`: `ctrl-k` types no character, so its menu shows. The key that opens the full list is a binding
like any other (`show_keys`), so such a mapping can put it on `ctrl-k ?`.

## 4. The wait

The view says that it wants to be told when the pending keys have waited, and the window tells it with a new
input after 250 ms. Each key begins the wait again, and a wait that was begun for earlier keys is dropped: `g g`
and then `space` gives `space` its whole wait. The view reads no clock, so a test gives the input itself.

`AMomentPassed` is not used for this. It also settles replies of the core that were kept, and one moment may
have begun long before the key.

## 5. Short names

A binding in a mapping file may have a name:

```toml
keys."space a" = { do = "add_to_document", name = "add a block" }
keys."space w" = { do = ["save"], name = "save" }
```

`do` is what a binding is today: the text of an action, or a list of them. `false` has no name. An empty name, a
table with no `do` and an unknown key in it are faults, told with their line. A list of keys shows the name, or
the text of the actions where there is none. The three forms of today stay.

## 6. The built-in mapping

- `space ?` is `show_keys` and `space w` is `save`, outside typing and with the prompt closed.
- `f1` is not bound. A person's own mapping may still bind it.
- The four keys after `space` have names. Others get one when somebody misses it.

## 7. Room for the full list

The list takes 12 rows at most, so of about 50 keys it shows 11 and `… and 39 more`. `space ?` is to show every
key, so a list opened by hand takes the rows it needs and leaves the text at least 3. What still does not fit
is counted in the last row, as now. The menu keeps the limit of 12.

## 8. Approaches

When the menu shows:

- **After a short wait** (chosen by the maintainer): one rule for every sequence, and fast typing never moves
  the code.
- At once for any sequence: no timer, but `g g` flashes the menu each time.
- At once after `space` only: makes one key a special case.

Where the names are:

- **In the mapping file, optional** (chosen by the maintainer): a binding of several actions can have one name,
  and so can those of a person's own mapping.
- In the registry: no new syntax, but every `move` would have the same name.

## 9. Not in this work

A menu after an operator alone, names for groups of keys, scrolling in the list, and a setting for the wait.

## 10. Order of the work

Each step is tested through the view and leaves the program working.

1. `space w` and `space ?` are bound and `f1` is not. The tests and CONTRIBUTING.md follow.
2. The mark on `PendingKeys`, the new input, and the menu in the view.
3. The timer in the window.
4. Names: the reader, the binding, the list, and the four names.
5. The rows of the full list.
6. docs/architecture.md, and the hand run.
