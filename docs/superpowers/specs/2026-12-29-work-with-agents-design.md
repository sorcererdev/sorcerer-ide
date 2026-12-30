# Work with agents: design

Issues #40 and #41. Status: the model, the panel and the six choices of #40 were approved on 2026-12-29. What is
marked **My choice** is not yet looked at. All of section 2 is mine: only its being there was asked.

## What it is for

An agent's change is in the code as soon as it is made, and nothing says what changed or takes it back. A task
is given in a terminal, away from the code it is about. After this milestone a person gives a task from the
cursor, sees what each agent changed, and accepts or rejects it, without leaving the window.

**Goals:** no text is lost; no change by an agent goes unshown; no key waits for the review.\
**Not in it:** review by line, alternatives, replay, comments, test results, a chat, an answer to a running
agent, tasks kept over a restart, and the buffer with blocks for planning and dispatching tasks.

## 1. Review what agents changed (#40)

### What is seen
```
to review: 4 changes by 2 agents                    the code changed since: g reads it again
▾ session 2  claude-code  14:05
    ▸ fn now                      fixed_clock.rs  35-38   +2 -1
    ▾ fn at                       fixed_clock.rs  28-31   +1 -1
        29 -     pub fn at(time: SystemTime) -> Self {
        29 +     pub fn at(instant: SystemTime) -> Self {
    ▸ new file                    src/platform/ports/timer.rs   +40
    ▸ the rest of the file        Cargo.toml  12-13   +1 -1
▾ sessions 1 and 2
    ▸ struct FixedClock           fixed_clock.rs  7-25    +2 -2
```

- `space r` opens it over the whole window. `j` `k` move by row, `tab` opens or closes a row, which shows
  each hunk's old lines with `-` and its new lines with `+`. `a` accepts, `x` rejects, `enter` goes to the
  code, `q` closes. On a header `a` and `x` take every row below it. **As built:** with a mapping that has no layer for
  the open panel it does not open, as no key could close it, and the status row says so.
- **My choice:** `g` reads the list again; `u` and `ctrl-r` work as in the code, and the status row names
  the files they changed. `a` or `x` on a header, and `x` on a new file, ask `y/n` first, as `space d` does.
  A window that starts again kept nothing: the bars come with the document, and the list is read.
- `enter` puts the cursor on the row's first line to review, in the block that shows it; where none does it
  adds the definition, or the file, at the bottom first.
- In the code a bar `▌` in the left margin marks each line not reviewed, and `] c` and `[ c` go to the next
  and the last hunk of the document. **My choice:** where lines were only taken out, the line below has `▔`
  there, and the status row ends with `5 to review`. **As built:** where no block shows the line below, as at the end
  of a file, the last line above has the stroke at its bottom.

### The model
**The reviewed text of a file is its live text with each hunk turned back. A hunk is a run of whole lines
that agents put there and no person has reviewed (its new lines, maybe none), the reviewed lines they stand
for (its old lines, maybe none), and the agents' names.** Outside the hunks the two texts are the same lines.
So the core keeps the approved second text as its differences: 60,000 lines with 3 changed lines cost 3
hunks. Every change to the file moves the hunks, by one of these rules:

1. **An agent's change.** The lines it touches, and the hunks they are in or border, become one hunk. Its old
   lines are theirs, and the reviewed lines among those touched; its new lines are what stands there now; it
   has all their names. Equal lines at its two ends are cut off, and a hunk with nothing left is none.
2. **A person's change.** A line outside the hunks is changed in both texts. A new line of a hunk that the
   change touches leaves the hunk: it is reviewed. The old lines stay with what is left of the hunk, the part
   above first. When no new line is left they go, as the person has replaced them. A hunk with no new lines
   is touched when its place is strictly inside what the edit replaces. **As built:** a line that only got or lost its
   line end is not touched, such as the last of a file when a line is opened below it.
3. **The disk's change** (`cargo fmt`, `git pull`, another editor). Outside the hunks it is in both texts and
   is not listed. Where it touches a hunk it becomes part of it, under the same names: only a person reviews.
   **As built:** a hunk that it makes the same in both texts is not listed and waits, so that it is there when the
   disk has the agent's lines again. A line that it takes out of a hunk and puts in elsewhere, as the formatter does
   with an agent's `use`, stays to be reviewed there.
