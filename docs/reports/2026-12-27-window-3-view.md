# Window, part 3, the window's half: report, 2026-12-27

You can now type in the window. This says what the maintainer must decide first, what was built, what
became of the plan's twelve calls, what differs from the plan and the design, the known limits, what is
left for part 4, and the hand run. The design is
[part 3's](../superpowers/specs/2026-12-26-window-3-edits-design.md), the plan is
[here](../superpowers/plans/2026-12-26-window-3-view.md), and the core's half has
[a report of its own](2026-12-26-window-3-core.md).

**Nobody has typed in the real window yet.** The program was started and stayed up, and a hidden window
typed into itself for the measurement. All else is known from tests. GPUI's test platform draws nothing
and has no keyboard and no input method.

## To decide first

1. **Merge before or after the hand run?** It is at the end of this report. The hand runs of part 2 and of
   part 3's core half are not written down either. *Recommended:* do this one first; it takes in what part
   2 left open about keys and the clipboard.
2. **The measurement of a visible window** has to be run with the display awake, for about two minutes. The
   command is in [the measurement](../measurements/2026-12-27-window-typing.md). Until then nobody knows how
   long a person waits for a letter, and that budget is not set.
3. **Pasted text takes the line ends of the line it is pasted at.** So a text with `\r\n` does not bring a
   second kind of line end into a file. The price: a paste is not byte for byte what was copied. *Cost to
   overrule:* small, one step in `pasting.rs`.
4. **`d w`, then `2 .`, then `.` deletes one word at the last `.`.** Neovim keeps the 2. *Cost to overrule:*
   small, the record takes the count.
5. **`j k` has no time limit, and the `j` is shown while it waits.** Decided by the maintainer: a `j` you type
   is drawn at the cursor at once, underlined, and the next key says whether it is text. Before, it was not
   seen until then, which looked like a lost key. Neovim makes it text after a second, which is what its
   `timeoutlen` is unless you set it. *Cost of a limit, if one is wanted later:* the view would need a moment
   of its own for it, as it has for the unsaved mark.
6. **A key in a very long file takes 9 ms of work** (5,839 lines), and 4 ms in 1,238 lines. Is that good enough
   for now? The likely cause is that a block's colours are worked out again for each letter. This was not looked
   into.

## What was built

| Part | Built |
|---|---|
| Typing | `i a I A o O`, `escape`, `enter`, `tab`, `backspace`. What a mode types is a setting of a layer, `typed`. |
| Changing | `d` and `c` with the motions and the objects, `x`, `D`, `C`, `p`, `P`; the register and the clipboard (`"+`), both ways. |
| Undo, redo, repeat, save | `u`, `ctrl-r`, `.` with counts, `:w`. One change is one undo, over all it did. |
| The changes of others | Shown as they are made. Cursor and selections stay on their text. The header says what is not saved. |
| The connection | The window stays open when the core ends, says so, and connects again. An edit in flight is never sent twice. |
| The system's text input | Accents by dead keys, input methods with an open composition, caps lock. |
| The core | A second `undo` goes past a refused one. After a panic in its event thread it catches up and closes the watching connections. A window can end its connection. |

The text on the screen is the core's, always. A key asks for the edit and the letter shows once the core has
made it. While it is awaited, further keys wait in line. Two things are drawn at the cursor, underlined,
before the core has them: an open composition, and the letters of a sequence that has begun, such as the `j`
of `j k`.

**Tests:** 1,739 pass and none fail, on macOS (1,309 before this part). Linux and Windows were not run; CI
will show them. **Neovim:** 993 recorded cases, 36 of them marked as meant to differ (339 and 5 before this
half).

**The work of a key**, in a hidden window, p50 / p90 / p99, the worst of three runs for each:

| File | Alone | With an agent, ten changes a second |
|---|---|---|
| `fixed_clock.rs`, 38 lines | 0.94 / 1.13 / 1.71 ms | 0.94 / 1.16 / 2.54 ms |
| `kept.rs`, 1,238 lines | 4.19 / 4.84 / 5.31 ms | 4.24 / 4.71 / 8.59 ms |
| `cases.toml`, 5,839 lines | 9.23 / 9.73 / 10.25 ms | 9.07 / 15.88 / 23.40 ms |

This is work only. It leaves out the wait for the display's next frame, so it is not what a person waits.

## The plan's twelve calls

| Call | Now |
|---|---|
| 1. A second `u` goes past a group that cannot be undone | Stands. The maintainer agreed before it was built. |
| 2. A gap in the numbers is closed by reading the document again | Stands. A change with the right number but another version is also read again. |
| 3. `c w` ends at the end of the run | Stands. On blanks it takes the blanks alone, as Neovim does. |
| 4. `escape` moves left first, then leaves typing | Stands. |
| 5. Rows that begin typing set the mode first | Stands. |
| 6. An operator is recorded for `.` when it acts | Stands. |
| 7. The indent that `c c` leaves is one nobody typed | Stands: left alone, it goes again. |
| 8. An empty block shows one empty line | Stands. |
| 9. A last line made without a line end gets one | Stands, and wider: also when an edit empties a last line that has none. |
| 10. `tab` puts in a tab | Stands. |
| 11. With the connection gone, moving works and editing says so | Stands. The status also asks to look at the last thing typed, until the document has come again and a key is pressed. |
| 12. `P` over a selection does as `p` | Stands. |

## What differs from the plan and the design

Points 3 and 4 of the first list belong here too. Each can be overruled. *If wrong* says what a person would
notice.

**Typing**

1. **Letters of a sequence that comes to nothing are typed.** With `j k` bound, `j a` gives `ja`. A sequence
   with a key in it that types nothing, such as `j ctrl-w x`, is dropped whole. *If wrong:* a lost `j`.
2. **A click, a drag or a composition in the middle of a sequence** types the letters so far first. *If wrong:*
   a letter shows where one meant to give up.
3. **Every key that would only type goes to the system's input method.** The plan sent it dead keys only, but
   GPUI does not tell which keys are dead. *If wrong:* a letter is lost or typed twice; the hand run looks for it.
4. **While something waits for the core, only accents in a short list go to the system.** *If wrong:* an accent
   that is not in the list, typed while the core is slow, comes out as a plain character.
5. **A composition is held while something waits, and judged once nothing does.** It is then given up where
   typed text goes nowhere. *If wrong:* one shows for a moment in a mode where nothing is typed.
6. **The window lets the system compose also while something waits,** so that a dead key right after `o` goes
   into the new line. *If wrong:* an accent begun where nothing is typed shows, and is dropped.
7. **Text that is typed or composed takes the line ends of the line it goes into,** as pasted text does, and
   `.` does it anew in its place. *If wrong:* a line end other than the one that was given.
8. **An indent the editor gave goes out again when nobody typed after it.** If the core refuses that, nothing
   is said. A backspace inside it leaves the rest given. *If wrong:* a line of blanks stays, or goes.

**Deleting and pasting**

9. **The cursor stays in its block after `d d` on the block's last line.** *If wrong:* one more `j` to press.
10. **A line end is put in when a last line is emptied, and none when a `delete` takes the block's last one.**
    *If wrong:* a file ends with one line end too many or too few; `git diff` shows it.
11. **`d d` on a last line with no line end takes the one before it only where the line above has text.** *If
    wrong:* an empty line stays that should have gone.
12. **`d d` in a file with no text leaves the register alone, and `p` over a selection with an empty register
    does nothing.** *If wrong:* one undo.
13. **One paste is at most 2 MiB**, and a larger one is refused with a notice. *If wrong:* a constant.
14. **A paste over a selection fills the register once the edit is made.** `"+p` over one leaves the clipboard
    alone. *If wrong:* the wrong text at the next `p`.
15. **`I` on a line of blanks goes to its end.** *If wrong:* the letter is some columns off.

**Undo and repeat**

16. **The cursor after an undo goes to where the text changed**, also when another window typed it. *If
    wrong:* the view jumps.
17. **A register typed before `.` takes the place of the recorded one.** *If wrong:* a text in another register.

**Saving and the connection**

18. **The unsaved mark can be 250 ms late.** After some changes only the core knows whether the text is the
    saved one, so the document is read again a moment later. After an agent's change it is not. *If wrong:* a
    late mark, or one that stays when an agent writes the saved text back.
19. **A change that came from the disk has nothing read again,** as its text is the saved one. *If wrong:* a
    file that is not saved has no mark, should the core ever say `disk` of other text.
20. **A save that leaves a file unsaved ends its row**, so a key bound to `["save", "quit"]` does not close
    the window then. A refusal whose text names the file is shown alone, and any other after the file's name.
    *If wrong:* a window that stays open.
21. **Requests are written on a thread of their own,** so that a core that does not read holds up no key. One
    that cannot be written ends the connection. *If wrong:* a connection made again without need.
22. **The window waits 4 ms at most for a reply, and takes in messages for 4 ms at a time.** *If wrong:* a
    letter one frame late, or an agent's changes a little behind.
23. **A core that gives no document within 5 seconds is tried again.** *If wrong:* one that always needs
    longer is tried for ever.
24. **After a panic in its event thread the core skips a file that it cannot read.** *If wrong:* a block that
    keeps its old text.

**In the code:** the file `view.rs` became the folder `view/src/view/`, and the window's tests are in four
files. Which file an event asks to settle is said by the core's `Event`. The wait for the clipboard has a
field of its own, as no reply of the core is awaited then.

## Where the keys differ from Neovim

The 36 marked cases, by cause. Each has its reason beside it in `view/tests/neovim/cases.toml`.

| Cause | Cases |
|---|---|
| After an undo or a redo the cursor is where the text came back or was put in; Neovim goes to where it was before the change | 8 |
| A count before `i`, `A` and the like is dropped: `3 i x` types one `x` | 6 |
| `P` over a selection fills the register | 3 |
| A bracket inside a string is left out, so the pair is found where Neovim finds none | 3 |
| An operator that finds no text leaves the register alone | 2 |
| A paste that ends in a line end, at the end of the text, gives no extra empty line | 2 |
| A change of a selection is not recorded for `.` | 2 |
| Part 2's: the column in a tab, wide characters, a word of two scripts, `v i w` after a motion | 4 |
| One each: a change that did nothing is forgotten; an empty register pasted over a selection does nothing; the column kept after `p` over the last line; `.` leaves the record's count alone; Neovim multiplies a count by itself where a register is typed too; a backspace in a given indent | 6 |

Known, with no case: a backspace in an indent takes one blank. An indent of tabs and spaces is copied as it is.
`a w` over several empty lines, a count larger than the words there are (`d 2 b`), and `v $ d` on a file's
very last line differ too.

## Known limits

**Typing**

- **`j k` does not work while an input method composes** (Japanese, Chinese, Korean, Tamil and others): the
  letters go to the method, not to the mapping.
- **Vietnamese (Telex, VNI, VIQR) was not tried.** It changes letters already typed, and the window takes no
  replacement anywhere but at the cursor. The menu of accents and the system's corrections are left out for
  the same reason.
- **A dead key given up without a letter stays pending in the system,** and joins the next letter there.
- **Characters typed with Option cannot be bound.** On a German keyboard `d i {` cannot be typed.
- **A `j` that waits is shown and not typed yet.** With `j k` bound it is underlined at the cursor, over the
  letter that stands there, until the next key. The core does not have it: another window does not show it,
  and a `j` typed last is lost when the window closes before the next key. While the connection is gone it is
  not shown, as nothing can be typed then; it is there again once the document has come.
- **A letter typed at the instant the window closes may be lost.**
- **`["open_line below", "save"]` in one row saves the blanks of the given indent.**
- **`d d p` in a file of one line leaves the file with no last line end:** `a\n` becomes `\na`, where Neovim has
  `\na\n`. `git diff` shows it.
- **A block of a part of a file that has lost its last line end is taken for the end of the file.** To empty
  that line puts in a line end too many, and `d d` joins what follows to the line above.
- **One selection only,** and a long composition runs past the window's edge.

**With others**

- **Two windows on one document share the undo.** `u` takes back the newest typed change, whoever typed it. A key
  in the other window also ends the change being typed.
- **A cursor can be off by the length of what an agent changed above it,** where the document has to be read
  again before an edit's reply can be used, and the change came in that moment. Keys and clicks in line then
  land there. It is rare.
- **There is no file watcher.** A `git checkout` or a `cargo fmt` shows only when a command next looks at that
  file.
- **An agent cannot mend or delete a file that was typed broken and saved.** A person has to.
- **A `discard` from another window can leave a wrong unsaved mark** until the document is read again.
- **A block of a part of a file can stay behind with its old text.** That is part 4's `blocks_changed`.

**In long files**

- **One message can hold the window for longer than 4 ms.** With an agent in the file of 5,839 lines the slowest
  key took 28 ms.
- **In a fourth run a few single keys took up to 18 ms.** Nothing says why.

## Left for part 4, and for later

- **Part 4:** a document of blocks from several files, the list to add them, taking a block out, a store for
  documents, lost blocks, and selections over more than one block.
- **Later:** an agent that can mend a broken file; a file watcher; the look at the disk taken off the path of
  a key; colours that are not worked out again for each letter.

## What `spellbook check` cannot check of the new rules

That the view shows only the core's text, that one request is in flight at a time, that an edit is never sent
again, and that the window's thread waits for 4 ms at most. They are a rule for scry
(`only-the-core-s-text-is-shown`) and a gap in `rules.toml`. The guide's example of a person's own mapping is
read and played by a test.

## Hand run

**It needs this branch's core installed and serving.** The window and an older core do not understand each
other. In the repository's folder:

```sh
sorcerer-ide stop              # save or discard first what is unsaved
cargo install --path .
cargo install --path window
sorcerer-ide serve             # stays in this terminal
```

In a second terminal: `sorcerer-ide-window src/platform/adapters/fixed_clock.rs`. Nothing below is to be kept:
`sorcerer-ide discard src/platform/adapters/fixed_clock.rs` takes back what is unsaved, and git what was saved.

**The design's list**

| | Do | Expect | Seen |
|---|---|---|---|
| 1 | `36G`, `A`, `(`, `)`, `escape` | The line reads `self.time()` | |
| 2 | `u`, `ctrl-r`, `u` | Both characters go, come back, go | |
| 3 | On a word: `c w`, `now`, `escape`, `u`, `ctrl-r`, `j`, `.` | Changed, back, changed; then the word below too | |
| 4 | `d d`, `p`, `u`, `u` | The line is one lower, then all is as before | |
| 5 | `d y` | Nothing is deleted | |
| 6 | `"+yiw` on a word, `"+p`; then copy text in another program and `"+p` | Both texts come in | |
| 7 | `i`, then an accent by a dead key: Option-e, `e` | One `é`, never the accent alone | |
| 8 | `:w`, `enter` | The header loses its unsaved mark; `git diff` shows the change | |
| 9 | Have an agent change the function `now` while you watch | It shows at once; the cursor stays on its text | |

**`j k`**, with the example from [CONTRIBUTING.md](../../CONTRIBUTING.md) as your own mapping. Start the window
again after writing it.

| | Do | Expect | Seen |
|---|---|---|---|
| 10 | `i`, some letters, `j k` fast | Typing ends, no `j` is left | |
| 11 | The same, slowly | The `j` shows at once, underlined, with the cursor behind it; the `k` takes it away and typing ends | |
| 12 | `j`, then another letter | Both are typed | |

**The keyboard and input methods**

| | Do | Expect | Seen |
|---|---|---|---|
| 13 | Caps lock on: letters after `i`; after `:`; `g` when not typing; letters with Shift | Capitals typed; `G` goes to the last line; Shift as in other programs | |
| 14 | Option-e, then each of: `escape`, an arrow, `backspace`, Cmd-Tab and back | No accent is left behind in the text | |
| 15 | Option-f; on a German keyboard `[ ] { } @` and the bar with Option, and `^` then `e` | The characters, and `ê` | |
| 16 | Hold `e` while typing | It repeats; no menu of accents | |
| 17 | Japanese and Chinese, in the text and after `:` | The composition is underlined, the word list is at the cursor, the choice goes in once | |
| 18 | Vietnamese Telex | Not known: write down what happens | |
| 19 | Option-e, then an agent deletes the text you are in, then type | No accent joins the next letter | |

**The connection**

| | Do | Expect | Seen |
|---|---|---|---|
| 20 | Type, end the core while typing, serve again | The status says so and asks to look at the last thing typed; then it works again | |
| 21 | Close with the red button: with the core serving, with it ended, and while the window tries again | It closes at once, and the program ends | |
| 22 | An agent makes many changes in a long file while you type and scroll | No letter is lost and the window does not stick | |
| 23 | Paste 100 KB | It comes in, and the window goes on | |
| 24 | The same with the core held (`kill -STOP` and its process number), and `kill -CONT` after a minute | The window goes on painting and scrolling; it connects again | |

**Last,** [the measurement](../measurements/2026-12-27-window-typing.md) with the display awake: leave its
windows in front and touch nothing.
