# The menu of keys: Implementation Plan

**How this is built:** the maintainer writes the code, one task at a time, and an agent guides and reviews. Each
task ends with a review before the next begins. If an agent is given a task instead: superpowers:executing-plans.

**Goal:** A person who pauses in the middle of a sequence of keys sees what can come next, and `space ?` shows
every key.

**Architecture:** The menu is the list of keys that exists today, shown because the pending keys have waited. The
view numbers each wait and says which one it wants; the window holds the timer and gives the number back. Names
are a new, optional part of a binding in the mapping file.

**Tech stack:** Rust (view and window 1.100). No new dependency.

**Spec:** [the design](../specs/2026-12-29-space-menu-design.md). Read it before a task.

## Global constraints

- The rules of `CLAUDE.md` hold. An agent changes files only through the `mcp__sorcerer__` tools.
- No file of `view/src/` or `window/src/` names a mode, and none names `space` as a key. Only the mapping does.
- The view reads no clock. The wait is 250 ms, and that number is in the window only.
- The menu has at most 12 rows (`KEY_LIST_ROWS`). A list opened by hand leaves the text at least 3.
- After every task these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace --no-fail-fast`, `spellbook check` and `spellbook sync --check`.
- Commits are signed off (`git commit -s`), one for each task.

## Review focus

What the design does not say, and a person would meet. Each has its test in the task named.

1. The core pushes a change of somebody else during the wait: the wait goes on and is not begun again (task 3).
2. `g`, `escape`, `g` within 250 ms: the first wait does not open the menu of the second `g` (tasks 2 and 3).
3. The menu is open and `?` follows: the full list opens, and one `space ?` closes it (task 2).
4. A name with a line break in it, or only spaces, is a fault: the window paints one row for each key (task 4).
5. A window of 5 rows: `space ?` leaves the text 3 rows, and nothing panics at 0 to 3 rows (task 5).

## Task 1: `space ?` and `space w`, and no `f1`

**Files**
- Change: `view/src/keys/vim.toml`, `CONTRIBUTING.md` (the sentence with `f1`)
- Tests: `view/tests/mapping.rs`, `view/tests/key_list.rs`, and those that press `f1`: `repeating.rs`,
  `choosing.rs`, `connecting_again.rs`, `changes.rs`, `pointer.rs`, `pasting.rs`, `new_lines.rs`, and
  `window/tests/window.rs`

- [ ] **1. Write the failing tests** in `view/tests/mapping.rs`. Add two rows to the table of
  `blocks_are_added_and_taken_out_where_characters_are_not_typed`, and rename the test to
  `the_keys_after_space_are_bound_where_characters_are_not_typed`:

  ```rust
  (["space", "w"], "save"),
  (["space", "?"], "show_keys"),
  ```

  And a new one in `view/tests/key_list.rs`:

  ```rust
  #[test]
  fn f1_is_not_bound() {
      let mut view = view_of(BUILT_IN);
      press(&mut view, "f1");
      assert_eq!(view.frame().keys, None);
  }
  ```

- [ ] **2. See them fail:** `cargo test -p sorcerer-ide-view --test mapping --test key_list`.
- [ ] **3. Change `vim.toml`.** `keys."space w" = "save"` goes in the layer of `space a`, below `space x`. The layer
  with `f1` gets `when = "mode != insert and prompt == closed"` and holds `keys."space ?" = "show_keys"`. It stays
  after the layers of every mode, so `space ?` is still the first line of the list.
- [ ] **4. Mend the tests that press `f1`.** Three cases:
  - Where characters are not typed: `f1` becomes `space ?`, in the keys pressed and in the lines looked for.
    `f1_opens_and_closes_the_list` becomes `space_and_a_question_mark_open_and_close_the_list`.
  - While typing (`changes.rs`: `i a f1 f1`, and `new_lines.rs`: `o f1 f1`): run the action by its name, twice, with
    `run(&mut desk.view, "show_keys")`. The tests are about the list, not about its key.
  - In the prompt (`prompt.rs`): leave it. `f1` was not bound there before either.

  In `window/tests/window.rs`, `cx.simulate_keystrokes("f1")` becomes `cx.simulate_keystrokes("space ?")`. If the
  test platform gives no character for `?`, use `press_as_reported(cx, "shift-/->?")` for that key.
- [ ] **5. Change CONTRIBUTING.md:** `space ?` lists the keys that can be reached and closes the list, and `space w`
  saves.
- [ ] **6. See all pass**, then commit: `space ? lists the keys and space w saves`.

## Task 2: the menu, in the view

**Files**
- Change: `view/src/keys/lookup.rs` (`PendingKeys`), `view/src/keys/key_state.rs`, `view/src/input.rs`,
  `view/src/view/the_view.rs`
- Test: new `view/tests/menu.rs`

**What later tasks use**

```rust
// view/src/keys/lookup.rs
/// Which wait for the next key this is, counted from the start of the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeysWait(u64);

// view/src/input.rs
/// The keys that have begun have waited as long as the view asked (`View::wait_wanted`).
Input::KeysHaveWaited(KeysWait)