4. **A take-back** (`u`, `ctrl-r`) puts the hunks of its place back as they were before the edit it takes
   back: each person's edit that changed a hunk keeps what it changed, for as long as `workspace` keeps the
   edit (10,000 for a file). So `dG` and `u` leave an agent's lines to review. **As built:** that is exact while
   the place has the text and the hunks that the edit left there. When somebody else changed the place since,
   what comes back is a hunk against what is reviewed now, under the names that were there, but for each line that lay
   in no hunk when it went: that one is reviewed still. A take-back of an edit that changed no hunk goes by rule 3, but
   for a place with no new lines, which it leaves beside its text.
5. **Accept** drops the hunk: its new lines are reviewed. It changes no text, so it is no step of the
   history and **`u` does not take it back**: a person who presses `u` in the code expects the last typed
   word to go, not a bar to come back. The guard is the question before a whole group.
6. **Reject** is the person's typed edit that puts each hunk's old lines where its new lines are, one group
   of the document's history. The old lines always have a place: the hunk was carried through every change.
   It is not judged by whether the result parses: `u` takes it back, and rule 4 brings the hunks back.
   **As built:** the last line of a file may have no line end. When it comes back above another line it gets one, and so
   does the line above it when that has none, so that no two lines are joined.
7. **A file that has its saved text again**, by a discard or the disk, has the hunks the store has for it.
   **As built:** whoever brings that text back, also a person who types it. Only an undo that puts its place back
   exactly comes before this.

**Limits, as built.** The first two come from a change of the disk, of which nobody tells what was meant. The next two
come from the moment at which the store is written.

- A person types a letter in an agent's long line, which reviews it. The formatter divides the line in three, and `u`
  takes the letter out. Only the part that had the letter is to review again. To list the other two, each edit would
  have to carry its place through all later changes, and what a person typed there since would be listed as well.
- The formatter puts a reviewed line between an agent's lines, or takes out one right beside them. That line is part of
  the hunk then: the row shows it, a reject does with it what it does with the hunk, and `u` takes that back.
- A person has an unsaved key in an agent's line, and a save from before that key is followed only after an accept has
  caught the file up past it. The next core may not list that line.
- The core dies in the milliseconds between the write of a file and that of the store. The agent's lines that were saved
  then count as the disk's, and are not listed.
- `to_review` carries every line of every hunk: 20 new files of 60,000 lines are 51 MB and 318 ms.
- For later: if `workspace` named the version that is saved, one rule would do, that the hunks at the saved text are
  what is kept. It would take the place of the kept state and its guards, and of the third of these limits.

**The rows are worked out when the list is read, and not kept.** A hunk belongs to the smallest definition
(section 4 of "Comfortable to edit in") that has all its lines, and else to the rest of its file. So a file
with no definitions, one that does not parse, and code between definitions are one row for a file. A
definition that is renamed, moved, split or deleted needs no rule: the rows are those the lines are in now.
**As built:** a hunk that only took lines out has none, and goes with the definition of the line below it. At the
end of the file it goes with the rest.

**A file made, deleted or renamed by an agent** has a mark, listed as a row of its own.
- New: all its lines are one hunk. Reject deletes the file while no line of it is reviewed (asked first, as
  the disk forgets at once); with a reviewed line it is rule 6, and the person's lines stay.
- Deleted: the review keeps the text and its hunks. Reject makes the file again, unsaved, with both.
- Renamed: the hunks go with the file. Reject renames it back, and is refused while the old path is taken.
- **Here the approved model does not hold:** `u` cannot undo these three rejects, as deleting and renaming
  act on the disk at once. A file made, deleted or renamed by a person or the disk is no row.
- **As built:** a new file with a reviewed line has the rows of its hunks in place of its own. A file made where an
  agent had deleted one is the old file, changed: an agent that rewrites a file this way hides nothing. A file that
  an agent made and an agent deleted leaves nothing to review. Two renames are one, from the first path. The deleted
  text is held from the event itself, broken or not, and a reject makes it again with that very text.

**An agent is a session of one run of the core:** the store counts the runs. So session 1 after a restart
is another agent than session 1 before it, which is listed as `session 1 of 12-29 14:05`. Rows are grouped
by the set of agents whose hunks they have: code changed by two is one row under `sessions 1 and 2`.

**A key acts on what was read or not at all.** A row carries `seen`, a hash of its hunks' numbers and old
and new lines, and `a` and `x` send it. If the core's hunks give another hash the key is refused, the row is
marked `changed`, and the person reads again. **My choice:** the list changes only by `g` and by the rows
that the person's own key took out. An agent that works meanwhile changes the panel's first row and the
bars, never the rows under the cursor. Two windows have two readings, and the same guard.
**As built:** what is pressed ahead of the core's answers is done in the order it was pressed, and the wheel over the
panel has its turn among the keys, as it takes the cursor along. A question that opens lets go of all that was pressed
before it, so a `y` answers only a question that was shown. After `g` a row is the same one if it has a hunk of the one
before, and so two functions `new` of a file are told apart. One with no hunk is known by its file and what it is. A `g`
in the same moment as a `y` that deletes a file may list the file once more, and a key on that row is refused.

