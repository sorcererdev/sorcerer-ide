# The missing edits: every change to a file goes through the core

2026-12-24. Status: **approved 2026-12-24; step 5 is done (2026-12-25).** Build step 5, in four
parts, all built: part 1 is `create_file` and `insert_node`, part 2 is `delete_node`, `delete_file`
and
`rename_file`, part 3 is the four grammars, part 4 is the two closed limits and the deny rule (see
the reports of [part 1](../../reports/2026-12-24-missing-edits-1.md),
[part 2](../../reports/2026-12-24-missing-edits-2.md),
[part 3](../../reports/2026-12-25-missing-edits-3.md) and
[part 4](../../reports/2026-12-25-missing-edits-4.md)); their plans are
`docs/superpowers/plans/2026-12-24-missing-edits-1.md`, `-2.md`, `2026-12-25-missing-edits-3.md`
and `2026-12-25-missing-edits-4.md`. The hand runs of all four parts are put off until the IDE is
in daily use. Where the build decided something the first
draft did not say, the section says it now.

## 1. Why

An agent can list a file's nodes, read one, replace one and save. That is all the core can do,
and only Rust files have nodes. For anything else Claude Code uses its own Edit and Write, so
most of the work on this repository still goes round the core.

How much goes round it: build steps 3 and 4 together added 117 Rust files and changed 35. They
also added or changed Markdown, TOML, JSON and YAML files. A core that can only replace a node
that already exists covers the smaller half of that.

This step adds the edits that are missing, until every change an agent makes to a file in this
repository goes through the core, and Claude Code's Edit and Write are switched off here. That
is the point where agent-led work on the IDE is done in the IDE's core, and the point the window
(the next step) is designed on top of.

Reading, searching and running commands stay with Claude Code's own tools (Read, Grep, Bash).
Moving those into the core is later work (section 4.1).

## 2. The example

One small task, done with the new tools only: "add a test that two fixed clocks agree, and move
the system clock's test into a file of its own". Every number below is real: it was worked out
on this repository at commit `939e102`.

The file is `tests/clock.rs`: 42 lines, 1,473 bytes, 212 nodes, version A (`f5742195`). It has
three tests. Each is two nodes side by side, an `attribute_item` (`#[test]`) and a
`function_item`:

```
  sorcerer · nodes   file: tests/clock.rs, kind: function_item
     66@f5742195.b9b7ae4a  function_item  lines 16-22  fn a_fixed_clock_always_gives_the_time_it_was_set_to() {
    113@f5742195.5ba67b5e  function_item  lines 25-35  fn a_clock_can_be_shared_between_threads() {
    188@f5742195.88cb94e6  function_item  lines 38-42  fn the_system_clock_gives_a_time_after_this_code_was_written() {
```

**1. Add a test after the second one.**

```
  sorcerer · insert_node   file: tests/clock.rs, after: 113@f5742195.5ba67b5e, text:
      #[test]
      fn two_fixed_clocks_set_to_one_time_agree() {
          let start_of_2026 = SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026);
          let (first, second) = (FixedClock::at(start_of_2026), FixedClock::at(start_of_2026));

          assert_eq!(first.now(), second.now());
      }

    inserted at lines 37-43, not saved. The new nodes:
    185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]
    188@6710f452.27c6dc82  function_item   lines 38-43  fn two_fixed_clocks_set_to_one_time_agree() {
    as it landed:
    #[test]
    fn two_fixed_clocks_set_to_one_time_agree() {
    ...
```

The reply shows the list and then the text as it landed (section 5.4), so the agent sees its own
indent.

The text is 274 bytes. The core put it below line 35 with one blank line on each side, as the
tests around it have, so 276 bytes went in at byte 1,266. The file is version B (`6710f452`):
50 lines, 1,749 bytes, 258 nodes. The third test is now node 234, on lines 46 to 50, and its
hash is still `88cb94e6`.

**2. Make the new file.**

```
  sorcerer · create_file   file: tests/system_clock.rs, text: (16 lines: the doc line, three
                           `use` lines, the constant, and the third test)
    created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)
```

The new file is 538 bytes and 67 nodes. Nothing is on the disk yet.

**3. Delete the third test from `tests/clock.rs`.** The agent still holds the id it read in
version A.

```
  sorcerer · delete_node   file: tests/clock.rs, node: 188@f5742195.88cb94e6
    deleted lines 45-50, not saved:
       #[test]
       fn the_system_clock_gives_a_time_after_this_code_was_written() {
           let clock: &dyn Clock = &SystemClock;

           assert!(clock.now() > SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026));
       }
```

The id from version A was followed through the insert to node 234 of version B, exactly, with
the same hash, so the delete is accepted (the check `replace_node` makes). The `#[test]` above
the function went with it (the unit is lines 45 to 50), and so did blank line 44: 207 bytes. Version C
(`21a77f4e`): 43 lines, 1,542 bytes, 231 nodes.

**4. Delete the `use` line the file no longer needs.**

```
  sorcerer · delete_node   file: tests/clock.rs, node: 36@f5742195.92a6b6e9
    deleted line 9, not saved:
       use sorcerer_ide::platform::adapters::system_clock::SystemClock;
```

65 bytes: the line and its line end. Version D (`9b0ae4ec`): 42 lines, 1,477 bytes, 221 nodes.

**5. Save both, run the tests, and give the old file a better name.**

```
  sorcerer · save_file     file: tests/clock.rs
  sorcerer · save_file     file: tests/system_clock.rs
  Bash · cargo test                                   (Claude Code's own tool)
  sorcerer · rename_file   file: tests/clock.rs, to: tests/fixed_clock.rs
    renamed tests/clock.rs to tests/fixed_clock.rs
```

The rename is on the disk at once. The file is still version D, and every id read under the old
name still names the same node under the new one: the second test is
`103@9b0ae4ec.5ba67b5e` in `tests/fixed_clock.rs`.

