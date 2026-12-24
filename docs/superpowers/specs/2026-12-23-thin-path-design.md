# One thin path through every layer

2026-12-23. Status: **approved 2026-12-23.** Build step 3.

## 1. Why

The kernel is built: text, the tree, node ids and `carry`. Nothing uses it yet. No feature
exists, nothing is injected, and the program prints its name and stops.

This step builds the narrowest thing that goes through every layer: from a command typed in a
terminal, over a socket, through a message, into a command of a feature, through a port, to the
disk, and back. It does four things to code: open a repository, read a node, change it, save it.

It is thin on purpose. Its job is to prove the shape before anything is built on it:

- a feature with commands, queries, ports and injected adapters (`workspace`);
- a way in that holds no rule of its own (`protocol`);
- service-level tests that drive a feature as a client would;
- the check that keeps a write from resting on stale knowledge: a change names the node it
  read, and is refused when that node is no longer what the author saw. It is good practice
  more than a foundation: it makes sure an agent has an up-to-date view of the code it edits.

The next step puts an agent on the same path. An agent reads a node, thinks for a minute, and
sends a change. In that minute a person or another agent may have changed the file. This step
decides what happens then.

## 2. The example

Every example uses a file of this repository, `src/platform/adapters/fixed_clock.rs`: 38 lines,
1,046 bytes. Parsed with the tree-sitter Rust grammar it has 116 nodes. It is called
**version A**; its version (the hash of its text) starts `5613ed51`.

```
27  impl FixedClock {
28      /// A clock that always says `time`.
29      pub fn at(time: SystemTime) -> Self {
30          Self { time }
31      }
32  }
33
34  impl Clock for FixedClock {
35      fn now(&self) -> SystemTime {
36          self.time
37      }
38  }
```

The nodes the examples name:

| position | kind | lines | bytes | hash starts |
|---|---|---|---|---|
| 0 | `file` | 1–38 | 0–1046 | `d254806c` |
| 75 | `struct_item` (`FixedClock`) | 23–25 | 777–824 | `0eaa1791` |
| 82 | `impl_item` (`impl FixedClock`) | 27–32 | 826–956 | `66079ecd` |
| 88 | `function_item` (`at`) | 29–31 | 889–954 | `a1c689ce` |
| 102 | `impl_item` (`impl Clock for FixedClock`) | 34–38 | 958–1045 | `c0344e9f` |
| 106 | `function_item` (`now`) | 35–37 | 990–1043 | `76887934` |

The whole path, as typed:

```
$ sorcerer-ide serve
serving this repository; stop with `sorcerer-ide stop`

$ sorcerer-ide nodes src/platform/adapters/fixed_clock.rs --kind function_item
 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {
106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {

$ sorcerer-ide read src/platform/adapters/fixed_clock.rs 106@5613ed51.76887934
fn now(&self) -> SystemTime {
        self.time
    }

$ sorcerer-ide replace src/platform/adapters/fixed_clock.rs 106@5613ed51.76887934 < new_now.rs
changed, not saved. The node is now 106@….…

$ sorcerer-ide save src/platform/adapters/fixed_clock.rs
saved src/platform/adapters/fixed_clock.rs
```

`106@5613ed51.76887934` is a kernel node id written short: position 106, in the version that
starts `5613ed51`, with the node hash that starts `76887934`. The file's path goes beside it,
because a kernel id does not say which file it is in.

## 3. Goals, non-goals, anti-goals

**Goals**

- The session above works on this repository, from a second terminal while `serve` runs.
- `workspace` is the single place where code changes. It checks every change against what its
  author read.
- `protocol` maps each message to one command or one query and adds nothing.
- Each feature is tested through its commands and queries with in-memory doubles.
- The layout, the rules and the generators from the bootstrap hold up, or are corrected where
  they do not. Each correction is written down.

**Non-goals** (each belongs to a later step)

- Search, definitions and a code index. A node is found by listing a file's nodes.
- Creating and deleting nodes. This step replaces a node's text. (Step 4.)
- Agents, sessions and the tool server. (Step 4.)
- The buffer, the window and typing. (Step 5.)
- History, undo, and ids that outlive the running core. (Step 6.)
- Watching the disk. The disk is looked at when a file is touched.
- Merging unsaved edits with a change on disk.
- Languages other than Rust. Any other file is one node.
- A database. Nothing is stored except the files themselves.
- Windows. `serve` and the client are built for Unix; the rest still compiles and is tested
  there.

