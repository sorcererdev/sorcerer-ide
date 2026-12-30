# Find and open anything: design

Issues #37 to #39. Status: approved on 2026-12-29. It comes after "Comfortable to edit in" and rests on its list
of definitions (section 4 there).

## What it is for

A person knows part of a name, or a word in the code, and wants to be there. Today they must know the file,
and an empty window says nothing. After this milestone every place in the repository is one key and a few
letters away, and a first start explains itself.

Not in it: text search in the whole repository (`space s p`, which came later with #49), regular expressions, search as
a motion (`d/word`), search backward (`?`), and finding who uses a definition.

## 1. Finding definitions and files (#37)

### What is seen

`space a` finds definitions and `space f` opens a file. The list is the one there is now, with the letters that
matched marked:

```
> now clock
  FixedClock::now     fn    src/platform/adapters/fixed_clock.rs
  SystemClock::now    fn    src/platform/adapters/system_clock.rs
  Clock::now          fn    src/platform/ports/clock.rs
```

- `enter` puts the choice right below the block with the cursor, and the cursor goes to it. In an empty
  document it is the first block.
- If its text is already in the document, no block is added and the cursor goes there.
- If it holds text that is already in the document, as a whole file does when one of its functions is shown,
  it takes the place of those blocks: it stands where the first of them stood. Those blocks go away, as #36 has
  it: they follow their file, and an older undo still finds its text. Only a text that a block shows in part is
  refused.
- The list of a file and then its nodes, which `space a` opens now, has no key any more. `:` still runs it, as
  only it can add a node that is no definition, such as one field. It adds below the block with the cursor by the
  same rules, so each of its rows can be chosen, also one marked `(in the document)`.

### What matches

What is typed is cut into words at blanks, and a row has to match each of them. A row has a short name and a long
one: `now` and `FixedClock::now`, or `clock.rs` and the whole path. The first word is looked for in both, and the
better counts. The other words only have to be there: in the name or the path for a definition, in the path for a
file. Best first:

1. the whole name;
2. the start of the name;
3. the starts of its words: `fc` finds `fixed_clock` and `FixedClock`;
4. the letters as one stretch;
5. the letters in order, apart.

Of two that are as good, the one found in the shorter text comes first, and then the order of the paths. So
`FixedClock` comes before `FixedClock::at`. Small letters match any case, and a capital matches only itself.

### Where it lives

A new feature of the core, `definitions`, above `workspace` and below `protocol`:

- **What it holds:** for each file of the repository its definitions (name, the name around it, kind, lines and
  node) and the mark by which it was read: the time and size of the file on the disk, or the version and the length when
  the core holds the file. Held files give their text with unsaved edits.
- **When it reads:** once in the background, on a thread of its own, when the core begins to serve. After that it
  reads again when a window has the core look at the disk: when it gets the focus, when a list opens, and after an
  add that was refused. A reading lists the files and reads those whose mark is another. No answer waits for it.
  The watcher has no part in it. The files are read on several threads at once, and the list's lock is never held
  while a file is read.
- **How it reads:** through a new query of `workspace`, which parses one file and does not keep it open.
- **While it still reads:** until the first reading has ended the answer is marked as not complete, and the list
  says `reading the repository`. The paths are there first, and then the definitions. The core pushes a line when
  either is another than before, and a list that is open asks again.
- A file that does not parse is found as a file, and keeps the definitions that it was last read with: none where it
  never parsed. A file over 2 MB has none, and is never parsed for them.

The core does the matching, for definitions and for files, and gives the best 50 with the letters that matched.
A repository may have a few hundred thousand definitions, and sending them all to the window would take longer
than a key may.

Each letter changes the line at once, and the rows follow. The rows say which line they are of. While that is not the
line as it is, the view asks for that line as soon as nothing else is awaited, and `enter`, `ctrl-n` and `ctrl-p` wait.
So the lines between are never sent, and `now` and a fast `enter` never take a row that was found for `no`. After a push
or a refused add the rows are asked for again, and no key waits for that.

What is shown as chosen is what `enter` takes, at once, with the file and the node that the row carries. If that changed
since, the core refuses it, and the list says so.

The first row is chosen once all rows are there. No row is chosen, and none is shown as chosen, where there is none, while
the repository is still read, and where the chosen row went. Then `ctrl-n` or `ctrl-p` chooses one, or other rows that
come do. A row that is chosen stays chosen while it is there. `enter` with no row chosen adds nothing, and the
list and its line stay. What was typed behind it was for the block and is let go, so that it is no command in the code.
A search that is refused is said in the list, which stays too, and its line has no rows. It is not asked for again before
the line or the repository is another.

**The target:** under 50 ms from a letter to its rows, with 10,000 files and 200,000 definitions, on the
machine the other measurements were made on. The measurement makes its own repository, and its report goes in
`docs/measurements/`. It also gives the time of the first reading and the memory held.

### Messages

- `Find { what: definitions | files, typed }` gives the rows and whether they are complete. It names no document, as
  no answer rests on one.
- `AddBlock` gets the place `below` a block. It names a definition by its node, and a whole file by its path alone:
  that is the file as it is now, so it is never out of date. It answers with the block that shows the text, also when
  it was there before, and with where in it the text begins. An add that is refused, for whatever reason, leaves the
  list open with its line, says why, and the rows are asked for again.

### Approaches

| | For | Against |
|---|---|---|
| **A list in the core's memory (chosen)** | Fast, and knows unsaved edits | Some memory; must be kept fresh |
| Read all files at each search | Always right | Seconds in a large repository |
| Send all to the window and match there | One request | Megabytes at each opening |
| A list on the disk | A fast first start | One more store to keep right; the first reading may be fast enough |

## 2. Finding text in the document (#38)

### `/`

- `/` opens the prompt. While it is typed, every match in the document is marked and the cursor shows the first
  one after where it was. `enter` stays there. `escape` goes back to where the cursor was, with the window
  scrolled as it was.
- `n` and `N` go to the next and the one before, with a count too, and go round at the ends. In a visual mode they
  extend the selection. The status row says `3 of 17`, or `no match`.
- The marks stay until `escape` in normal mode, and follow the edits. After that `n` still finds the same
  text and marks it again.
- An empty line with `enter` searches for the last text again.
- It is plain text, in one line, as it is drawn: hidden indentation does not match. Small letters match any case;
  with a capital in it, case counts.
- The theme gets two colors, one for the matches and one for the match with the cursor. A selection is drawn
  over them.

### `space s s`

It lists the lines of the document that match, in the order of the document, each with its file and line number:

```
lines: self time
  fixed_clock.rs  36    self.time
  fixed_clock.rs  42    self.time = time;
```

A line has to have every word that is typed. With nothing typed all lines are there. `enter` goes to the
line, and `escape` changes nothing. The order is that of the document and not the best first, so that the rows
stay where the eye expects them.

Both are done in the view, over the text it has. A block that shows no text has no matches. The matches of a block
are found once for each text of it, so a frame costs no search.

## 3. The first screen and new files (#39)

### The welcome screen

```
            .        *
       *         .          .
            /\
     .     /  \      *
          /____\          .
         ( o  o )
              the page is blank. begin a spell:

              space a    find a definition
              space f    open a file
              space n    make a new file
              space ?    all keys
```

- It shows when the document has been read and has no blocks, in the middle of the window. It goes as soon as
  there is a block, and comes back when the last one is taken out. The prompt and the lists open over it.
- The keys are read from the mapping in force, so they are right with a person's own mapping. An action with no
  key is shown with `:` and its name.
- A few stars change slowly, one step in about 700 ms. The step is an input to the view, as a key is, so the
  view needs no clock and its tests no waiting. The window sends steps only while the screen shows and the
  window is in front; at any other time nothing is painted again.
- In a window too small for the drawing only the greeting and the keys are shown.

### A new file

`space n` opens the prompt with `new file: ` and the folder of the block with the cursor, or nothing in an
empty document. `enter` makes the file, empty, and adds it below the block with the cursor. The cursor is in it, in
normal mode.

- It reaches the disk with `space w`, which makes missing folders.
- If the file is there already, it is opened, as `space f` does.
- A path that the core refuses, such as one outside the repository, is explained in the row above the line, as for a
  task, and the line stays to be mended.
- `space x` on a new file that was never saved sets its block aside, and `u` brings it back. `space w` still
  writes the file.

It uses `CreateFile` and `AddBlock` as they are.

## Tests

The core's tests cover the ranking, one case for each rule above, the refresh (a file changed, made, renamed,
deleted, and one held with unsaved edits) and adding: below a block, already shown, and in place of its parts.
The view's cover late answers, the search from its first letter to `escape`, `n` over the ends of the document, and
the welcome screen with another mapping. One test makes a file, types in it and saves it, from the window's link to
the in-memory disk.

Each issue is planned, built, reviewed and merged on its own, in the order above, with the documents that it
changes.