Had the agent changed its mind after step 2, it would have removed the new file with
`delete_file`, naming the file's own node: `file: tests/system_clock.rs, node:
0@6c751d0e.4671137c`.

## 3. Goals, non-goals, anti-goals

**Goals**

- The session of section 2 works on this repository with Claude Code's Edit and Write denied.
- Five new edits: insert a node, delete a node, make a file, delete a file, rename a file. Each
  is one command of `workspace`, one tool, and one command at the command line.
- Each new edit that removes or overwrites text makes the check `replace_node` makes: it names
  an id the author read, and is refused when the node changed since.
- A function's doc comment and attributes go where the function goes (section 5.2).
- An insert or a delete leaves the ids of the rest of the file usable. They are exact edits, so
  every id is followed for certain, and a node outside the edit keeps its hash. The nodes around
  the edit (the file, an `impl` that gained a method) have changed, and say so, as after a
  replace inside them.
- TOML, Markdown, JSON and YAML files have nodes, so a Markdown section or a TOML table is read
  and changed as a Rust function is.
- A file of a kind the core has no grammar for can still be made, replaced whole, renamed and
  deleted.

**Non-goals** (each is later work)

- Search and running commands (`cargo test`, `cargo fmt`, the generators) through the core.
  Claude Code keeps Read, Grep and Bash. So this is not airtight: a shell can still write a
  file. The rule against that stays in `CLAUDE.md`.
- One call that makes several edits, all or none (section 4.2).
- Keeping ids through a formatter. `cargo fmt` rewrites a file from outside, so ids held on
  that file must be listed again, as today.
- A node's children as a query of their own. `nodes` narrowed by kind or lines is enough for
  the edits here.
- Renaming or deleting a folder in one call; files that are not text (an image); a new grammar
  beyond the four named.
- Undo. The window brings it.
- A different set of tools for each session. Every session gets all ten.

**Anti-goals**

- A second way of doing anything. A tool call and the same request typed at the command line
  end in the same command of `workspace`.
- An edit that removes text its author has not read.
- A name that is "changed, not saved". The core holds unsaved text; it never holds an unsaved
  name (section 4.4).
- A rule about code in `tool_server`, `protocol` or `cli`.
- Rules for one test framework or one project's habits. What a grammar says is all the core
  knows about a language.

## 4. Approaches

### 4.1 Where "the missing edits" ends

- **Every write goes through the core; reading, searching and running stay with Claude Code.**
  **Chosen by the maintainer.** It is the smallest step that lets Edit and Write be switched
  off, and the window can be designed on a complete set of edits.
- **Every file tool goes.** The same, plus search and commands through the core, so Claude Code
  keeps nothing. It is the whole of dogfooding, but search and running commands are each a
  design of their own, and the window would wait for both.

### 4.2 The shape of the edits

- **Small separate tools**: `insert_node`, `delete_node`, `create_file`, `delete_file`,
  `rename_file`. **Chosen by the maintainer.** Each does one thing, with its own check and its
  own refusal, as `replace_node` does. They can be built and tried one at a time. A change in
  five places is five calls, and one refused half-way leaves the earlier ones made, though not
  saved.
- **One `change` tool that takes a list of edits**, all or none, even across files. Fewer
  calls, and no half-made change. But ids shift inside the list, one bad edit refuses all of
  them, and it is harder for an agent to write. If half-made changes prove a real problem, this
  is added later on top of the same commands.
- **Replace the parent to insert or delete.** It nearly works today. But the agent must send
  the whole parent again (all of `tests/clock.rs` to add one test), and two agents working in
  one file would keep refusing each other.

### 4.3 What goes with a node

In the Rust grammar the `#[test]` and the doc comment above a function are nodes beside it, not
inside it.

- **A node's lead goes with it.** Delete a function and its doc comment and attributes go too;
  insert before a function and the text lands above them. `replace_node` still changes exactly
  the node named. **Chosen by the maintainer.**
- **Exactly the node named, always.** Simplest to state, and wrong in use: deleting the third
  test would leave a `#[test]` on line 44 that now applies to nothing, which does not compile.
- **A list of nodes in one call** (`delete_node` with the attribute and the function). Correct,
  and it makes the agent do the work the grammar can do.

### 4.4 When a new, deleted or renamed file reaches the disk

