# One buffer of blocks for work with agents

2026-12-31. Status: **approved, and all seven steps are built**: `../plans/2026-12-31-roles-of-blocks.md`,
`../plans/2026-12-31-blocks-in-the-notes.md`, `../plans/2026-12-31-the-run-of-a-block.md`,
`../plans/2027-01-01-the-star.md`, `../plans/2027-01-01-follow-ups.md`, `../plans/2027-01-01-what-a-task-changed.md` and
`../plans/2027-01-01-code-in-the-notes.md`. This
replaces two earlier designs
for the notes, one with hidden marks and one with cards on lines of text. Decided by the person who uses the editor: blocks as
in the code buffer, all text editable, nothing special in the text, one buffer for work with agents beside the code buffer,
built on the code that is there. The two buffers may be one some day, as in the language Eve, where prose, live code and
results are one document.







## 1. Why

The notes show `- [?x1] where is the home screen?` and a raw answer below it. Kinds and states are to be parts of the editor.

The notes pane is a code buffer already: a `View` of a document named `notes`, with one block that is the whole of
`notes.md`. So the buffer for agents is **a document with many blocks, and a block of prose is the whole of a small file of its
own.** Typing, undo, saving, selecting and the messages are then those of the code buffer.

## 2. What it is to be

```
─ note ────────────────────────────────
Ideas for the start page. The stars
could react to typing.

  ─ ● question ─────── answered 15:31
  what draws the stars?

    ─ answer ───────────────────────
    start_page.rs paints them on a timer.

─ ✦ task ─────────── since 15:40
make the stars slower

─ ■ task ──── done 15:52 · 2 changed ▸
make the header band softer
```

Each block has a header that the editor draws, as in the code. The cursor never goes into it. All below it is text of a file,
and can be changed: the question, the answer and the code. `▸` says that something is folded under a block.

**Goals**

- No mark is in any text. Kinds and states are facts, set by a key or by the core.
- Any block can be asked about, and what comes back is a block again.
- One model for the edges of blocks: that of the code buffer.
- Nobody waits for an agent or for the disk.

**Not goals:** a preview of Markdown, a chat box, and making the two buffers one now.

**It has failed if** a key at the edge of a block needs explaining, a page of plain typing feels other than today, a block loses
its text, old notes are damaged, or the window paints while nothing is at work.

## 3. Where the text of a block is

| | The model | For | Against |
|---|---|---|---|
| **A** | **a small file for each block, `.sorcerer-ide/blocks/<number>.md`** | the block is the whole file, so it has no edges to follow; typing, undo and saving are there | many open files; the list is kept in another place than the texts |
| B | one `notes.md`, and each block a stretch of it | one file | a block has to be a node, so the Markdown in a text would decide where blocks end |
| C | texts that `documents` keeps itself | no files | versions, following, saving and undo rest on files, so they would be built twice |

A is the pick. The files are the editor's own: Git ignores them, no tool of an agent names them, and the history leaves them
out. Two lists have to leave them out too: the files that `space f` shows, and what is to review.

**Its cost:** after each change on the disk the core looks at every open file. This is measured with 500 blocks before step 2
is merged. Should it show, only the files of blocks that are not folded are held open.

## 4. The model

A block of any document may have a **role**: its kind (note, question, answer, task or code), its depth, and the facts that its
header shows. The blocks of the code buffer have none, and nothing changes for them.

- **Nesting is the flat order and a depth.** What is under a block is the run of blocks after it that are deeper. There is no
  pointer to a parent, so none can be wrong. Moving, folding and taking out act on a block with its run. A block is at most one
  deeper than the one above it.
- **Folded** is a fact. The core does not send the blocks that are folded away, so the view has nothing to hide.
- **The state** of a question or a task is open, at work, done or failed, with the time and the reason. A task that was
  stopped is open again. So is one that was at work when the core ended, as no program outlives it.
- **Other facts:** the place in the code where it was asked, the conversation, and the files that its agent changed.
- **Undo** has two new steps: a block was made, and blocks were moved. Taking out is there.
- **The store** of the documents keeps the list and the roles, as it does for the code buffer. A file that no list names is
  moved to `.sorcerer-ide/removed/`, and never deleted. Where there is no store, as in a folder without Git, each file comes
  back as a note at the next start: the text is kept, and the kind is not.

## 5. The keys

Who simply types a page stays in one note. `enter` and `o` make lines, and only a key for it makes a block.

| Key | What it does | |
|---|---|---|
| `j` `k` `w` `G`, a click | go from block to block | as in the code |
| `o` on the last line | makes a line in the same block | as in the code |
| `dd` on the only line | leaves the block with an empty line | as in the code |
| `v` `V` `d` over blocks | change each block by itself, and never join two | as in the code |
| `p` | puts text in at the cursor | as in the code |
| `backspace` at the start | nothing, and in an empty block it takes the block out | new |
| `space q`, `space t` | make a question or a task here | changed |
| `space o` | makes a note below | new |
| `enter` | sends the question or the task | as today |
| `space x` | takes the block out with its run, and `u` brings it back | as in the code |
| `tab` | folds what is under the block, or shows it | new |
| `alt-j` `alt-k`, `alt-h` `alt-l` | move the block with its run: down, up, out, in | new |

**My calls:** no key joins or splits blocks at first, as cutting and pasting does both. The `space` menu of the code stays as it
is, and `space o` is in this buffer only.