### The cases, on paper
| Case | What follows |
|---|---|
| A person types a line, an agent then changes it | The hunk's old line is the person's; reject returns it |
| An agent writes lines 3-5, a person edits line 4 | 4 is reviewed; 3 keeps the old lines; 5 is a hunk alone |
| ... and then rejects the definition | 3 turns back, 5 goes, 4 stays: the open row showed exactly that |
| The person undoes their own edit of line 4 | Rule 4: lines 3-5 are one hunk again |
| `u` after a reject, then `ctrl-r` | The new lines and their hunks are back; then gone again |
| Reject after the agent changed the hunk again | Another `seen`: refused, shown again |
| Reject after others changed other lines of it | Only the hunks seen turn back; the other lines stay |
| A save, a commit | The store gets the hunks of the saved text; a commit changes nothing |
| An agent's change to unsaved text, a discard | The disk's lines take the hunk's place: none is left |
| `dG` unsaved over saved hunks, a discard | Rule 7: the stored hunks are back |
| `git checkout` of a file with hunks, and back | Rule 3 twice: the hunks are there, with the same old lines |
| The file goes from the disk | Its hunks wait with the text `workspace` set aside; keys are refused |
| The core starts again | What the disk has is the next change from the saved text, by the disk |
| The core dies with unsaved agent text | The text is gone, and so are its hunks: the store had neither |

### Where it lives
A new feature `review`, above `documents` and `agents`, below `protocol`. Its state is behind one lock.

- **Following.** The thread of `src/main.rs` that joins the features gives it each event after `documents`
  had it. A file's hunks keep the number of the last change they went through, so none is followed twice.
  A `FileChanged` needs no other lock: the event has the text before, the edits and their author. It has to
  say which edit it takes back: `ChangeMade` and the event gain `takes_back`.
- **Reading** copies the state, lets the lock go, takes the copy through the changes that wait
  (`changes_after`), and asks `workspace` for the definitions. Nothing is parsed under the lock. **As built:** the
  numbers of the hunks are counted for each file, so the copy and the state give a new hunk the same one.
- **Accept** takes the lock, catches the file up (`changes_after`), compares `seen` and drops the hunks.
- **Reject** takes the lock and holds it over the typed edit, a new command of `documents`
  (`type_in_files`), so that the edit is known as a reject before anybody follows it. The edit is refused
  if the file moved on, and worked out again. The locks' order: the review's, `documents`', `workspace`'s.
- **No key in the code takes the review's lock:** typing, undo and save never wait for it.
- **The store** is `sorcerer-ide/review.json` in the Git folder: the run's number, the agents, and for each
  file its marks and the hunks of its saved text. Beside it is a copy of that saved text, written at a save
  while the file has hunks: only the copy lets a start take in what happened to the file meanwhile. It is
  as large as the file, some 2.4 MB for 60,000 lines. An accept is written at once. Who reads and writes
  the store, its lock and its faults are as for `documents.json`. **As built:** an accept beside unsaved edits takes a
  row out of the store only if the saved text has the very same row. If it has not, the person has not read what the
  disk has, and a discard or a new core lists that.

### Messages
- `ToReview` gives the groups and rows: file, word and name, lines, hunks, `seen`. A group's agents each say whether
  they are of this run of the core. The counts are those of the hunks' lines.
- `Accept { rows }` and `Reject { document, rows }`, each row with its file, hunk numbers and `seen`. The
  answer names the rows done, those that changed since they were read, and for a reject those that could not be turned
  back, each with why; a reject gives its group and changes as `Typed` does.
- The push `to_review { file, change, lines, taken_out }` goes to every watcher after each followed change
  of a file with hunks; a block's reading has the same. Until it comes the view moves the bars through its
  own edit and drops those on the lines it typed in, which is what rule 2 will say. **As built:** it goes out for a
  file with any row, so also for a renamed one with no hunk, at both its paths, and after every accept and reject.

### Approaches
| | For | Against |
|---|---|---|
| **Hunks carried through each change (chosen)** | Exact; old lines always have a place | Seven rules |
| Keep the second text whole and compare | Little state | No names; an undo reviews; slow in long files |
| Find hunks again by their text at a start | No copy of a file in the store | A hunk can be lost |