- **Unsaved text, never unsaved names.** `create_file` gives a file that is unsaved until
  `save_file`, like any other edit: its text is held by the core. `delete_file` and
  `rename_file` act on the disk at once. **Chosen** (the author's call; the maintainer saw it).
  The core then has no state "deleted, but not yet" or "renamed, but not yet" to explain, to
  save in part, or to show in a window. Git is the way back from a delete.
- **Everything waits for a save.** One rule for all five. But a delete waiting for a save needs
  a marker for a file that is no longer there, a rename needs two, and `save`, `discard`,
  `stop` and `unsaved_files` would each need to know about them.

### 4.5 Files that are not Rust

- **A real grammar for each language**: TOML, Markdown, JSON and YAML now. **Chosen.** The same
  tools then work on every language, and it follows the direction already set: work with the
  language's own structure.
- **A tool that replaces lines by number** for files without a grammar. Easy to build. It is a
  second way to edit, it has no check that the author read what it overwrites, and it would
  quietly become the way round the nodes.

A file with no grammar (`LICENSE`, `.gitignore`) stays one node, replaced whole, as today.

## 5. Design

### 5.1 What changes where

```
  tool_server   five more tools                    cli + protocol   five more requests
        \                                              /
         ------------------  workspace  --------------
              commands: insert_node, delete_node, create_file, delete_file, rename_file
              domain:   a node and its lead; the lines it stands on; the three new refusals
              ports:    files (remove, rename, new folders); parser (four more grammars,
                        and which kinds of node lead)
                               |
                             kernel   (no change expected)
```

The kernel already has what is needed: an insert and a delete are each one exact edit, and
`carry` follows every node across it. If the builder finds the kernel must change, that is a
question for the maintainer before it is done.

`agents` changes only in that a session is granted ten tools.

### 5.2 A node and its lead

A node's **lead** is the run of nodes directly above it that belong to it. Going up from the
node through its earlier siblings (nodes with the same parent), a sibling is in the lead when:

- its kind is one the grammar says leads (below), and
- it ends on the line just above the one where the next node of the run starts, or on that same
  line. A blank line ends the lead. And
- everything before it on its first line, white space aside, is itself siblings that lead. So a
  comment after code (`let a = 1; // why`) leads nothing, and nor does either comment of
  `let a = 1; /* b */ // c`.

A node that is itself of a leading kind has no lead.

| language | kinds that lead | kinds that trail |
|---|---|---|
| Rust | `attribute_item`, `line_comment`, `block_comment`; not an inner doc comment (`//!`, `/*!`), which belongs to what is around it | `line_comment`, `block_comment` |
| TOML, YAML, JSON | `comment` | `comment` |
| Markdown | none | none |

In TOML, YAML and JSON the grammar does not always put a comment beside the node it is written
beside, so the parser port moves it there (section 5.11). A Markdown comment (`<!-- why -->`) is a
block of its own and leads nothing.

In version A of `tests/clock.rs`:

- the third test, node 188 (lines 38 to 42), has the lead node 185, `#[test]` on line 37. Line
  36 is blank, so the lead stops there;
- the constant, node 59 (line 13), has the lead node 56, the doc comment on line 12;
- the first `use`, node 8 (line 4), has no lead: lines 1 and 2 are inner doc comments, and line
  3 is blank besides.

A **trailing** comment is the one comment after a node on its last line (`a: u8, // why`); it
belongs to the node's unit, as a lead does. It is one comment only, on one line, with at most the
grammar's separator between it and the node, and only white space after it. An attribute there
never counts, since it applies to the next item; nor does a doc comment (`///`, `/**`, `//!`,
`/*!`), which Rust gives to the next item in the same way, so `a: u8, /// about b` still shares its
line. Which starts are doc comments is a fact of the grammar, answered by the parser port. The
comment is not checked by id, as a lead is not. `let a = 1; /* b */ // c` and a block comment that
runs on to the next line are not trailing either, so those lines are still shared.

A node that covers exactly the bytes of its parent stands for that parent, and so on upwards, in
both `insert_node` and `delete_node`; never for the file's root, node 0 or `source_file`. In

```rust
enum E {
    /// One.
    A,
    B,
}
```

the name `A` is an `identifier` that is all of its `enum_variant`, and the doc comment stands beside
the variant. Deleting by either id removes the doc comment and the variant; were the name taken
alone, `/// One.` would be left to describe `B`. The id is still checked against the node it names.

A node with its lead and its trailing comment is called a **unit** below. The unit of node 188 is
lines 37 to 42. Its **bottom** is its last node: the trailing comment, or the node itself.

Nodes that share a line lead together. In

```rust
fn a() {}

#[test] // slow
fn b() {}
```

the lead of `b` is the comment and the attribute, so its unit is lines 3 and 4, and `fn c() {}` put
before `b` goes in above `#[test]`. Were only whole-line nodes to lead, it would land below that
line and take the attribute over: `c` would be a test, and `b` no longer one. In the same way
`#[inline] #[test]` on one line leads whole, and `#[test] fn a() {}` on one line is one unit that
stands on its own line.

A known limit: a blank line ends the lead even under an attribute, and rustfmt leaves such a blank
line in place. With `#[test]`, a blank line and then `fn b() {}`, an insert of `fn c() {}` before
`b` lands below the blank line, so `c` becomes a test and `b` is no longer one.

Which kinds lead is a fact about a grammar, so it is answered by the parser port, beside the
spans. The rule above is the domain's.

### 5.3 The lines a unit stands on

`insert_node` and `delete_node` work on units that **stand on their own lines**: nothing but
white space is on the unit's first line before it, and nothing but white space, at most one
separator and at most one trailing comment (section 5.2) is on its last line after it. The
neighbour below a unit is a sibling of its bottom, so a node's own comment is not its neighbour.
Every item, statement, TOML table and Markdown section is like that. A node that shares a line
with other code (one argument of a call, the `u64` of line 13) is refused, with the id of the
node around it: replacing that node is the way to make such a change.

The separator matters because in the Rust grammar the comma after an enum's variant or a
struct's field is outside the node. Without it, adding one variant to `Refusal` would mean
replacing the whole enum. Which characters separate is a fact about a grammar, answered by the
parser port beside the kinds that lead: `,` in Rust, JSON and TOML, and none in YAML and
Markdown. A delete removes whole lines, so the comma goes with its variant. An insert's text
carries its own comma, as the line should read: `AlreadyThere { file: FilePath },`.

Where a language has no comma after the last member (JSON), adding after the last member or
deleting it would break the parse, so it is refused for that reason, and the object is replaced
instead.

Both edits then work in whole lines:

**Deleting** removes the unit's lines, each with its line end. Blank lines are not left doubled
or stranded: when the lines above and below the gap are both blank, the blank lines above go
too; when the unit was the first of its siblings, the blank lines below it go; when it was the
last, the blank lines above it. A line end is part of each line removed, so a deleted last line of
a file leaves the file with a line end even if it had none: the line above keeps its own, and the
file ends with it. In step 3 of the example the unit is lines 45 to 50 and the last of its
siblings, so blank line 44 goes too: 207 bytes. In step 4, line 9 has code on both sides: 65
bytes, and nothing more.

**Containers keep their id through an edit at their edge.** A table, a section, a mapping or a
list is a node around the unit that is put in or taken out, and the id of a node around an edit
is followed for certain (section 7). In Rust that holds with the edit at the start of a line
(5.4 point 6). In the other languages a node ends at its text, not at its line end, so an edit
at the start of a line would leave a line end of the old text on the wrong side of a container's
edge, and the container would be gone. There the one exact edit is said to replace all the white
space from the end of the text above to the start of the text below, with the white space that
belongs there put back in the bytes. The file after it is the same, byte for byte. In
`[a]\nx = 1\ny = 2\n`, deleting `y = 2` leaves the table `a` with the id it had. What it cannot
do is follow a container when a comment changes sides (known limits, 5.11).

**Inserting** puts the text on new lines, directly below the unit of the node named by `after`,
or directly above the unit of the node named by `before`.

- A node that is itself in the lead of the node below it stands for that node: the text goes
  beside the whole unit. `after` node 185, the `#[test]` of the third test, is below the test's
  function, and `before` the second of two `///` lines is above the first. Put directly below the
  `#[test]`, the text would take the attribute over. The lead is that of section 5.2, so a comment
  that leads nothing, such as one with a blank line below it, is a place of its own. This is a
  rule of the insert, not of the unit: `delete_node` can still take one attribute alone. Its cost
  is that nothing can be inserted between an attribute and its item; `replace_node` does that.
- White space at either end of the text is dropped. The first line is given the indent of the
  unit it lands beside. Every other line stands as it was given, as with `replace_node`.
- Blank lines: the text joins the unit it was put beside, spaced as that unit is from its
  neighbour on the other side. After X, it goes directly below X with as many blank lines
  between them as X has above it; whatever stood below X now stands below the text, untouched.
  Before X is the mirror. When X has no neighbour on that other side, the count on the side it
  does have is used; beside an only child, none.

In step 1 the second test has one blank line above it, so the new test goes in with one blank
line between them, and the blank line that was below the second test is now below the new one.
A `use` put after line 6 of version A lands on line 7 with no blank line, since line 5 is
directly above line 6: it joins lines 4 to 6 and the blank line stays below it.

The reply always shows the text as it landed, with its lines. (In a prototype, an agent's new
test once landed at column 0 and nothing told it.)

### 5.4 `insert_node`

Takes a file, a node id as `before` or `after`, the text, and the author.

1. Take the file as it is now, after a look at the disk, as `replace_node` does.
2. Follow the id to the node it names now. It is refused when the node is gone, or was followed
   only by a guess ("read again"). It is **not** refused when the node's text has changed: an
   insert overwrites nothing, and "after this function" means the same.
3. Refuse the file's root (nothing stands beside it), a unit that shares a line, and text that
   is empty once trimmed. The root is a node with no parent, or whose parent is node 0: in a
   Rust file that is node 0 and also node 1, `source_file`, which covers the whole file as node 0
   does.
4. Make one exact edit (section 5.3), parse, and refuse a text that breaks a clean parse. In YAML,
   refuse one that changes a value beside it, or that lands outside the place given (5.11).
5. Keep the new file with one more step. Give back the lines the text landed on, the nodes that
   landed (the outermost new nodes inside the inserted lines, each with its id, kind, lines and
   first line), and then the text as it landed. The list cannot show a wrong indent, since a node
   starts after its indent; the text can. The cost is that the agent reads its own text once more.
6. The edit goes in at the start of the line after the unit, not at the end of the unit's last
   line. In the example that is byte 1,266. The text that results is the same, but the Rust
   grammar counts the line end as part of a `///` or `//!` comment, so an insert before that
   line end would sit inside the comment and the comment's id would be lost. (Tried beside every
   node of 41 files of this repository: at the line end, 963 of 5,880 inserts lost an id; at the
   start of the next line, none.) This is for Rust. In TOML, YAML, JSON and Markdown the edit
   replaces the white space between the text above and the text below, which keeps the id of
   every container (5.3).