**Anti-goals**

- A change applied to a node its author did not see. When in doubt, refuse and say why.
- A guess treated as a fact. A node paired only by a diff is not good enough to accept a change.
- A rule in `protocol` or `cli`. If either can refuse something `workspace` would accept, the
  rule is in the wrong place.
- Unsaved work lost without a word. Stopping the core with unsaved edits needs to be asked for.

## 4. Approaches

### 4.1 Where unsaved code lives

`replace` and `save` are separate. Between them the changed text exists only in memory.

- **A long-running core, the command line as its client.** `sorcerer-ide serve` holds the open
  files; every other subcommand sends one message over a socket and prints the reply. **Chosen.**
  It is the shape every later client needs: the window, and an agent's tool calls.
- **Each call does its work in its own process.** Simpler, but unsaved text would have to be
  written somewhere between calls, and it proves nothing about `protocol`.

### 4.2 What "changed since the author read it" means

The author read `now` as `106@5613ed51.76887934`. Before their change arrives, the file moves.

- **Refuse when the file changed at all.** Easy, and useless once two authors work in one file:
  an unrelated edit forty lines up refuses the change.
- **Refuse when the node changed.** Carry the id forward through each change since, and accept
  when the node it lands on has the same hash. **Chosen**, with one tightening: when any step on
  the way was a guess, refuse (section 5.4).
- **Accept on an equal hash even through a guess.** Fewer refusals after `git pull`, but two
  equal nodes (two identical tests) can be swapped by a diff, and the change would land on the
  wrong one. Refusing costs the author one more read.

### 4.3 Where commands are put in order

- **One lock inside `workspace`.** A command holds it from start to end, so commands run one at
  a time. The open files are a value that a command replaces whole when it ends; a query copies
  the reference to the current value and works from that, so it never waits for a command and
  never sees one half done. **Chosen** for this step.
- **A queue that every way in posts to.** This is the answer once a second feature listens for
  events (`history`, step 6). It is not built now: with one feature and no listener there is
  nothing for it to order that the lock does not.

### 4.4 What crosses the socket

- **`protocol` has its own message types, mapped by hand** to the requests of `workspace`.
  **Chosen.** `workspace` does not learn that a wire exists, and the encoding is one adapter.
- **Put the wire format on `workspace`'s request types.** Less code, but every feature's types
  become part of the wire, and changing one breaks clients.

## 5. Design

### 5.1 The pieces

```
  terminal
     |  arguments
    cli            reads the arguments, makes one message, turns the reply into text
     |
  protocol         messages; each maps to one command or query of workspace
     |             (the socket and the JSON are its adapter)
  workspace        the open files, the version check, save
     |  ports: files on disk, the parser
   kernel          text, tree, node ids, carry
```

`src/main.rs` stays the composition root. It reads the program's arguments, asks `cli` what was
meant, builds the features with `real()`, and either serves or sends one message and prints the
reply.

`cli` is a new top-level folder. It has no ports: it turns arguments into a message and a reply
into text, and both are queries. Printing is done by `src/main.rs`.

### 5.2 `workspace`: what it holds

For each open file:

- the text now, and its tree;
- the version the disk had when the core last looked (so "unsaved" means the two differ);
- the steps since the file was opened: for each change, the kernel's map from the tree before to
  the tree after.

A file is opened by the first **command** that touches it. A query never opens one: it changes
nothing. A query about a file that is not open reads the disk, parses, and answers. The answer's
ids are still good for a later command, because an id is worked out from the text and never
stored: the command opens the same text and finds the same ids.

The open files sit in the feature's struct beside its ports, behind the lock of section 4.3.
The struct today has one field per port; this adds a field that is state. The rules allow it (a
lock is not I/O) and the documents are brought in step.

**Ports**

- *Files*: read a file's bytes, write them, say whether a path exists. The real adapter is the
  disk under the repository's root. The double is a map in memory, which a test can also change
  "behind the workspace's back" to play an outside change.