// view/src/view/the_view.rs
/// The wait that `Input::KeysHaveWaited` is to end, or `None` when no menu is to come.
pub fn wait_wanted(&self) -> Option<KeysWait>
```

**The decisions**

- `PendingKeys` gets a private `waited: Waited`, an enum of `NotYet` and `LongEnough`. `after` keeps it when a
  sequence goes on, which `..begun` does already, and starts with `NotYet`.
- `KeyState` holds the number of the last wait. Only `handle_press` begins a new one, when a key leaves a sequence
  pending. `keep_the_keys`, which `from_core.rs` calls when a block goes, does not: that is no key.
- `KeyState::wait_wanted()` is `None` when nothing is pending, when the keys have waited, and when they are text:
  `self.accepts_text() && keys.typed().is_some()`.
- `KeysHaveWaited(wait)` marks the pending keys if `wait` is the one wanted now. Otherwise it changes nothing.
- `lines_of_the_key_list` gives the lines when the list was opened by hand or the pending keys have waited, and not
  while `is_choosing()`.

- [ ] **1. Write the failing tests** in `view/tests/menu.rs`. A helper stands in for the window:

  ```rust
  fn pause(view: &mut View) {
      if let Some(wait) = view.wait_wanted() {
          view.take(Input::KeysHaveWaited(wait));
      }
  }
  ```

  `menu_after(mapping, keys)` presses `keys`, pauses, and gives the spellings in `frame().keys`, or `None`.

  | Test | Asserts |
  |---|---|
  | `after_a_pause_the_menu_has_the_keys_that_go_on` | `space`: no list before the pause, then `["space ?", "space a", "space x", "space w"]`. `g`: `["g g"]` |
  | `a_key_that_ends_the_sequence_closes_the_menu` | `space`, pause, `escape`: `None`. So also `space`, pause, `a`, which has `choices` |
  | `with_no_pause_there_is_no_menu` | `space w`: `None`, and `wait_wanted()` is `None` |
  | `an_operator_alone_has_no_menu` | `d`: `wait_wanted()` is `None`. `d i`, pause: the list has `i w` and no `w` |
  | `an_open_menu_narrows_at_once` | With `ctrl-k a b` and `ctrl-k c` bound: `ctrl-k`, pause, `a` gives `["ctrl-k a b"]` with no second pause |
  | `pending_keys_that_are_text_do_not_wait` | `j k` bound while typing: `i j` wants no wait. In the prompt with `j k` bound there: the same |
  | `a_key_that_types_nothing_waits_while_typing` | A mapping with no modes, `typed = "into_the_text"` and `ctrl-k ctrl-s`: `ctrl-k`, pause gives `["ctrl-k ctrl-s"]` |
  | `a_wait_for_earlier_keys_is_dropped` | Take the wait of `g`, press `escape g`, give the old wait: `None`. Give the new one: the menu |
  | `the_menu_gives_way_to_the_full_list` | `space`, pause, `?`: a list with `w`. Then `space ?`: `None` |

- [ ] **2. See them fail to compile**, for want of `KeysHaveWaited`.
- [ ] **3. Write it**, in this order: `Waited` and `KeysWait`, then `KeyState`, then the input, then the list.
- [ ] **4. See all pass**, then commit: `A menu of keys once a sequence has waited`.

## Task 3: the timer, in the window

**Files**
- Change: `window/src/messages.rs`, `window/src/document_window.rs`
- Test: `window/tests/window.rs`, `window/tests/link.rs`

**The decisions**

- `const KEYS_WAIT: Duration = Duration::from_millis(250);` in `messages.rs`, beside `A_MOMENT`.
- `DocumentWindow` gets `keys_wait: Option<(KeysWait, Task<()>)>`. `give` calls `follow_the_keys` at its end, after
  `begin_a_moment`. When `wait_wanted()` is the wait held, nothing happens. Otherwise the held task is dropped,
  which stops its timer, and one is begun for the new wait, if any.
- The task ends as the one of `begin_a_moment` does: through `change(…)`, then `give`, `ask_what_the_view_asks`
  and `cx.notify()`.

- [ ] **1. Write the failing tests.** They move the clock with `cx.executor().advance_clock(…)` and then
  `cx.run_until_parked()`, as `a_moment_is_not_begun_again_by_each_push` does.

  | Test | Asserts |
  |---|---|
  | `the_menu_comes_250_ms_after_the_key` (`window.rs`) | `space`: no `keys` in the painted frame after 249 ms, four after 1 ms more |
  | `each_key_begins_the_wait_again` (`window.rs`) | `g`, 200 ms, `escape`, `g`, 200 ms: no menu. 50 ms more: the menu |
  | `a_push_does_not_begin_the_wait_again` (`link.rs`) | `g`, 200 ms, a change of another person arrives, 50 ms: the menu |

- [ ] **2. See them fail.** **3. Write it.** **4. See all pass**, then commit: `The window times the wait for the menu`.

After this task the menu can be used: install the window and try it.

## Task 4: names

**Files**
- Change: `view/src/keys/mapping.rs`, `view/src/keys/read_mapping.rs`, `view/src/keys/key_list.rs`,
  `view/src/frame.rs`, `view/src/keys/vim.toml`, `window/src/painted_rows.rs`, `CONTRIBUTING.md`
- Tests: `view/tests/mapping.rs`, `view/tests/menu.rs`, `window/tests/window.rs`

**The decisions**

- `Binding` and `KeyHint` each get `pub name: Option<String>`. `KeyHint::actions` stays the text of the actions.
- `KeyHint::label(&self) -> &str` is the name, or `actions` where there is none. `aligned` in `painted_rows.rs`
  paints and measures that. The sentence stays in its column.
- In the reader, `binding_of` takes a table apart: `do` goes to `bound_of`, and `name` is read beside it. This holds
  for `click`, `drag` and `wheel` too, as they are read by the same function.

- [ ] **1. Write the failing tests.** In `mapping.rs`:
  - `a_binding_may_have_a_name`: `{ do = "save", name = "save it" }` and `{ do = ["copy", "cancel"], name = "x" }` read
    to their actions and name. The three forms of today read with `name: None`.
  - `a_fault_in_a_named_binding_names_its_line`, with `assert_fault`, each on line 3:

    | Binding | The text has |
    |---|---|
    | `{ name = "x" }` | `do` |
    | `{ do = "save", name = "" }`, and `name = "  "` | `empty` |
    | `{ do = "save", name = "a\nb" }` | `one line` |
    | `{ do = "save", title = "x" }` | `title` |
    | `{ do = false, name = "x" }` | `false` |
    | `{ do = "moov" }` | `no action named moov` |

  In `menu.rs`, `the_menu_has_the_names`: after `space` the labels are `show all keys`, `add a block`,
  `remove this block` and `save`; after `g` it is `move first_line`. In `window.rs`, the painted menu has a row that
  contains `add a block` and none that contains `add_to_document`.
- [ ] **2. See them fail.** **3. Write it.** The `Binding` built by hand in `view/tests/mapping.rs` is now compared
  without its name.
- [ ] **4. Name the four keys** in `vim.toml`, with the texts above.
- [ ] **5. CONTRIBUTING.md** says how to name a key, in a sentence and with one line of code. Put it below the example
  that is there: `the_example_of_contributing_works` reads the first `toml` block.
- [ ] **6. See all pass**, then commit: `A binding may have a short name`.

## Task 5: room for the full list

**Files**
- Change: `view/src/keys/key_list.rs`, `view/src/view/the_view.rs`, `view/src/shown_document.rs`,
  `view/src/scroll.rs`, `view/src/frame.rs`, `window/src/painted_rows.rs`
- Tests: `view/tests/key_list.rs`, `view/tests/menu.rs`, `window/tests/window.rs`

**The decisions**

- `pub const ROWS_LEFT_TO_THE_TEXT: usize = 3;` stands beside `KEY_LIST_ROWS`.
- `Frame` gets `pub key_rows: usize`: how many rows are left free for the list of keys. `Places::of` uses it and no
  longer knows `KEY_LIST_ROWS`, so the limit is worked out in one place.
- Opened by hand, the list has the rows it needs, at most the window's height less 3, and none in a window of 3 or
  fewer. The menu has at most 12, as now. The height comes from `Scroll`, through `ShownDocument`.
- With a list opened by hand, a begun sequence is still the list opened by hand.

- [ ] **1. Write the failing tests**, in a view of 20 rows unless said:

  | Test | Asserts |
  |---|---|
  | `the_full_list_leaves_the_text_3_rows` | `space ?`: `key_rows` is 17 and `rows.len()` is 3 |
  | `in_a_tall_window_every_key_is_shown` | 100 rows: `key_rows` is the length of `keys` |
  | `a_long_menu_has_12_rows` | A mapping with 15 keys after `ctrl-k`: after a pause `key_rows` is 12 |
  | `in_a_small_window_the_text_keeps_3_rows` | 5 rows: `key_rows` is 2. 0 to 3 rows: 0, and `j G ctrl-d` do not panic |

- [ ] **2. See them fail.** **3. Write it.**
- [ ] **4. Mend the tests that count 12 rows.** In `key_list.rs` those from
  `the_open_list_takes_its_rows_from_the_text` to `in_a_small_window_the_list_may_take_every_row`, and in
  `window.rs` the five of the key list. With 20 rows the text now has 3 and not 8. The last one in `key_list.rs` is
  replaced by the last test above. Work each number out from the rule before you run the test.
- [ ] **5. See all pass**, then commit: `The full list of keys takes the rows it needs`.

## Task 6: the documents and the hand run

- [ ] **1. `docs/architecture.md`:** the input `KeysHaveWaited`, that the view numbers a wait and the window times it,
  the name of a binding, and the rows of the list. No rule of `CLAUDE.md` changes, so nor do `scry.toml` and
  `rules.toml`.
- [ ] **2. `docs/reports/2026-12-29-space-menu.md`** with a hand run, a row for each line of the table in section 2 of
  the design, and one with `j k` in a person's own mapping file.
- [ ] **3. Install both programs from the branch, do the hand run, and write down what was seen.**
- [ ] **4. Commit, and open the pull request** (`Closes #32`).