There is no `inside`. A container with nothing in it (`impl Clock for X {}`) is small by
definition, so it is replaced whole with `replace_node`; a file with no nodes is replaced by
its file node; and "at the end of the file" is `after` the last item.

### 5.5 `delete_node`

Takes a file, a node id, and the author.

1. Take the file as it is now, after a look at the disk.
2. Check the id exactly as `replace_node` does: refused when the node is gone, changed, or
   followed by a guess.
3. Refuse the file's root (that is `delete_file`) and a unit that shares a line.
4. Make one exact edit that removes the unit's lines (section 5.3), parse, and refuse when it
   breaks a clean parse.
5. Keep the new file with one more step. Give back the lines removed and their text.

Only the node named is checked. Its lead was not read by id, which is why the reply shows
everything that was removed.

### 5.6 `create_file`

Takes a path, the text, and the author.

- Refused when a file is already there, on the disk or open (`AlreadyThere`); when the path
  leaves the root, goes into `.git`, or reaches its place through a link (the checks of today,
  made on the folders that exist); and when the language has a grammar and the text does not
  parse cleanly.
- The text is taken exactly as given, and may be empty.
- The file is then open and unsaved. `nodes`, `read_node` and every edit work on it;
  `unsaved_files` lists it; `stop` is refused while it is unsaved, as for any edit.
- `save_file` writes it, making the folders that are missing. It is refused as "changed on
  disk" if something has appeared at the path meanwhile, and it never writes over that file:
  the write itself fails when the path is taken, so there is no gap between the look and the
  write. The whole file is written beside its place and then linked into place (`hard_link`,
  which fails when the path is taken). Where the disk refuses the link (as a disk without hard
  links does) the file is made in place with `create_new`, which also never replaces a file, but a
  crash there can leave half of it.