## 6. Asking and answering

- **Where the new block goes:** on a note or on code, under it. On a question, a task or an answer, below that whole exchange at
  the same depth, and it goes on with the same conversation. So a long exchange does not wander to the right.
- **What the agent is told** is all that the person has in the notes and in the code buffer, in full, as the person decided on
  2027-01-01 (step 7). An agent that connects by itself is told none of it.

- **Only `enter` sends.** It changes no text, so `u` behind it takes back what was typed before, and a key that is pressed while
  an answer arrives does no harm (two faults of #69).
- **The answer** is a block under the question. The cursor stays where it is. The agent is told to write plain text. From then
  on it is text like any other, and can be changed and asked about.
- **A follow-up** starts the program with `--resume`. It starts with an id of the conversation today and never takes one up
  again. Where that is refused, it starts as a new conversation, which is told all that the person has as any other is.

- **In the code buffer** `space q` and `space t` ask in one line as today, and make the same block at the end of this buffer, with
  the place in its header. There `enter` on a done one goes to the code.

## 7. Tasks

- The header has the state, the time and the last tool, and at the end `done 15:52 · 2 changed`.
- What the agent said at the end is an answer under the task. To reply is a follow-up, as in section 6. An agent that needs to
  know something ends with its question, and nothing runs or costs until the reply.
- The definitions that it changed are blocks of code under the task, folded. Shown, they are the real files with their marks,
  and `space k` and `space b` keep a change or take it back there.
- A step list, as `2 of 5`, is for later: the agents have no tool to tell of steps. So is a question in the middle of a task.

## 8. Waiting

**An agent at work** takes seconds to minutes. Its star is there as soon as the core says that it started: as the sign of its
block, in the header of its task, and as `✦ 1 at work` in the status row.

**A request to the core** mostly takes milliseconds. For the first 250 ms nothing is shown, and then a star: in the history in
place of `reading…`, in the search before `reading the repository`, and else at the left of the status row.

- The star is bright and faint by turns, one step in 700 ms (`STAR_STEP`), on one timer for the whole window.
- With nothing at work in sight, or in a window that is not the active one, there is no timer and no paint. With reduced
  motion the star stands still.
- Each wait has its 250 ms from its own beginning, on a timer of its own, as the menu of the keys has (`KEYS_WAIT`).

## 9. The parts

- **`documents`:** the role on a block, the run, and commands to make, move, fold and turn blocks. The two steps of undo.
- **`notes`:** opens or converts the buffer, gives a block, and writes an end as facts and an answer.
- **`tasks` and `agents`:** the conversation goes on.
- **The messages:** new requests, which an older core refuses. A block has its role as an optional field, which an older
  window reads past.
- **The view and the window:** the headers by role, and the depth as columns that are drawn and are no text.
- **CLAUDE.md, `.sorcerer/scry.toml`, `docs/architecture.md`:** the rules of the notes and of what moves.

**So that the two buffers can be one later:** there is no second kind of view, of text or of block. A role is on the block and
nowhere else. A command asks a block for its role, and never the document for its name. Keys differ in one layer only.

## 10. What is taken from Lackey

| Its ruling | Here |
|---|---|
| A reply lands by itself, and the cursor stays (R4) | kept |
| Only a key sends, and a save never does (R14) | kept |
| The agent only asks, in text, and is answered in text (R11) | kept |
| A task waits for an answer as long as it takes (R3) | kept, but it ends and is taken up again, with no live wait |
| The task has a home with its state and files (R5) | changed: its own block, and no second buffer |
| Long replies get a note of their own (R1, R7) | changed: each reply is a block in the one buffer |
| A model guesses what was meant, and where a reply goes (R1, R8, R12) | dropped: a key and the place say it |
| A line under each answer says who and what it cost | changed: who is in the header, and the cost is not known here |
| Steps and narration (R15, R16) | later |

## 11. The old notes, and older programs

Once, when there is no `blocks/`: plain text becomes notes, a marked line becomes a question or a task, and the text below a done
one its answer. Marks and places leave the text and become facts. `notes.md` is kept as `notes-before-blocks.md`.

An older window with a newer core is refused the notes, and says so. A newer window with an older core says that the core is to
be started again.

## 12. Tests

- The core: the run and the depth under each change of the list, by hand and by chance; undo and redo of each; a restart; files
  that no list names; the conversion of every mark; what an agent is told; a conversation that goes on, or is refused.
- The view: a table of the keys of section 5, a frame of each kind and state, and any keys by chance: no cursor is in a header,
  no edit joins two blocks, and each block has the text of its file.
- The window: no timer at rest or with reduced motion, and no star before 250 ms.

## 13. The order

The notes work after each step, and each can be merged by itself.

1. **Medium.** Roles in the core: on the blocks, in the store and in the messages. Nothing is seen yet.
2. **Large.** The switch: the conversion, the headers, `space q`, `space t`, `space o`, `enter`, and answers as blocks. The marks are
   gone. This has the most risk, and the 500 blocks are measured here.
3. **Medium.** The depth is drawn, and taking out, moving and folding act on the run.
4. **Medium.** The star, and nothing for 250 ms.
5. **Medium.** Follow-ups, after a trial of `--resume` with the flags that agents are started with.
6. **Medium.** What a task changed, as code under it.
7. **Small.** A person puts code into this buffer, and asks about it there.