## 2. Give an agent a task from the editor (#41)
### What is seen
`space t` opens the prompt with `task for fn now: `, or `task for lines 36-37 of fn now: ` with a selection.
`enter` starts an agent. The panel then has the task as the header of its group:

```
▾ task 2  make now monotonic        working 14 s: replace_node              s stops it
    ▸ fn now                      fixed_clock.rs  35-38   +2 -1
▾ task 1  add a test for at         done: I added at_keeps_the_time. Should now have one too?
```

- The header says `starting`, `working` with the tool it last called, `done`, `stopped` or `failed` with
  why. `tab` on it shows the instruction and the last words in full. `s` stops it, and its changes stay.
- The status row says `1 task working` while one does. A header with no rows under it goes with `a` or `x`, after a yes.

### The model
**A task is an instruction, the place it was given at, and one agent that the core started for it. The agent
is a session like any other, so its changes are in the panel by section 1 and nothing there knows of tasks.**

- **Started by a key only.** Nothing in the core starts an agent on its own, and an agent cannot start one.
- **Only the core's tools.** The agent gets the ten tools of the tool server and no other: no shell, no file
  tool, no network tool, no subagent. So all it changes is listed.
- **How many:** at most 4 at once, and a fifth is refused. `workspace` keeps two apart that want one node.
- **What is sent:** the instruction; the file, the lines, the word and name of the definition and the id of
  its node; the lines selected, if any. No text of the code: the agent reads it by `read_node`, unsaved
  edits included, with an id that is current. And one fixed paragraph: change files only through the tools;
  nobody answers questions, so end with what you need to know.
- **A question** is therefore the agent's last words, in the header. The person answers with a new task. The
  task keeps the id of the conversation, so a later version can go on with it.
- **Told apart as a session:** the agent's tool server is `sorcerer-ide tools --task 2`. The bridge sends
  that number as its first line, and the session that says it, once, while task 2 is starting, is the
  task's. Its name in the panel is the task's.
- **The end of the window** changes nothing: the core runs the task, and any window shows it. **The end of
  the core:** `stop` stops every agent first. Tasks are not kept; their changes are, under the name they
  had. **Known limit:** when the core dies, the program runs on with no tools until its turn ends.
- **Nothing private:** the program gets the person's environment as it is, and the core reads none of it.
  Of what the program prints, the core takes the text of the agent, the names of the tools it calls and how
  it ended; the first message (it names folders and the account's kind) and the error stream are dropped.
  A failure is shown in the core's own words, by its kind, never as the program's text.

### The program
The provider is behind a port of `agents`, `AgentPrograms` (`start` gives something to read from and to
stop), with the adapter `claude_program` and an in-memory double that plays a script. A new feature `tasks`,
above `agents`, keeps the tasks of this run and has one thread for each running one.

The adapter runs, in the repository's root, with the instruction on standard input (flags read from
`claude --help` of 2.1.358 and the pages "Run Claude Code programmatically" and "MCP"):

```
claude -p --output-format stream-json --verbose --tools "" --strict-mcp-config
  --mcp-config '{"mcpServers":{"sorcerer":{"command":"sorcerer-ide","args":["tools","--task","2"]}}}'
  --allowedTools mcp__sorcerer__nodes,... (all ten) --permission-mode dontAsk --permission-prompts none
  --disable-slash-commands --session-id <uuid>
```

- `--tools ""` takes away every built-in tool, and `--strict-mcp-config` every other server. Each line
  printed is one JSON object: an `assistant` line gives text and tool calls, and the `result` line ends it.
  With `is_error` false its `result` is the last words; true is a failure, also when not logged in.
- `s` sends an interrupt, which ends the turn, and the usual end signal 2 seconds later.
- **Missing program:** the start fails, no task is made, the prompt keeps its line, and the status row says
  `the claude program was not found`. **Not logged in:** `failed: not logged in: run claude in a terminal`.

### Messages
`GiveTask { document, block, version, last_change, finding, range, instruction }` answers with the task;
`StopTask { task }`; `ToReview` gains each group's task; and there is a push `tasks { working }`.

### Approaches
| | For | Against |
|---|---|---|
| **The program, with the core's tools only (chosen)** | The person's login; all is listed | Runs no tests |
| The same with a shell | The agent can build and test | Changes that the panel never sees |
| Call a model's API from the core | No program needed | Keys in the core; a tool loop to write |

**The buffer with blocks** needs tasks as values with an instruction, a place, a state and words, read by
a query and changed by commands. That is what `tasks` has, and the panel is only one reader of it.