- The person's `discard` drops it: the file is closed, nothing is on the disk, and the reply is
  a success. (Before this step a discard that found nothing on the disk answered "no such
  file".) It gives the event `FileDeleted` (file, the version it held, author), so that a
  history does not show a file created and never gone; `delete_file` gives the same event.

The reply gives the file node's id, which `delete_file` takes.

### 5.7 `delete_file`

Takes a path, the id of the file's own node (position 0), and the author.

- The id is checked as `replace_node` checks one: the author deletes the file it read, at the
  version it read. After a change it has not seen, it is refused and shown the way on.
- An id of a node inside the file is refused (`NodeInsideTheFile`), before the id is judged, and
  nothing is touched. Without this, an agent that mixed up `delete_node` and `delete_file` would
  lose the file. The words name the right tool.
- Unsaved edits do not stop it. Whoever deletes has read the text as it is now, unsaved edits
  included, and a delete removes the text either way.
- Refused as "changed on disk" when the disk moved under unsaved edits: that is still for the
  person to settle.
- The file is removed from the disk at once, if it is there, and closed. A file made with
  `create_file` and never saved is only closed.
- A file whose bytes are not UTF-8 cannot be read, so it has no id and cannot be deleted here.

### 5.8 `rename_file`

Takes a path, the new path, and the author.

- Refused when there is no such file; when something is already at the new path
  (`AlreadyThere`); when the new path fails the path checks; and as "changed on disk" when the
  disk moved under unsaved edits.
- The file is renamed on the disk at once, making the folders that are missing, and never over
  another file. An open file is kept under the new name with its unsaved edits still unsaved. A
  file that was never saved is only renamed in the core.
- A file that is not open is not opened.
- When the new name is of the same language (`a.yml` to `a.yaml`, `a.rs` to `b.rs`, `a.txt` to
  `LICENSE`), the nodes and the steps are kept, and every id read under the old name is good under
  the new one: an id has no path in it. Whether two names are of one language is a fact of the
  parser port.
- When it is of another language (`a.md` to `a.yaml`), the core throws away the nodes, their ids
  and the steps, and works them out again from the text, as if the file had just been opened under
  the new name. It does so even when the nodes happen to be equal. The text is kept, with its
  unsaved edits, so no work is lost; the nodes must be listed again (5.11). The cost is one parse.
- A file that is not UTF-8 cannot be renamed, open or not: files that are not text are a non-goal.
- The folders must be the same in a change of case: `src/Deep/a.rs` to `src/deep/a.rs` is another
  spelling and is refused, as every command refuses one.
- A rename that changes only the case of the name (`readme.md` to `README.md`) is allowed, on
  a disk that ignores case too.

Folders left empty by a delete or a rename are left alone. Git does not see them.

### 5.9 The disk

The `files` port gains `remove`, `rename` and a way to write a file that must not be there yet,
and writing makes missing folders. Neither `rename` nor the write of a new file may replace a
file that is already at the path, even one that appeared a moment before.

A rename gives the file its new name with a hard link, which fails when anything is there, and
then removes the old name, as the write of a new file does. Between the two both names exist, so a
crash leaves the file under both and loses nothing. Where the system refuses the link for any
reason but the source being gone (a disk without hard links, such as exFAT, or a system that
protects them), the fallback makes the new name as an empty file with `create_new`, which also
fails when anything is there, and renames over that; a crash between those two leaves an empty file
at the new name and the old file whole. Some windows remain and are named in the `files` port and
in the disk adapter: another program replacing the old name between the link and the removal (the
same look-then-act gap as `delete_file`'s), and, in the fallback, a file put at the new name
between a refused rename and its clean-up. A rename that changes only the case of the name asks
the disk, which says something is there; it is allowed when that something is the file itself and
not a link to it. For a path with nothing at it, `spelling` says where the file would lie, from
the folders that do exist, so that a link in the middle of a new path is refused as it is for a
file that is there.

An open file remembers what the workspace last saw on the disk. Today that is a version, or
"nothing", and "nothing" always means the file went missing under unsaved edits, so a save is
refused. A new file also has nothing on the disk, and its save must go through. So what was
last seen becomes one of three: a version; not there yet (the file was made here and never
written); or gone (it was there and went missing under unsaved edits). `save_file` writes over
the first only when the disk still holds that version, over the second only when the path is
still empty, and never over the third.

A new file whose path has come to mean another file (the same file under another spelling, a
folder, or a part of its path turned into a file) counts as "changed on disk", not as another
spelling, so that `status` and `stop` still answer. Its discard never looks at the disk, so it
always works.

A path with nothing at it is checked for its folders by every command, not only by
`create_file`: `nodes linked/new.rs`, where `linked` is a link to `src`, answers "use
`src/new.rs`" where it used to say "no such file". A missing file has a spelling too.

### 5.10 Events

Every command still returns its events, and nothing else carries them yet.

- `insert_node` and `delete_node` give `FileChanged`, from the old version to the new, with the
  author, as `replace_node` does.
- `create_file` gives `FileCreated` (file, version, author). The later save gives `FileSaved`.
- `delete_file` gives `FileDeleted` (file, the version it held, author).
- `rename_file` gives `FileRenamed` (from, to, author).

### 5.11 Other languages

The parser reads a file as the language its name ends with: `.rs` Rust, `.toml` TOML, `.md`
Markdown, `.json` JSON, `.yml` and `.yaml` YAML. Any other file has one node, the file.

- Markdown uses the grammar of blocks only: a section, a paragraph, a list item and a fenced
  block are nodes; the words inside a paragraph are not.
- The rule for a broken parse is unchanged: a file that does not parse cleanly has one node, and
  an edit may not turn a clean parse into a broken one.
- **An id is judged in the version it was read in** (built in part 4, in place of part 3's check
  at a rename). The version an id carries is of the text alone, so after `a.md` becomes `a.yaml`
  an old id can have the version and the position of another node, a key where it named a
  paragraph. So a file keeps the hash of every node of each version it knows, and an id whose hash
  is not the one at its position in the version it was read in is refused as `ReadAgain`, by every
  command. That holds for a rename made outside the core too, and for a mistyped id. The hashes
  take 16 bytes for each node of each of the 256 steps kept: 26 MB for a file of 6,320 nodes. What
  still fits is an id that comes out the same from scratch (known limits below).
- `.mcp.json` in this repository is one line of 72 bytes. Its nodes share that line, so
  `insert_node` and `delete_node` refuse them and `replace_node` does the work. That is the
  rule of section 5.3 doing what it should.

**What the experiment found** (2026-12-25, with a throwaway program). All four crates build with
the `tree-sitter` 0.27 in use, and all 38 files of these kinds in the repository parse cleanly.
`README.md` (90 lines) has 121 named nodes, `Cargo.toml` (29 lines) 98, `.mcp.json` (1 line) 21,
`ci.yml` (61 lines) 362 and `docs/architecture.md` (409 lines) 590. On 24,000 mutated texts for
each grammar there was no crash and no hang (the worst parse took 2 ms), and every span nested and
fell on character boundaries. Sections 5.2 and 5.3 did not fit the trees as the grammars give
them: a Markdown section, a TOML table and the last mapping of a YAML file take in their line end
and the blank lines after them (`[package]` of `Cargo.toml` is bytes 0 to 384, up to the `[` of
`[dependencies]`); a comment above a TOML table is inside the table before it; YAML gives one word
as three nodes over the same bytes. So the build made the trees fit the sections, in the adapter,
with six decisions. The kernel did not change, and no expected value for a Rust file did.

1. **A node ends at its last character that is not white space** (not in Rust, and not the
   grammar's root). Replacing a section then keeps the blank line below it, and a delete or an
   insert finds the unit's last line. A node with nothing left is dropped. White space is that of
   ASCII: a no-break space is text in YAML and Markdown.
2. **A comment is moved to the node it is written beside.** In TOML, the comments directly above
   a table's header leave the table before it (`# about b` goes with `[b]`, and a comment under
   the last pair of `[a]` stays in `[a]`). In YAML, a comment at the end of a block that is not
   indented as what the block holds leaves it, and the comments directly above a mapping or a
   sequence, at its own column, move in as its first children. So deleting `f: 3` takes the
   `# about f` above it, and deleting the pair above leaves it. A comment on the line of a key
   with no value is part of the pair, and so are the comments directly below it, indented more.
   (TOML has no key without a value.)
3. **Wrapper nodes are left out**: in YAML `block_node`, `flow_node` and `plain_scalar`, and in
   Markdown `inline` and `block_continuation` (the indent or `>` at the start of a line inside a
   block). Their children stay, under the node around them. A Markdown node that ends with a
   `block_continuation` is cut before it, so a bare `>` line at the end of a quote is in no node.
4. **Beside a Markdown block there is at least one blank line**, except beside the lines of a list
   or a table and of a code block (`list_item`, the table's header, delimiter row, rows and
   cells, `code_fence_content`). Without it a paragraph put after one that stands directly under
   its heading would join it. The least gap goes on both sides of the new text, and by the kind of
   node named, not the one it stands for. The fences of a code block need a gap on their outer
   side only.
5. **An id read before a rename to another language is refused** (the bullet on ids above).
6. **A Markdown comment leads nothing** (5.2).

**A YAML file in step with its grammar.** The YAML grammar can abort the whole process, with every
unsaved edit in it, on a text whose blocks are nested too deep: with 254 open blocks, its scanner
writes past its buffer. So a text that may open more than 140 blocks inside one another is not
parsed and has one node, and the parse stops at its first error, since after one the scanner's
list no longer follows the text. A line such as `- a:` counts for 2 or 3, so more than 46 levels
of such lines are needed. A file with `|+` and a blank line after it, or a block scalar with a
line of white space below it that goes further in than its text, has one node as well: those lines
are
the scalar's value, and the domain takes every blank line between two nodes for spacing. The
grammar cannot read a file of more than 32,767 lines (its line number is 16 bits), so such a YAML
file has one node too. The other
three grammars have no such limit; 10,000 nested brackets and 1,000 nested quotes or items are
read (Markdown stops opening blocks after a few hundred levels).

**Edits that change a value beside them.** In YAML the indent of a line says what it is part of.
After `run: |`, a line of script, `# off` and a comment indented as the script is, deleting `# off`
would turn the comment into a line of the script, with a clean parse. The edit is refused with
`ChangesANodeBeside` (5.12) when it would give any value outside the edited lines another text. A
`document` or an item with nothing in it is not a value: text put after a bare `---` is that
document's first content. From part 4 this holds for a replace too: with `1` replaced by `|` in
`k: 1` above an indented comment, the comment would be the text of `k`.

**YAML that lands elsewhere** (part 4). Only the first line of a new text is indented for you, so
after `      - name: b` in a workflow, the text `- name: c` and `  run: z` would put `run` at
column 3,
beside the jobs, with a clean parse and no value changed. An insert or a replace is refused with
`LandsElsewhere` (5.12) unless, in the file after it:

1. Every node beside the edit stands in the block it stood in. A block is known by the nodes it
   holds, or by its start when that is above the edit: two nodes that stood together still do, two
   blocks have not become one, and each block is as deep as it was, in the same other block. So
   `env:` as the last line of the text above, which would take the job `test` in, is refused. The
   kernel's map is asked only where the nodes beside
   the edit are, and not where a block went, since a block may lose its id for a comment (known
   limits).
2. The outermost new nodes are all in one block, and it is the one that holds the node named. An
   item put after a whole list (by the id of the list, not of its last item) may join the list, as
   nothing else can stand there. Documents at the end of the text are left out, as they begin at a
   `---`.

Comments are left out of both, since a comment may change sides in an edit; and beside a comment
any block is its place, so that `X: 1` below `env:` and `  # X: 1` becomes the value of `env`. A
file that is one node, or was, is not checked. When a value beside the edit would change too,
`ChangesANodeBeside` is the answer. The whole file, or any node around the place, can always be
replaced instead.

Two things are refused that could be read another way. An item put after a pair is refused: after
`steps:` with a list that is not indented under it, or `env:` with no value, `- c` would go into
the pair. Name the last item of the list, or replace the pair. And a text that starts a new
document may go in at the end of a document only.

The rule was tried on 1,013 YAML files (workflows, compose files, lists of maps, settings) and 13
small ones made for it, each of these also with `\r\n` and with no final line end: 107,000 edits,
the values before and after read by another parser (libyaml). The first form of the rule let one
shape through: with all of `args: [a]` in `- args: [a]` replaced by `args:`, `- a` and `- b`, the
items
went into the list around, since the `-` left of the item is no node. A block that starts above the
edit is therefore known by its start. With that, the text that still landed elsewhere had replaced
only the key of a pair with no value (known limits). Of about 14,000 refusals as `LandsElsewhere`,
that parser would not have given 204: the two sorts above, and a pair put after a comment that
leads an item of a list, so after that item.

**Known limits.**

- A file of another kind than the five, a file that does not parse, and the YAML and Markdown
  files above are one node, replaced whole.
- An error that says the change "would leave the file with a parse error" is also given when the
  text nests YAML too deep, where the text is fine to read but the core refuses to parse it.
- A container loses its id when a comment changes sides in an edit. In `a:\n- 1\n\n# x\n\n- 2\n`,
  deleting `- 1` leaves the sequence starting below the comment. In `[t]\na = 3\n# c` with no line
  end after `# c`, putting text after `# c` takes the comment into the table. A Rust `where`
  clause loses its id after an edit at its end as well. The answer is true ("the node is gone"):
  call `nodes` again.
- Deleting a Markdown block can join the blocks around it (a paragraph above and below a deleted
  heading becomes one), and a block's markup line is a node: a closing fence deleted alone turns
  the rest of the file into code. The reply shows the line.
- An id read under one grammar taken for another node after a rename and a return to an earlier
  text, or after a move outside the core: closed in part 4 (the bullet on ids above).
- After a change of language, an id that comes out identical from scratch still works, as nothing
  in it differs. Mostly it names the same node: the file's own node over the same text, when both
  names give the file only that one. But a node with a twin, one of the same kind and text, can be
  taken for the twin when the other language has another number of nodes before them. The text
  `[x]` and three lines `# a` is clean in TOML and in YAML, and `5@1b3636f4.b936396c` is the
  comment on line 3 in `a.toml` and the one on line 2 in `a.yaml`. With that old id, `read_node`
  answers line 2, `insert_node` after it puts the text at line 3 and not below it, and
  `delete_node` deletes line 2. Kind and text are always those of the node that was read; only the
  place is wrong. It was seen with TOML and YAML only.
- **Only the first line of a new text is indented for you.** Every later line stands as given, so
  it must carry the indent it is to have in the file: after `      - name: b`, the right text is
  `- name: c` and `        run: z`. In YAML a text that lands outside its place is refused (above);
  a wrong indent inside the text is not always refused. A key put in the item before it is not
  seen, and `docs:` with `  runs-on: x` below it, put beside the pair `conventions:`, lands as
  two neighbours at one column, with a clean parse. The reply lists three new nodes where one was
  meant: compare the list and the text as it landed with what you meant (the tools say so).
- A YAML node with a comment after it on its line cannot be replaced by a text that ends in a
  comment or a block scalar: the comment stays on that line, and would be more of either. Replace
  the block around both.
- When only the key of a YAML pair with no value is replaced, a text that ends in a comment or a
  block scalar takes the `:` after the key into it, with no refusal. In `volumes:` and `  data:`,
  the key `data` replaced by `cache # note` leaves `volumes` with the word `cache`. Replace the
  pair.
- In JSON, a new last member and the deletion of the last one are refused as a parse error. Put
  the new member before the last one, with its comma, or replace the object.
- A YAML file that ends in a block scalar with no line end gets the end of its last line when text
  is put after it. New text of several lines with `\n` put into a file with `\r\n` keeps its own
  line ends.
- The YAML grammar reads the lines after `- > # note` that start with `#` as comments, where YAML
  reads them as text.

### 5.12 The tools, the command line and the protocol

| tool | arguments | calls |
|---|---|---|
| `insert_node` | `file`, `text`, and one of `before` or `after` | `workspace::insert_node` |
| `delete_node` | `file`, `node` | `workspace::delete_node` |
| `create_file` | `file`, `text` | `workspace::create_file` |
| `delete_file` | `file`, `node` | `workspace::delete_file` |
| `rename_file` | `file`, `to` | `workspace::rename_file` |

With the five of today that is ten. Every argument has a short description in the tool's schema,
as now. A call with both `before` and `after`, or neither, is refused and told to give one; one of
the two given as `null` or `""` counts as left out, since an agent fills in every argument. The
instructions sent at `initialize` gain three lines: new code goes in with `insert_node` beside a
node, or `create_file`; a delete names the id that was read; a new file is not on the disk until
`save_file`. Part 3 adds a fourth: the tools work on Rust, TOML, Markdown, JSON and YAML files, and
a file of any other kind is one node. The description of the argument `kind` still says "such as
function_item"; the instructions also name `section` and `pair`.

At the command line, with the text on standard input where there is one:

```
sorcerer-ide insert <file> --after <node>      (or --before <node>)
sorcerer-ide delete <file> <node>
sorcerer-ide create <file>
sorcerer-ide delete-file <file> <node>
sorcerer-ide rename <file> <to>
```

`create` and `insert` take standard input exactly; only `replace` drops one final line end.

Each is one new request and reply in `protocol`'s messages, mapped by hand as the others are,
and one more arm in `cli`'s two queries. The author is `person` at the command line and
`session n` through a tool.

The three new refusals, in the words a person or an agent reads:

- `AlreadyThere`: "there is already a file at tests/system_clock.rs."
- `SharesALine`: "the node shares its line with other code. Replace the node around it,
  59@f5742195.64daec3f, instead."
- `NothingBesideTheRoot`: "nothing can be put beside a file's root, or deleted in its place. Give a
  node inside it; to change the whole file, replace the file's own node; to delete the file, use
  `delete_file`." (`delete-file` at the command line.)
- `ChangesANodeBeside` (part 3, wire name `changes_a_node_beside`): "the change would make a line
  beside it part of another node, 59@f5742195.64daec3f, and change its value. Replace a node
  around both instead." It is given for YAML only (5.11).
- `LandsElsewhere` (part 4, wire name `lands_elsewhere`): "part of the text would land outside the
  place you gave: in this file the indent of a line says what it is part of. The first line starts
  at column 7; give every later line the indent it is to have in the file. If the first line itself
  belongs elsewhere, put the text beside a node that it is to stand with, or replace a node around
  the place." For a text of one line: "the text would land outside the place you gave: in this file
  the indent of a line says what it is part of, and at column 3 this line would be part of another
  node, or take in the lines below it. Put it beside a node that it is to stand with, or replace a
  node around the place." The column counts characters, from 1.
- `ReadAgain` has one more reason (part 4), for an id whose hash is not that of its node in the
  version it names: "the id names no node of the file as it was then".
- `NodeInsideTheFile`: "that node is inside tests/clock.rs. To delete the node, use `delete_node`;
  to delete the file, give its own node: call `nodes` with kind `file`."

Two words change in the older texts, since a delete has no new text and an edit that is refused
does nothing: "the new text would leave the file with a parse error" becomes "the change would
leave the file with a parse error", and to an agent "changed on disk since it was opened, so it
was not saved" becomes "…, so nothing was done".

An empty text, for an insert and a replace alike, is refused by the tools as "the new text is
empty. Nothing was changed." The command line says "the new text is empty."

### 5.13 Switching Edit and Write off

The last part changes the repository, not the core.

- A committed `.claude/settings.json` holds `{"permissions": {"deny": ["Edit(/**)"]}}`. Claude
  Code applies an Edit rule to every tool that edits files (Edit, Write and the notebook edit),
  and `/` is the folder the session was started in. Paths outside it stay writable, so a
  session's own notes are untouched. Tried with Claude Code 2.1.337 (Haiku, print mode): a new
  file, a tracked file, a file in `.github/` and one in `.claude/` are all refused, as is the
  same in a subagent, and a file outside the clone is written. The refusal reads "Permission to
  edit <path> has been denied." or "File is in a directory that is denied by your permission
  settings."
- **The rule works only for a session started at the repository's root.** Started in `src/` or
  above the root, Claude Code does not read the project's settings at all, and no rule can help
  there; so `CLAUDE.md` and `CONTRIBUTING.md` say to start at the root. A rule in
  `.claude/settings.local.json` cannot switch it off (deny wins over allow); a person empties
  `.claude/settings.json` in their copy for a while.
- The section "Changing code through the core" of `CLAUDE.md` is rewritten: every change to a
  file is made with the tools; save before running `cargo`; the generators (`spellbook new`,
  `spellbook sync`) and `cargo fmt` are run from the shell and are the only things that write
  files there; after one of them has run, list a file's nodes again before changing it. (With the
  rule on, those three still write, and so does `git checkout -- <file>`, which the section forbids
  in words.)
- `CONTRIBUTING.md` says what a contributor working with an agent needs: the program installed
  (`cargo install --path .`) and a core serving (`sorcerer-ide serve`). With no core serving,
  the agent has no way to change a file, and says so.

What this does not close, and is accepted for now: a shell can write a file; a Git worktree is a
second folder and needs a core of its own; subagents share their parent's session (the rule binds
them too).