- *Parser*: given a path and a text, the spans of its nodes and whether the parse was clean.
  The adapter uses tree-sitter: the Rust grammar for `.rs`, and no spans for anything else.
  It keeps named nodes only, as the kernel's tests do. Parsing touches nothing outside the
  process, so `in_memory()` uses the same adapter.

**Paths.** A file is named by its path from the repository's root, with `/` between parts. A
path that leaves the root, or goes into `.git`, is refused. A file that is not UTF-8 is refused.

**The root.** `serve` takes a folder (by default the current one) and walks up to the nearest
folder holding `.git`. No Git is read beyond that. The walk is I/O, so an adapter does it.

### 5.3 Commands and queries of `workspace`

| | name | what it does |
|---|---|---|
| query | `nodes` | the nodes of a file: id, kind, lines, first line of text; may be narrowed by kind or by lines |
| query | `read_node` | the text of one node, and its id in the current version |
| query | `unsaved_files` | each open file with unsaved edits, and whether its disk copy has moved |
| command | `replace_node` | replace one node's text |
| command | `save_file` | write one file, or every file with unsaved edits |
| command | `discard_edits` | drop a file's unsaved edits and take the disk's text |

Every command takes the author. In this step the only author is "a person"; step 4 adds an
agent's session. Every command returns what happened as events (`file changed`, with the old and
new versions and the author; `file saved`). In this step they go back in the reply and nowhere
else.

### 5.4 The version check

This is `replace_node`, on the example. Three authors hold the id of `now` they read in version
A: `106@5613ed51.76887934`.

**The rule.** Carry the id forward, one step at a time, to the current version. Then, in this
order:

1. it carries to nothing: refused, "the node is gone";
2. the node it lands on has another hash: refused, "the node changed since you read it", with
   that node's current text and id;
3. any step on the way was a guess: refused, "list the file's nodes again (`nodes <file>`) for a
   fresh id";
4. otherwise the change is made.

A guess is a guess wherever it came from: a diff of the disk, or the diff inside a node that
someone replaced through the editor.

**The node moved but did not change: accepted.** Before the first author's change arrives,
someone else replaces `at` (node 88) through the editor, renaming its parameter:

```
pub fn at(instant: SystemTime) -> Self {
        Self { time: instant }
    }
```

The file is version B (`ffe55842`, 1,058 bytes, 117 nodes). Only bytes 889–954 were diffed, the
old `at`. `now` lies outside them: it is at position 107, bytes 1002–1055, and the kernel pairs
106 with 107, exact. The first author's change arrives with the A id:

1. Find version `5613ed51` among the file's steps. It is one step back.
2. Carry position 106 forward: 107, exact.
3. The hash of node 107 is `76887934`, the id's. No step was a guess. Accept.
4. Replace bytes 1002–1055 with the new text (a comment line added, 79 bytes). The result must
   parse cleanly.
5. The file is version C (`76b554dc`, 1,084 bytes, 118 nodes). The reply gives the node's id in
   C, `107@76b554dc.89d5d34a`, so the author can go on without reading again.

**The node changed: refused.** The second author's change arrives with the same A id. Carried
forward it lands on node 107 of version C, whose hash is `89d5d34a`, not `76887934`. Refused:
"the node changed since you read it", with the node's current text and id in the reply.