### As built: where it differs from the above
1. **Told apart by a ticket, not by a number.** Any process of the user could say `--task 2` in time. The bridge says a
   ticket: 32 random hex digits, good for one session. `ps` can show it to every user of the computer. Another user cannot
   open the folder of the core's sockets, and the same user can reach the core anyway: the ticket keeps sessions apart, and
   is no wall against that user.
2. **Only the core's tools needs more flags.** By the documentation, `--strict-mcp-config` still loads the servers that come
   with the program, and hooks run. So `--settings` turns off the hooks, the pages it can publish and the services connected
   to the person's account, and `--no-chrome` and `--disallowedTools mcp__easel` (its tool for charts) are given too. With
   `--setting-sources user` no settings file of the repository is read: one can name a command to run, and an agent could
   write it with the core's tools. The program then does not load the repository's `CLAUDE.md` and `.claude/rules` either, so
   the agent is told to read `CLAUDE.md` with its tools. Hooks that an organization manages still run. A call of a tool that
   is not the core's stops the task: that tells of a leak, and does not prevent it.
3. **The command of the tool server is the running core's own path,** as `sorcerer-ide` in PATH may be another version.
4. **The core reads PATH,** and nothing else of the environment, to find `claude`. Only absolute entries count, as a
   relative one would run a file of the repository.
5. **The end of the core:** the workspace is closed first, which can be refused for unsaved edits, then every agent is
   stopped, and then the core ends. So a refused `stop` stops no agent.
6. **The header says `working since 14:05: replace_node`,** as `working 14 s` needs a clock that ticks, and the view has none.
7. **Messages:** there is `ForgetTask { task }` too, for `a` or `x` on a header with no rows, which asks first:
   `forget task 1? y/n`. The push carries the tasks, not only their count.
8. **Windows:** the core does not serve there, so no task can start.
9. **A new watch is told of the tasks only when there are some.** So a window drops its list of tasks when its connection
   closes, and begins the next one with none.
10. **An agent that has lost the core ends,** also when the core is killed: its bridge sends the end signal to the program
    that started it. A ticket stays good for one session, so an agent whose bridge died has lost the core too.
11. **The prompt opens before the core has named the definition,** as what is typed at once is part of the instruction. Until
    then the label names the lines: `task for line 36 of fixed_clock.rs: `. It does so again when the text of the
    definition changes, until the core has named it anew. The prompt closes only when the task has begun.
12. **`tab` on the header of a task shows and hides the instruction and the words.** The rows below it are always shown, so
    they need no key of their own, and the mark is `▸` until the words are shown.
13. **The environment is the person's, but for four variables.** `CLAUDE_CODE_DISABLE_FILE_MENTIONS=1` is set, so an `@path`
    in the text of the repository or of the person reads no file. `CLAUDE_CODE_SHELL_PREFIX`, `CLAUDE_CODE_SIMPLE` and
    `CLAUDE_CODE_PLUGIN_DIRS` are not passed on. A key such as `ANTHROPIC_API_KEY` is, and is used before the login.
14. **What the program reads and keeps by itself.** It does read the person's own `~/.claude/CLAUDE.md` and its memory of the
    project. It keeps a transcript with the person's words under `~/.claude/projects/` for 30 days.
15. **Known limit: another tool is seen only when it is called.** The program's permission mode refuses it, but the person's
    own settings may allow one, and the core learns of it by the call.
16. **Known limit: a bridge that is killed tells nobody.** If its agent answers all the same, the task is `done`. One that its
    bridge has ended gives no result, by the documentation, so it is `failed`.
17. **Known limit: code that is gone stays gone.** When the code of a task is taken out while the instruction is typed, the
    line can only be thrown away, also after an undo that brings the code back.
18. **Known limit: a long instruction hides the start of its label.** The window shows the end of a line that is too long.

## Tests
At the service level. `review`: each row of the table above as one case on version A of `fixed_clock.rs`,
with exact hunks; the three file marks; a start with the same and with another text on the disk; and a random
test of edits by agents, a person and the disk, undo, redo, accept and reject in any order. In it the two
texts are the same outside the hunks, `u` after a reject gives the bytes and hunks from before, and with no
person's edit, rejecting all gives the text of the same run without the agents. The view: the panel as
frames, a key on a row that changed, keys typed ahead, the bars through typing. `tasks`: the double plays a
run that works, asks, fails, is stopped and never ends. **As built:** the tests of the built program start a script in
the place of `claude`, which calls no model and uses no network. No test starts the real one.