## 6. Dependencies

Four grammar crates, each under the MIT licence: `tree-sitter-toml-ng` 0.7.0, `tree-sitter-md`
0.5.4, `tree-sitter-json` 0.24.8, `tree-sitter-yaml` 0.7.2 (the latest versions on 2026-12-24).
All four work with the `tree-sitter` 0.27 in use (the experiment in section 5.11). Nothing else
was added.

## 7. Tests

At the service level, as the rest: a workspace built with `in_memory()`, driven through its
commands and queries.

- The example of section 2, step by step, with its versions, node numbers, lines and byte
  counts as the expected values. The four versions of `tests/clock.rs` are kept as fixtures.
- For each command, each refusal of its section, and that a refused command changes nothing.
- The lead: each row of the examples in 5.2; a blank line ends it; an inner doc comment is not
  in it; a leading node has none.
- Spacing: an insert between two siblings, at each end, and beside an only child; a delete in
  each of those places; an indented unit (a method in an `impl`).
- Ids after an edit: after an insert or a delete, an id held on a node outside the edit is
  followed for certain and still accepted by `replace_node`; an id held on a node around the
  edit is followed for certain and refused as changed.
- Separators: a variant added to an enum and a field deleted from a struct, each with its
  comma; the last member of a JSON object refused for the parse.