**A step was a guess: refused.** Back at version A, with nothing unsaved. This time the same
rename of `at` arrives from outside: a formatter or `git checkout` rewrites the file on disk
(version D, `9ae981a5`, 1,061 bytes, 117 nodes). Nobody saw which bytes went where, so the
workspace takes the disk's text as a diff of the whole file, and the kernel marks every pair
across it guessed, including `now` (106 to 107), whose hash is unchanged. The third author's
change is refused: "the file changed outside the editor; list the file's nodes again (`nodes
<file>`) for a fresh id."

After an outside change, then, every id held on that file needs a fresh id from `nodes`. This is
the simple rule. A finer one (trust what lies outside the lines that changed) is a kernel question
and is not taken here.

**Other refusals**

- The id's version is not among the file's steps (it is from before the core started, or the
  steps were trimmed): "read again".
- `read_node` follows an id as `replace_node` does, but answers a node that changed with its
  text now and its new id. It refuses an id followed through a guess, whatever the node's hash,
  so after a guess the way on is `nodes`, never `read`.
- The new text leaves the file with a parse error where it was clean before. For example,
  replacing `now` with its text less the closing `}`. Nothing is changed.
- The new text is empty.

**After a change.** The kernel pairs the replaced node, and the nodes inside it, by a diff
confined to that node, so those pairs are guessed. In the first case, an id of `at` read in
version A lands on a node with another hash (`2c39dbb5`, not `a1c689ce`) and is refused as
changed; an id of something inside `at` whose text did not change is refused with "read again".
Ids outside the replaced node carry exactly: the struct `FixedClock` (75) stays 75, exact,
through both replaces.

The id in the reply is in the newest version, so no step lies between it and the text. It names
the node the kernel paired with the one replaced. When the new text is not one node of the same
kind (a function replaced by two), the old node may pair with nothing: the change is still
made, and the reply says the node is gone and gives no id.

**A file that does not parse** (it arrived broken from disk) has one nameable node: the file,
position 0. It can be read and replaced whole. A broken version ends the chain of steps: ids
from before it are refused.

**How many steps are kept.** The last 256 per file. An id older than that is refused with "read
again".

### 5.5 The disk

There is no watcher. Each command that touches an open file first reads its bytes from disk.

- **Disk is as last seen.** Go on.
- **Disk moved, nothing unsaved.** Take the disk's text as one diffed change (the third case
  above), then go on with the command.
- **Disk moved, edits unsaved.** `replace_node` goes on: it works on the text in memory.
  `save_file` refuses: "the file changed on disk since it was opened". `discard_edits` takes the
  disk's text. Merging the two is later work.
- **File deleted on disk.** With nothing unsaved the file is closed and the command fails with
  "no such file". With edits unsaved it is treated as "disk moved".

A query on an open file answers from memory when the file has unsaved edits, and from the disk
when it has none, without changing what is held.

**One file, one spelling** (added by the fix wave, ruling R11). Every command and query first
asks the disk for the file's own spelling, its path under the root with links followed and each
name in the case the disk holds. Any other spelling is refused, naming the right one: on macOS,
`src/A.rs` for `src/a.rs`, or a link `src/b.rs` to `a.rs`. A link out of the root or into `.git`
is refused as that path typed would be. So two open files are never one file on the disk.

`save_file` writes the whole file by writing a new file beside it and renaming it over the old
one, so a crash never leaves half a file. The new file gets the old one's permissions (a script
stays runnable) and is forced to the disk before the rename (fix wave, I1).

### 5.6 `protocol`

One message is one request and gets one reply. The requests are the six rows of section 5.3,
plus `stop`. A reply is the outcome, or a refusal with its reason and whatever the author needs
to go on (for a changed node: its current text and id).

`protocol` has two commands:

- `serve`: take connections until told to stop; for each request, call the matching command or
  query of `workspace` and send back the reply;
- `send`: as a client, send one request to the running core and return its reply.

and the single function both rest on, which turns one request into one reply. The tests drive
that function with an in-memory `workspace` and no socket.

The message types are plain data. The socket and the encoding are the adapter of one port ("the
link to clients"), so another encoding is another adapter:

- a Unix socket; one connection per request; a thread per connection;
- one JSON object per line. For example:

```
{"ask":"read_node","file":"src/platform/adapters/fixed_clock.rs",
 "node":{"position":106,"version":"5613ed51","hash":"76887934"}}

{"ok":{"node_text":{"text":"fn now(&self) -> SystemTime {\n        self.time\n    }",
 "node":{"position":106,"version":"5613ed51abcf9b64049bfbf8309a7715",
         "hash":"7688793463fd3c2471600ef9466c8913"},"lines":[35,37]}}}
