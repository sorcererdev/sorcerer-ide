# Contributing

Thank you for helping. The project is early: the layout and its rules are in place, and the
features are being built one small step at a time (see the README). Before a large change, open
an issue so we can agree on the shape first.

## Sign off your commits

Every commit is signed off (`git commit -s`). The sign-off certifies the
[Developer Certificate of Origin](https://developercertificate.org/): that you wrote the change,
or have the right to submit it under the project's license (Apache-2.0).

## Setting up

- **Rust.** `rust-toolchain.toml` asks for the `stable` channel with `rustfmt` and `clippy`. The
  repository is a Cargo workspace of three crates, all on edition 2024. The core (the root crate)
  needs Rust 1.90 or newer, since its dependency `tree-sitter` 0.27 asks for it. The view
  (`view/`) and the window (`window/`) declare Rust 1.100; each `Cargo.toml` says so with
  `rust-version`. On a system that is not macOS the window is not built as a window: its program
  says it runs on macOS only and ends.
- **spellbook**, one of the [Sorcerer](https://github.com/sorcererdev/sorcerer) tools. The
  repository keeps its architecture rules, its generators and its module lists in
  `.sorcerer/spellbook/`, and spellbook checks and applies them. Install it with
  `cargo install sorcerer-spellbook`, or with the installer from a Sorcerer release (CI uses
  the shell installer of a pinned release; see `.github/workflows/ci.yml`).

## Working with an agent

In this repository Claude Code cannot write a file with its own Edit and Write: the committed
`.claude/settings.json` denies them. It changes files through the core's tools, which
`.mcp.json` starts as `sorcerer-ide tools`. They find code in the whole repository, read and change
Rust, TOML, Markdown, JSON and YAML files, make, delete and rename files, and save. A file of another
kind (a `.txt`, a `LICENSE`) is one node, replaced whole. Three of the fifteen are for your window and change
no file: `blocks` lists the code that it shows, `add_blocks` shows you more of it and `remove_blocks` takes
blocks out. One `u` takes back what an agent did there. To work with an agent, in this order:

1. Install the program, so that `sorcerer-ide` is on your path: `cargo install --path .`
2. Run the core in this folder, in its own terminal: `sorcerer-ide serve`.
3. Start the agent in the repository's own folder (`claude` there, not in a parent folder or in
   `src/`). A session started anywhere else does not read these settings, and its Edit and Write
   are not denied.
4. Approve the `sorcerer` server when Claude Code asks. Print mode (`claude -p`) starts it without
   asking. It only talks to the core you started. Claude Code then asks before each of the fifteen
   tools until a person allows `mcp__sorcerer__*` in their own settings (for instance in
   `.claude/settings.local.json`, which Git does not track). A background subagent may have
   nobody to ask.
5. When you are done, `sorcerer-ide stop`. Save or discard what is unsaved first
   (`sorcerer-ide save`, or `sorcerer-ide discard <file>`; `sorcerer-ide stop --discard` drops
   everything).

With no core serving, the agent has no way to change a file, and says so. Stopping or restarting
the core ends the link of every connected agent ("the core closed the connection"): reconnect the
tools (`/mcp` in Claude Code) or start the session again. Install again
(`cargo install --path .`) after you pull a change to the core, and run `sorcerer-ide stop` before
you serve again: a core that is running keeps the old code.

The tools change the folder the session was started in. An agent working in a Git worktree must
not use them from a session of the main folder, or it changes the main folder: a worktree needs a
core and a session of its own. (Worked out from the code, not tried.)

A core that serves keeps the history of its repository for good, in a folder of your own outside the repository. Give a
core that you start only to try something out another folder, by its full path, or its trials are in your history:

    SORCERER_HISTORIES="$(mktemp -d)" sorcerer-ide serve

The tests and the benchmarks do that themselves: they start the program only through `tests/support/the_program.rs`, and a
test fails when a file goes past it.

The history is Leyline's record, a Git dependency at a fixed commit. To work on both at once, name your own copy of Leyline
in a `[patch]` of `.cargo/config.toml`, keep that file out of Git (in `.git/info/exclude`), and do not commit the
`Cargo.lock` that comes of it.

Leave Claude Code's sandbox off here. Its documents say that with the sandbox on, an Edit rule
also binds shell commands, so `cargo fmt` and `spellbook sync` could not write either. (Not tried
here.)

The rule only stops Claude Code's own file tools. A shell can still write a file, and the agent is
told in [CLAUDE.md](CLAUDE.md) to use it only for `cargo fmt` and the generators.

To switch the rule off for a while, for instance when the core itself is broken, change
`.claude/settings.json` in your own copy to `{}` and start the agent again. Put it back with
`git checkout -- .claude/settings.json` and never commit the change. A rule in
`.claude/settings.local.json` cannot do this: a deny rule wins over an allow in any settings file.

## Deleting a history

A core that serves keeps the text of each saved file, and of each change that an agent made, for good. `space h` shows it,
and there is no command to delete it yet. All histories are in one folder of your own:

- macOS: `~/Library/Application Support/leyline/records`
- Linux: `$XDG_DATA_HOME/leyline/records`, or `~/.local/share/leyline/records` where that is not set
- Windows: `%LOCALAPPDATA%\leyline\records`
- or the folder that `SORCERER_HISTORIES` named for the core

The history of one repository is the folder `<id>/` in it: `record.db` has the texts, and `project.json` names the paths
of the repository's working folders. All worktrees of a repository share one history. To delete it, in the repository:

1. Stop the core (`sorcerer-ide stop`), and that of each other worktree. A core that still serves writes the last text of
   a file into a new history with the next change.
2. Look the id up. It is the first word of a line in the Git folder:
   `cat "$(git rev-parse --git-common-dir)/leyline/record"`. No line is ever taken out, so there may be ids whose folder is
   gone. `project.json` says whether a folder is that of this repository.
3. Remove that one folder, on macOS with `rm -r ~/Library/Application\ Support/leyline/records/<id>`. Leave the others
   beside it: they are the histories of your other projects.

The next change after that begins a new history, with the text that the file has then.

## The checks

CI runs these on Linux, macOS and Windows:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo bench -p sorcerer-ide        # the time budgets of the kernel, of a key, of a search, of folders, of the history and of the notes (CI only reports them)
cargo bench -p sorcerer-ide-view   # those of breaking long lines into rows and of the tree of files (the same)
```

and these on Linux:

```sh
spellbook check          # the architecture rules (.sorcerer/spellbook/rules.toml)
spellbook sync --check   # the module lists in mod.rs and lib.rs are up to date
```

Run them all before you open a pull request.

## Running the window

The window shows pieces of the repository's files, in color, with a cursor, selections, the keys of the
Vim mapping and the wheel. It moves, copies and changes text, undoes and saves, and adds and removes blocks. It
runs on macOS only, and it needs a core serving. In the repository:

```sh
cargo install --path .         # the core: sorcerer-ide
cargo install --path window    # the window: sorcerer-ide-window
sorcerer-ide serve             # in one terminal
sorcerer-ide-window src/platform/adapters/fixed_clock.rs   # in a second terminal
```

The window is titled with the repository's name. The file is optional. A file you name is put at the top of the
document `main`; if a block of it is there already, nothing is added and the cursor goes to the first such
block. With no file the window shows `main` as it is, and `space a`, `space f` and `space n` add to it. While `main` has
no block its pane shows a start page with these keys, as your own mapping has them, and the pane of your notes has one too.
With no core serving it says
so and opens nothing; it never starts one. A file the core refuses (one that is not there, say) still opens the
window, and the refusal is in its status row. `sorcerer-ide document` prints the same document in the terminal,
`sorcerer-ide review` lists what agents changed and nobody has reviewed yet, and `sorcerer-ide history src/a.rs:36` lists
the versions of the definition on that line.


Each block has a header, a band over the whole width, and a gap below it. The band of the block with the cursor is
stronger. The first row of the window is always the header of the block whose text is below it. A block is drawn
from the left edge: the blanks that all its lines shared are in the file and are not shown. Columns count from
that edge, copied text goes without those blanks, and pasted or typed text gets those of the block it goes into.

What you type goes to the core, and the window shows the text once the core has it. Changes that others
make, an agent say, are shown as they are made. So is a change that reaches the disk by another way, such
as `git checkout` or `cargo fmt`: the core watches the folder, and any change in it, but for one under
`target/`, has the core look at its open files. A file with
unsaved edits keeps them, and is not saved over what is on the disk. When the core ends, the window stays
open, says that it is not answering, and connects again once a core serves; look then at the last thing you
typed, as it may not have arrived. Nothing is on the disk until you save (`:w`), so a core that dies loses the
edits that were not saved. The window then says in which file they were.

Copy and paste go through the system's clipboard. What `y`, `d`, `c` and `x` take is on it for every other
program, and `p` pastes what is on it, whoever copied it. `P` over a selection does not copy what it replaces, so
one text can be pasted over several. `cmd-c` copies the selection, or the whole line with nothing selected, and
`cmd-x` takes it out too. `cmd-v` puts the text in at the cursor, or in place of the selection, as if you had
typed it. All three work while you type. `cmd-v` in the prompt puts in the first line of the text, and all its lines as
one where you type a task for an agent.

A new line begins as deep as the line above it, and one level deeper after an opening bracket (in YAML also after a
`:`). A closing bracket typed first on a line gives the line the depth of the one that opened it. While you type,
`tab` goes to the next level, and `backspace` among the blanks at a line's start goes back one. `>` and `<` move whole
lines by a level: `>>`, `3>>`, `>j`, or a selection, which stays selected. `space > >` and `space < <` do it to the
line. How wide a level is, the window reads off each block.

`/` looks for a text in the whole document as you type it. Every match is marked, and the cursor goes to the first one
at or after it. `enter` stays there, and `escape` goes back to where you were. `n` and `N` go to the next match and to
the one before, around the ends of the document. A text with no capital finds both cases. `escape` takes the marks away
once there is nothing else for it to give up. `space s s` lists the lines of the document. What you type leaves those
that have every word of it, in any order. `ctrl-n` and `ctrl-p` or the arrows choose a line, `enter` goes to it, and
`escape` changes nothing.

A document is a list of blocks, and each is one node of a file, or a whole file. In the window:

- `space e` opens the tree of the files at the left on the code under the cursor, and gives it the keys. `j` and `k` go
  over it, `l` opens a folder, or a file into its definitions, and `h` closes it. `enter` opens or closes a folder or a
  file too. On a definition it puts that in the document, and pressed again takes it out. `cmd-enter` puts a whole file in
  the document, or a definition, and stays in the tree; `o` does the same and takes you there. What you type behind
  `space e` or `l`
  acts on the rows that come. A `●` says that all of a row is in the document, a `◦` that a part is. What Git ignores is
  fainter. What an agent makes, changes, moves or deletes comes into the tree by itself, and what another program did once
  you come back to the window or press `r`. `q`, `escape` or `space e` closes the tree, and what you opened stays open for
  the next time. The status row has the whole path of the row you are on. A click on a row does what `enter` does, and a
  click on the code, or a double click, closes the tree and puts the cursor there. The wheel moves what the pointer is
  over.
- `space a` finds a definition anywhere in the repository by a few of its letters: `n o w` lists `FixedClock::now`. A
  space begins another word, which can also be of the file's path: `now clock`. The best 50 are listed, 10 at a time.
  `ctrl-n` or the down arrow and `ctrl-p` or the up arrow choose a row, and `enter` shows it below the block that the
  cursor is in, with the cursor in it. While the core still reads the repository, which the list says once that takes more
  than 250 ms, no row is chosen until you choose one. A definition that is shown already is gone to. One that holds blocks
  of the document takes their place. `escape`, or `backspace` on an empty line, closes the list.
- `space f` opens a file in the same way, by a few letters of its path. Files that Git ignores, such as `.env`, are listed
  below all others and fainter. Those of an ignored folder with more than 1,000 files and folders in it, such as
  `target/`, are not: type the whole path of one, and it is the first row.
- `space s p` finds a text in all files of the repository, with what is not saved yet. A blank is part of the text, and
  one with no capital finds both cases, as with `/`. Each line that has it is listed with its file, its number and the
  definition it is in, the first 200 of them. `enter` shows that definition, or the whole file where the line is in none,
  with the cursor on the text. `n` and `N` then go on to the other matches in the document.
- `space n` makes a new file. The line begins with the folder of the file that the cursor is in; type the rest of the path
  and press `enter`. The file is shown empty below the block that the cursor is in, with the cursor in it, and is on the
  disk once you save (`space w`), with any missing folders. A file that is there already is opened. A path that cannot be
  used is explained above the line, which stays for you to mend. `escape` before `enter` makes nothing. `space x` takes
  only the block out: `space w` still writes the file.
- `: add_to_document` lists the files, and `enter` on one lists all its nodes, for a piece that is no definition.
- `space x` takes out the block that the cursor is in. Its code stays in the file, and `space w` saves what you typed
  in it.
- `space X` takes all blocks out at once, to begin afresh, and the start page shows. It does not ask: one `u` brings them
  all back, in their order. The files stay as they are, and `space w` saves what you typed in them.
- `space z` shows the whole file in the place of the block that the cursor is in, and of the other blocks of that file.
  `space z` in the whole file brings those blocks back. The cursor stays on its line; where no block has that line, it goes
  to the first of them. What you typed elsewhere in the file is still there, and `space w` saves it. A file that you opened
  whole has nothing to go back to, and neither has any whole file once the core was started again.
- `space d` deletes the definition that the cursor is in from its file: a function, a type, an `impl`, a section of a
  Markdown file, a table of a TOML file. It asks first, `delete fn now from fixed_clock.rs, lines 35-37? y/n`. Only
  `y` deletes. Any other key, or a click, closes the question and does nothing else. The text is not put on the
  clipboard.
- `space t` gives an agent a task: about the selection, or the definition that the cursor is in, or its line where there
  is none. The prompt says which, `task for fn now: `. Type what the agent is to do and press `enter`; `escape` gives
  nothing. A text of several lines that you paste there becomes one line. The core then starts your own `claude` program,
  which has to be installed and logged in, with the tools of the
  core and no others. At most 4 tasks are at work at once, and the status row says how many are. A refusal says why above
  the prompt, and what you typed stays there. The agents end with the core. The program keeps its own record of the
  conversation, as it does for any other.
- `space h` opens the versions of the definition at the cursor, the newest first: when, who, how it came to be, and how many
  lines came and went. In no definition it is the whole file. `j` and `k` go over them, and `tab` shows the whole text of
  one, with `+` before what it brought and `-` before what it took out; `ctrl-d` reads on in it. `tab` on another version
  closes the one before. On the last row `j` asks for older ones. The list stays as it was read until you press `g r`. `q`,
  `escape` or `space h` closes it, and you are where you were. Where there is no history the first row says why. A core that
  was started before you installed this window does not know the question: start it again.
- `enter` on a version puts its text back in the place of the definition and closes the list. Nothing is saved, and one `u`
  takes all of it back. On the version that is in the code now it only closes the list, and the status row says so. Where
  the definition has changed since the list was read nothing comes back, and the first row says so: `g r` reads the list
  again.

The list of what agents changed, and your notes, have keys of their own:

- `space r` opens the list of what agents changed and nobody has reviewed. `j` and `k` go over it, and `tab` shows or
  hides the lines of a change. `a` accepts it. `x` rejects it, which puts the old lines back. On the line that names an
  agent both are for all its changes, and ask first; so does `x` on a new file, which deletes it. `enter` goes to the
  code, `g` reads the list again, `u` takes back a reject and `q` closes the list. The same lines have a bar in the
  margin, and `] c` and `[ c` go to the next ones and to those before.
- The tasks stand first in that list, each with what its agent changed, and say how they go. On such a line `s` stops the
  agent, which can take 4 seconds, and what it changed stays; `tab` shows all that you asked and all that it said; and `a`
  or `x` takes a task out that is over and has no changes left, after `forget task 1? y/n`. The core keeps the last 20
  tasks, until it ends. `space t`, `space a`, `space f`, `space n`, `space s s`, `space s p`, `/` and `:` close the list
  and then do what they always do.
- `space k` keeps what an agent changed on the line of the cursor, or in the selection, and its bar goes. `space b` takes
  it back, and `u` brings it here again. Each acts on the change that you see marked there and on nothing else. A file that
  an agent made is for the list.
- `space p` shows your notes in the place of the code, and the code again. They are blocks, and each is a small Markdown file in
  `.sorcerer-ide/blocks/` in the repository, that Git ignores and no agent's tool is given. All keys for text work there,
  and they are saved whenever you leave them. What you take out is kept in `.sorcerer-ide/removed/`, and the one file that
  an older version had your notes in as `.sorcerer-ide/notes-before-blocks.md`. `git clean -x` deletes them all.
- The window opens with the code on the left and your notes on the right. `space v` shows one of them alone, and both again.
  `ctrl-h` goes to the code and `ctrl-l` to the notes, also while you type, and `space p` to the other one. A click goes
  there too, and the wheel scrolls what is under the pointer. Going to the notes closes the list of changes or the tree. A
  window of fewer than 82 columns has room for one: it opens with the code, and `space v` says so.
- A pane with nothing in it says what it is for and names its first keys. In empty notes `i`, `a` and `o` begin the first
  note. Until you write or ask something, no file is made for your notes.
- In the notes `space o` makes a new block for a text, `space q` one for a question and `space t` one for a task, below where
  you are; an empty block becomes it. `backspace` in an empty block takes it out again, and `space x` takes out any.
  `enter` gives a question or a task to an agent, which is told that text and all that you have in the notes and in the code,
  closed blocks too, but for code that Git ignores. What you ask on a question, a task or an answer goes on from that
  conversation. Type on meanwhile: the header glows and counts how long it takes, and one line below says what the agent does,
  such as `reading src/clock.rs`. Its answer is written there as it comes. Then the header says `● question  answered 15:52`,
  with the answer in a block right below. `✗` says that it failed, and why; `enter` gives it again. The agent of a question has
  only the tools that read. `enter` on a task that is done goes to the code that it changed.

- `space a` in the notes finds a definition and puts it there, below the block that you are in. `space q` on it asks about it.
  It is the code itself, so you can change it there, and `enter` on it goes to the same line in the code pane. To find one for
  the code pane instead, press `ctrl-h` first.

- The notes are one flat list. `alt-j` and `alt-k` move a block down and up, and a question or a task goes with its answer and the
  code that it changed: these always stay together. `tab` closes a block to its header, which then has `▸`, and opens it again.
  The cursor can be on a closed one: `enter`, and any key that begins to type, opens it, and no key changes what you do not see.
  `u` undoes each move.
- A question or a task that you have sent stays as it is, and so does an answer: the cursor is hollow there. You can read, search
  and copy it, and `i`, `a` or `o` begins a text of your own below. One that failed or that you stopped can be changed and given
  again. `space x` on a question or on its answer takes out both, and nothing else; on a piece of code that a task changed it
  takes out that piece.
  `space X` clears the notes. What an agent is at work on stays, and one `u` brings all the rest back.
- An agent that you ask in the editor never changes what the code pane shows. It offers: the header says `answer · 3 places`.
  `enter` there shows them in the code pane, each with the agent's name and its reason, and goes to the first. One `u` there takes
  them out. Places that you leave alone ask nothing of you.
- `space q` in the code asks a question about what `space t` would give a task about. What you ask or give in the code stands
  at the end of your notes too, with its place: `✦ question  src/clock.rs:35`. The status row counts how long an agent has been
  at work, and says when the answer to a question is there. `enter` on such a block, once it is done, goes to what was changed,
  or else to that place.

- On the start page, where no code is shown, `space t` and `space q` are about none: type `show me the code of the start
  page` and the agent offers the places. Its block in your notes has no place. `enter` on it, once the task is done, shows what it
  offers, or else what it changed. One `u` takes the blocks out again.

These keys work outside typing. `u` after `space x` or `space d` brings the block back, and after `space X` all of them,
but for one that is not found in its file by then. A block that is not found in
its file says `lost` in its header and keeps the last
text shown, until it is found again: the file may be gone, or be broken, as after a merge that left its marks. Mend
the file, or take the block out. A block that was lost before the window first saw it has no line to put the cursor
on: take it out from the command line, as below, or take all out with `space X`.

The command line adds and removes blocks too:

```sh
sorcerer-ide nodes src/platform/adapters/fixed_clock.rs --kind function_item   # the ids to add by
sorcerer-ide add src/platform/adapters/fixed_clock.rs <node>                    # at the top of `main`
sorcerer-ide document                                                          # each block, with its number
sorcerer-ide remove 1                                                          # takes block 1 out
```

A block may be removed while its file has unsaved edits. The next `space w` in the window saves them all the same,
and `u` there shows the block again. The core keeps the documents
in `sorcerer-ide/documents.json` in the Git folder, so they are there when it serves again. Git does not track
that file. One that the core cannot read is moved aside as `documents.json.unreadable`, and the core says so.

The core and the window have to be of the same version. Both can be installed from `main`. After you pull,
install both again, and stop the core and serve again.

## Keys, and recording the Neovim files

Every key is the mapping's. The built-in mapping is `view/src/keys/vim.toml`. A mapping of your
own is `keys.toml` in the folder `sorcerer-ide` of `$XDG_CONFIG_HOME` (else `~/.config`; on
Windows, of `%APPDATA%`). It is read once, when the window starts; a file with a fault is set aside
whole, and the status row says the first fault with its line. `space ?` lists the keys that can be
reached, `:` opens the prompt for an action by name, and `:q` closes the window.

Begin your file with `parent = "vim"` to keep the built-in layers and add your own after them:

```toml
parent = "vim"

[[layer]]
when = "mode == normal and prompt == closed"
keys."H" = "move first_non_blank"

[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]

```

The second layer leaves typing with `j k`, as `escape` does. A `j` that you type shows at once, underlined
at the cursor: it is not in the text yet, since only the next key says whether it begins `j k`. A `k` takes
it away and leaves typing. Any other key makes it text, so `j a` gives `ja`. There is no time limit: a `j`
you stop at stays underlined until the next key. With an input method on that composes letters itself, such
as a Japanese one, the letters never come as keys and `j k` does not work.

A key can have a short name, which the lists of keys show in place of the text of its actions:

```toml
keys."space w" = { do = "save", name = "save" }
```

Give each layer of keys the mode it is for and `prompt == closed`, as here. A layer with
`prompt == closed` alone holds while you type into the text too, and your layers come after the built-in
ones, so it would take its keys from typing: with `H` bound in one, no `H` could be typed. A layer with
no `when` holds after `:` as well: with `q` bound in one, `:q` could not be typed.

A layer can also have settings, which say how the cursor and the selections behave: `cursor`, `rests`,
`selection`, `move` and `typed`. `typed = "into_the_text"` has a typed character that no layer binds go
into the text; without it such a key does nothing.

If all you want is to leave typing with `j k`, this is the whole of `~/.config/sorcerer-ide/keys.toml`
(`$XDG_CONFIG_HOME/sorcerer-ide/keys.toml` where that is set):

```toml
parent = "vim"

[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
```

The built-in mapping does not bind `j k`. With the file above it is not bound in the prompt either, so there, in a
search and in both lists, `j k` types `jk`. To close the prompt and a list with it as `escape` does, add this layer:

```toml
[[layer]]
when = "prompt == open"
keys."j k" = "prompt_cancel"
```

The built-in mapping is measured against Neovim. `view/tests/neovim/cases.toml` is written by hand:
each case is a name, a text or a fixture, where the cursor starts and the keys. `record.lua` plays
every case in a headless Neovim of its own and writes `view/tests/neovim/expected.json`, which is
committed. After a change to `cases.toml`, from the repository's root:

```sh
nvim --clean -n --headless -l view/tests/neovim/record.lua
cargo test -p sorcerer-ide-view --test neovim
```

Do not write `expected.json` by hand, and read what changed in it before you commit. The test
needs no Neovim: it plays each case in the view and compares the text, the cursor, the mode and the
register. Where the view is meant to differ, the case has a `differs` with the reason and a
`gives` with what the view gives; the test fails if either stops being true. The header of
`cases.toml` says the rest.

A key in a case is a character, or one of the names that the script knows: `backspace`, `ctrl-d`,
`ctrl-r`, `ctrl-u`, `enter`, `escape`, `space` and `tab`. Another one is added to the table `NAMED_KEYS`
of `record.lua`. A case that types ends with `escape`.

## Movement in the window

The text slides when you scroll, and the cursor glides. To have both in their places at once, write this in
`~/.config/sorcerer-ide/window.toml` (beside `keys.toml`, in the same folder):

```toml
movement = "none"
```

`"smooth"` is what you get without it. The file is read when the window starts, and one with a fault is set aside with a
notice in the status row. With "Reduce motion" on in the accessibility settings of macOS nothing moves either, whatever
the file says; that is read again each time you come back to the window. How long the movement takes is in
`window/src/timings.rs`. Both stop the stars too, which else change while the window is in front: those of the start page,
and the `✦` that stands where an agent is at work, or where the core takes more than 250 ms to answer.

## Colors of the window

`space c`, or `:theme`, opens the list of themes: flatwhite, everforest, zenburn, catppuccin and github. Type a part of
a name or move with the arrows: the window is painted in the chosen one at once, to see what it is like. `enter` keeps
it, and `escape` goes back to the one before. Each theme has a light and a dark palette, and the window takes the one that
macOS is set to. The list changes the open window only. To open with a theme, write its name in `window.toml`:

```toml
theme = "everforest"
```

Everforest, zenburn and catppuccin show each kind of code as flatwhite does, in colors of their own
(`code_in` in `window/src/built_in_themes/flatwhite.rs`). A new theme is a file in that folder and a line in
`window/src/choosing_a_theme.rs`; the tests then ask of it that its letters can be read.


## Tests

Tests of the core sit in `tests/` and drive a feature through its commands and queries, with the
feature built in memory by its `main.rs`. Every test is fast, deterministic and isolated, and runs
in parallel with the rest. No test touches the network or calls a model, and none reads the real
clock where a fixed one would do (`FixedClock` in `src/platform/adapters/`). The view's tests sit
in `view/tests/` and need no window; they run on every system. The window's sit in
`window/tests/` and run on macOS only.

## Adding code with the generators

New features, commands, queries and ports are made with spellbook's generators
(`.sorcerer/spellbook/generators/`), so every one starts in the same shape. Each prints the files
it will write and the holes it leaves: places, marked with `todo!` and a short instruction, where
the code needs you. `spellbook holes` lists the ones still open.

```sh
# A feature: src/documents/ with main.rs, commands/, queries/ and a private internals/.
spellbook new feature --set feature=documents \
  --set "purpose=the single buffer you edit, an ordered list of blocks."

# A command and a query in it.
spellbook new command --set feature=documents --set command=add_reference \
  --set "purpose=adds a live reference to a node at the end of a document."
spellbook new query --set feature=documents --set query=document_text \
  --set "purpose=the text of a document as the window shows it."

# A port, with its real adapter and in-memory double, wired into the feature's main.rs.
spellbook new port --set feature=documents --set port=document_store \
  --set adapter=sqlite_document_store --set "purpose=keeps each document's blocks between runs."
```

`spellbook show <generator>` lists a generator's inputs; `--plan` on `spellbook new` shows the
files without writing them. Until its holes are filled, generated code compiles with warnings
(unused arguments, a port no command reads yet), so clippy fails on it until the work is done.

## Module lists

The `mod` lines of `lib.rs` and of most `mod.rs` files are spellbook regions
(`.sorcerer/spellbook/regions.toml`): spellbook writes them from the files on disk. To add a
module, create its file and run `spellbook sync`; never type the `mod` line. Delete a file and
`spellbook sync` drops its line. The generators run the sync for you.

## Dependencies and their licenses

Check the license of each dependency you add, and of what it brings with it (`cargo tree`). We
take the licenses the Zed editor takes:

- MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, CC0-1.0 and others as permissive are fine.
- MPL-2.0 is fine too. It asks that changes to the package's own files are shared, and that people
  who are given a built program are told where its source is. It asks nothing of our own code.
- GPL and AGPL are not taken, at any depth. Ask first about any other license.

Before a built program is first given to anyone, its notices are to be generated with
[cargo-about](https://github.com/EmbarkStudios/cargo-about), from a list of the licenses we take,
so that a license outside the list fails the build. This is not set up yet.

## Style

[CLAUDE.md](CLAUDE.md) holds the architecture rules in short and the ten rules for how the code
reads. It is written for coding agents, and it is the guide for people too.
[docs/architecture.md](docs/architecture.md) explains the architecture in full. Scry, another
Sorcerer tool, reviews changed code against the same rules (`.sorcerer/scry.toml`).

Documents and comments use plain words, short sentences and American spelling.