- A property test: for a random unit that stands on its own lines in a real file, deleting it
  and inserting its text back beside the neighbour it had gives the same lines of code in the
  same order, with no blank line doubled and none at the start or end of a block. (Blank lines
  need not come back exactly: a first sibling put back joins the one below it.)
- The disk, on a real folder: a new file's folders are made; a save never writes over a file
  that appeared; a rename never replaces a file; a new path through a link is refused; a
  case-only rename works.
- `tool_server`, `protocol` and `cli`: each new tool and request reaches its command and shows
  its reply and its refusals; the whole program, once, for the example.
- One measurement, kept with the others: `insert_node` and `delete_node` on `src/kernel/kept.rs`
  (1,172 lines, 6,320 nodes), through a tool call. Part 3 adds `nodes`, `insert_node` and
  `delete_node` on `docs/architecture.md`.
- Part 3: the trees of the four languages (`tests/workspace_languages.rs`); the edits in each,
  with `\r\n` line ends and a property test over the repository's own files
  (`tests/workspace_languages_edits.rs`); ids across a rename (`tests/workspace_rename.rs`); an
  agent that changes a table and a manifest through the running program (`tests/program.rs`).

No test calls a model. The runs with a real Claude Code are done by hand (section 8).

## 8. The four parts, and what can be run at the end of each