```

A version or a hash may be sent as its first 8 or more hex digits. `workspace` matches by that
start; a start that fits two of a file's versions is refused. Replies always carry all 32.

**Where the socket is.** In a folder only the user can read, under the system's runtime or
temporary folder, in a file named by a hash of the repository's root. (A path under `.git` can
pass the 104-byte limit on socket paths.) A second `serve` on the same repository finds the
first one answering and refuses to start. A socket file nobody answers is removed and replaced.

**Stopping.** `stop` is refused while any file has unsaved edits, and lists them. `stop
--discard` stops anyway. Ctrl-C on `serve` ends the process at once and prints nothing:
`stop` is the way to stop without losing work.

### 5.7 `cli`

```
sorcerer-ide serve [folder]
sorcerer-ide stop [--discard]
sorcerer-ide status
sorcerer-ide nodes <file> [--kind <kind>] [--lines <from>-<to>]
sorcerer-ide read <file> <node>
sorcerer-ide replace <file> <node>        new text on standard input
sorcerer-ide save [<file>]
sorcerer-ide discard <file>
```

A file is given as you would type it from where you stand; `cli` makes it a path from the root.
`replace` takes the new text from standard input and drops one final line break, since a node's
text does not end with one. A refusal is printed in plain words and the program ends with a
non-zero status. When no core is running the client says so and how to start one.

## 6. Dependencies

Added: `tree-sitter` and `tree-sitter-rust` (today used only by the tests, now by the program;
both MIT),
`serde` and `serde_json` (MIT or Apache-2.0), `clap` (MIT or Apache-2.0). The licences are
checked again when they are added. No async runtime, and no crate for signals.

The kernel may gain small pure functions this step needs, such as reading a version or a hash
from hex digits and comparing one with a start of 8 or more digits. Each is listed in the plan.
The steps are kept as the kernel's maps, one per change, walked with `new_of`; the weakest
evidence on the way is the answer's.

## 7. Tests

Service level, with `in_memory()`, each a few lines of the example:

- the three cases of section 5.4, with the numbers given there;
- each refusal of section 5.4, and that a refused change leaves the text as it was;
- ids outside a replaced node still work; an id inside it is refused;
- each row of section 5.5, with the test changing the in-memory disk between calls;
- a query opens nothing: after `nodes` and `read_node` alone, `unsaved_files` is empty and a
  disk change is simply seen;
- save, then the disk holds the new bytes and nothing is unsaved;
- `protocol`: each request reaches its command or query and each refusal comes back with its
  reason; a request `workspace` would accept is never refused by `protocol`;
- `cli`: each line of section 5.7 becomes the right request; each reply becomes its text.

The real adapters (the disk, the socket with its JSON) each get a small test of their own that
uses a temporary folder. These are the only tests that touch the disk. The socket test is
Unix-only.

## 8. What you can run at the end

The session of section 2, on this repository, and the two refusals: run `replace` twice with
the same id (the second is refused, with the current text), and edit the file in another editor
between a `read` and a `replace` (refused, "read the node again").

One measurement is recorded: the time of `read` from the command line, from start to printed
text.

## 9. Calls made by the author, open to overrule

- The short form of an id needs both starts, `106@5613ed51.76887934`, not `106@5613ed51` alone:
  the node's hash is what the check compares.
- A query never opens a file (section 5.2), so the rule "a query changes nothing" has no
  exception for caches.
- The open files are a field of the feature's struct, not a port.
- A broken parse ends the chain of steps, though the kernel could join across it.
- 256 steps kept per file.
- `in_memory()` uses the real parser.
- `cli` has no ports, and `src/main.rs` prints.
- `discard_edits` is in this step, so a refused save is not a dead end.
- An empty replacement is refused: deleting a node is step 4's.
- The order of the refusals in section 5.4: gone, then changed, then guessed.
- Ctrl-C prints nothing.
- The comparison with a code index on a real repository's history, which the kernel design
  placed in this step, moves to the step that brings search in.
- The kernel's open question on a faster node hash stays open: this step stores no id.

## 10. Left to the builder

- The names and exact shapes of the types, the events and the refusals.
- How a test is handed the in-memory disk so it can change it.
- How the message types are made reachable from `cli` while `internals/` stays private.
- Where the one function that names the socket's place lives, so both ends agree.
- How long a client waits for a reply before saying the core does not answer.
- Bringing `docs/architecture.md`, `CLAUDE.md`, `rules.toml` and `scry.toml` in step: the `cli`
  folder, `workspace` as built, the state field, the lock.
- Each gap found in the generators or in `spellbook check` is noted, not worked around.