Each part has its own plan, written when the part before it is merged, and ends with a hand run
by the maintainer.

1. **`create_file` and `insert_node`**, with the lead and the spacing rules, the disk's three
   states and new folders. Hand run: steps 1 and 2 of the example from a Claude Code session,
   then `save_file` and `cargo test`.
2. **`delete_node`, `delete_file` and `rename_file`.** Hand run: the whole example.
3. **The four grammars**, after the experiment. **Built.** Hand run: ask a session to add a row
   to a table in a Markdown file and a dependency to `Cargo.toml`, with the tools only. The hand
   runs of parts 1 to 3 are put off until the IDE is in daily use; the report of part 3 has a
   place for it.
4. **Switching off.** **Built.** Hand run (put off with the others): the example again in an
   interactive Claude Code, with Edit and Write denied, and one task of real work on this
   repository done the same way.

## 9. Calls made by the author, open to overrule

Decided by the maintainer: the scope (4.1), small separate tools (4.2), and that a lead goes
with its node (4.3). They saw and accepted in outline: unsaved text and never unsaved names (4.4),
real grammars for four languages (4.5), a rename keeping ids, and the four parts.

The author's calls since then, each a change or an addition to what they saw:

0. **A separator may follow a unit on its last line** (5.3), so that an enum's variant and a
   struct's field can be inserted and deleted. Found by the review; without it the commonest
   small additions would each be a whole-node replace. It adds one fact for the parser port to
   answer.
1. **No `inside`.** It was in the outline. An empty container is small, so it is replaced whole;
   leaving `inside` out avoids a rule about how deep to indent.
2. **`delete_file` takes the file node's id and is not stopped by unsaved edits.** The outline
   said it would be refused while the file had unsaved edits. But then a session could never
   remove a file it had just made by mistake (a session cannot discard), and a delete with no
   id would be the one edit that removes text nobody has shown they read.
3. **`rename_file` is not stopped by unsaved edits either.** The outline said refused. Nothing
   is lost by a rename: the edits stay unsaved under the new name.
4. **`insert_node` accepts a node whose text has changed**, and refuses one that is gone or
   guessed.
5. **Insert and delete work in whole lines**, and refuse a node that shares its line.
6. **Spacing**: the blank-line rules of 5.3 (an inserted unit joins the one it was put beside);
   the first line indented by the core, the rest as given; white space at the ends of the text
   dropped.
7. **`create_file` refuses text that does not parse**, and allows empty text. Saving a new file
   can never replace a file that appeared at its path.
8. **Empty folders are left alone.**
9. **A case-only rename is allowed.**
10. **Which kinds lead** (the table in 5.2), and that the parser port answers it.
11. **Three new events and three new refusals**, with the names given.
12. **The names at the command line**: `insert`, `delete`, `create`, `delete-file`, `rename`.
13. **Markdown's nodes are blocks only.**

Calls made while building part 2:

14. **A comment after a node on its line is the node's** (5.2), and a doc comment there is not: it
    belongs to the next item, so `a: u8, /// about b` still shares its line.
15. **A node that is all of its parent stands for it**, for insert and delete alike (5.2). This
    changed part 1's insert for such nodes.
16. **`delete_file` refuses the id of a node inside the file** (5.7).
17. **A rename is a link, then a removal**, not an empty file renamed over (5.9). The plan's first
    way lost files to a program racing it; the report gives the numbers.
18. **A rename keeps the steps when the new name is of the same language, and starts again when it
    is of another one** (5.8), even if the nodes are equal. The maintainer's rule, from part 4; it
    was "when the text gives the same nodes".
19. **A change of case is for the file's own name only** (5.8).
20. **A file that is not UTF-8 cannot be renamed** (5.8).
21. **A deleted last line leaves the file with a line end** (5.3).
22. **The words of refusals** (5.12).

Calls made while building part 3:

23. **A node ends at its last character that is not white space**, in every language but Rust
    (5.11, decision 1).
24. **A comment is moved to the node it is written beside**, in the adapter, and not by a second
    rule for leads in the domain (5.11, decision 2).
25. **Wrapper nodes are left out** (5.11, decision 3).
26. **At least one blank line beside a Markdown block**, but for the lines of a list, a table and
    a code block (5.11, decision 4).
27. **An id read before a rename to another language is refused**, by its hash (5.11, decision 5).
    In part 3 such a rename opened a file that was not open; from part 4 it does not (5.8).
28. **A Markdown comment leads nothing** (5.11, decision 6).
29. **Containers keep their id through an edit at their edge** (5.3). Not in the plan: found when
    adding a dependency took away the id of `[dependencies]`. Rust keeps its way of editing.
30. **A YAML text that may open more than 140 blocks inside one another has one node** (5.11), since
    the grammar's scanner aborts the process at 254.
31. **A YAML file with a blank line that belongs to a block scalar has one node** (5.11), and an
    edit that would make one is refused.
32. **`ChangesANodeBeside`** (5.12): a YAML edit that gives a value beside it another text is
    refused with words of its own, since "parse error" would be untrue.
33. **The least gap goes on both sides of the new text**, by the kind of the node named (5.11).

Calls made while building part 4:

34. **YAML that lands outside the place given is refused**, and never indented for its author
(5.11).
    The place is judged by what stands together before and after, not by the ids of the blocks.
35. **An item put after a pair is refused**, though it would land in the list or the empty value
that
    the pair ends with: a step meant for the list around the pair would go astray (5.11).
36. **`ChangesANodeBeside` is checked on a replace too**, and is the answer when both apply (5.11).
37. **The deny rule is `Edit(/**)`**, with no hook (5.13). The forms `Edit(//**/repo/**)` and
    others did not help a session started below the root, which reads no settings.
38. **With no core serving, the agent is told to say so and ask for `sorcerer-ide serve`**, and
    not to write the file another way (`CLAUDE.md`).

## 10. Left to the builder

- The names and shapes of the request and reply types, and how the three disk states are
  written.
- How the parser port says which kinds lead, and how the grammars are chosen by file name.
- How `rename` avoids replacing a file on each system, and how a case-only rename is done.
- How the text of each reply is laid out, within what section 2 shows.
- How the domain code is split into files, under the repository's rules.
- Whether the open issues that touch the same code (#2, #5, #9) are closed on the way. None is
  in scope unless the work makes it free. In part 1 none came free, and none was touched.
