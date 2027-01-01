# Code that a person puts into the notes: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Status:** approved by the person on 2027-01-01, to be built in one session with one review at the end. Nothing is built.
Core and window are installed once, after this step, and only with the person's go.

**Goal:** in the notes a person finds a definition, has it there as a block of code, and asks about it; the agent is told which
code is meant.

**Architecture:** `notes` gets one command, `put_code`, which makes a block with the role `Code` at the place that the cursor
says. Asking on it is `make_here` as it is. A query writes all that the person has in the notes and in the code buffer as one text,
and each agent that is started in the editor is given that with its task. The view sends the new request wherever it would add a
block in the notes.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window`.

**Spec:** `../specs/2026-12-31-buffer-of-blocks-design.md`, sections 5, 6 and 13 (step 7, the last one).

## What was decided


The person said yes to each pick on 2027-01-01. What stands behind "Else" is what was not chosen.

The person then decided that an agent which is started in the editor is given the full content of both buffers, in place of the
8 KiB of notes above its question (section 6 of the spec). It is sent with the task, so no tool names the notes, and an agent
that connects by itself (`/mcp`) is shown none of it. Tasks 2 and 3 are that.

1. **Which key puts code in?** Pick: `space a` in the notes, which now goes to the code first. Then it does in each pane what
   it says: a definition comes where you are. `ctrl-h` before it has the old way. `space f`, `space e`, `space n` and
   `space s p` still go to the code. Else: a new key, `space c`, and `space a` stays as it is. (Task 5)
2. **Is there a key in the code that sends the definition at the cursor to the notes?** Pick: not now. `space q` in the code
   asks about it there already, and the spec leaves the menu of the code alone. Else: `space o` in the code, one task more.
3. **Where does code go on a question that is not sent yet?** Pick: under it. On one that is at work or done it goes below the
   whole exchange. An agent is shown all of it either way, and what is under its question is plainly about that. Else: always
   below the exchange. (Task 1)
4. **The code is in the notes already, in another place.** Pick: the cursor goes to it, as in the code buffer, and `alt-j`
   and `alt-k` move it. Else: it comes to where the cursor is, away from where it was. (Task 1)
5. **A task changes code that you put under a note.** Today that block would move under the task's answer. Pick: it stays under
   your note, with the marks of the change, and the task counts it and does not show it a second time. Else: it moves. (Task 4)

## Global constraints

- No text is shown twice in a document, and putting code in takes no other block away.
- Putting code in is one step: one undo takes it out. No file is changed or saved by it.
- No agent is told of a file that Git ignores.
- No new kind of block. The one new fact on a block is how much its agent was sent (Task 3), so the store of the documents becomes
  format 8. An older core leaves that store alone and starts with empty documents.
- What an older core would do wrongly is a request of its own (`put_code_here`), which that core refuses.
- Nobody waits: what is typed behind `enter` in the list is for the new block, as in the code.

## Review focus

- The code is in the notes, but folded away under an answer: that opens, and the cursor is in it. (Task 1)
- A part of it is in the notes, as `now` where the whole `impl` is asked for: it is refused and said, and the list stays. (Task 1)
- The file is changed above the code between the putting and the sending: the agent is told the lines of now. (Task 2)
- The file is ignored by Git by the time the question is sent: nothing of it is told. (Task 2)
- The notes have no block but code, and the core starts again: the code is there, and no note is made or lost. (Task 1)

### Task 1: the command

**Files:** `src/notes/commands/put_code.rs` (new), `src/notes/internals/domain/{list,refusal}.rs`,
`src/documents/commands/{make_block,add_block}.rs`, `src/documents/mod.rs`, and the callers of `MakeBlockRequest` in
`src/notes/commands/` and `tests/`; test `tests/notes_putting_code.rs` (new).

**Interfaces:**
- `put_code(&Notes, &PutCodeRequest) -> Result<Added, NotesRefusal>`, with
  `PutCodeRequest { at: Option<BlockNumber>, file: FilePath, node: Option<HeldNode>, byte: Option<ByteInFile> }`.
- `ToMake` stays what a person writes. `NotesList::place_for_code(&self, at: Option<BlockNumber>) -> Place`.
- `MakeBlockRequest::inside: BlocksInside`, which `documents` re-exports. All callers of today give `GoAway`.
- `NotesRefusal::APartIsShown { first_line: String }`, in words: ``a part of it is in the notes already: `fn now(&self) ->
  SystemTime {` ``.

Where it goes, with the cursor in:

| Block | Place | Depth |
|---|---|---|
| a note | `LastUnder` the note | one deeper |
| code | `Behind` that code and all under it | the same |
| a question or a task, open or failed | `LastUnder` it | one deeper |
| a question or a task, at work or done | `Behind` the exchange | the same |
| an answer | `Behind` the exchange | that of the question |
| none | `Bottom` | 0 |

- [ ] Tests: one for each row of the table, by number, depth and kind; `one_undo_takes_the_code_out_and_a_redo_brings_it_back`;
  `what_is_there_already_is_given_and_nothing_is_added`; `code_that_was_folded_away_comes_in_sight` (and that is told);
  `a_part_that_is_shown_is_in_the_way` (the list is as it was); `a_question_on_the_code_goes_under_it`;
  `notes_with_only_code_come_back_after_a_restart`; `a_node_that_changed_is_refused` (`NodeChanged`).
- [ ] Run `cargo test --test notes_putting_code`: it does not compile.
- [ ] `put_code` takes `one_at_a_time`, then the list, then `make_block` with `RoleKind::Code`, `MadeBy::ThePerson` and
  `BlocksInside::AreInTheWay`. `BlockOverlaps` becomes `APartIsShown`.
- [ ] `add_with` passes `inside` on. Where the lines are shown already it gives the document `with_in_sight` of that block, and
  tells of it only where that opened something.
- [ ] `cargo test --test notes_putting_code --test notes_list --test documents_roles --test documents_adding --test
  documents_folding --test documents_kept`; commit.

### Task 2: what the person sees, as a text for an agent

**Files:** `src/notes/queries/what_is_seen.rs` (new), `src/documents/queries/every_text.rs` (new),
`src/notes/internals/domain/seen.rs` (new); test `tests/notes_seen.rs` (new).

**Interfaces:**
- `every_text(&Documents, &DocumentName) -> Result<Vec<BlockNow>, DocumentsRefusal>`: as `document_text`, and with the blocks that
  are folded away.
- `what_is_seen(&Notes, asked_in: Option<BlockNumber>) -> String`. It takes no lock of the notes, as the commands that call it
  have that.

```text
What the person has in the editor, for context only.

The notes, in full:

note:
the clock is read twice

  code, src/clock.rs, lines 35 to 37:
  fn now(&self) -> SystemTime {
      self.time
  }

  question, which is the one that you are asked:
  who calls this?

The code buffer, in full:

code, src/main.rs, lines 1 to 20:
…
```

Two blanks stand before each line for each step of depth. A block whose lines are not known has its path alone.

The whole has 256 KiB at most. Where it would be more, the code buffer has its paths and lines and no text. Where that is not
enough, the notes that are farthest from the one that is asked go, and their number is said: `12 notes are left out`.

- [ ] Tests: the text above, to the letter; code and answers that are folded away are there; text that is typed and not saved is
  there; the lines of the code are those of now, with a line typed above it; code that Git ignores, or whose rules cannot be told,
  is in neither list; each step of the 256 KiB; empty notes, and an empty code buffer, are left out with their heading.
- [ ] `cargo test --test notes_seen`; commit.



### Task 3: every agent of the editor is shown it

**Files:** `src/tasks/commands/give_task.rs`, `src/tasks/internals/domain/instruction.rs`,
`src/notes/commands/{give_block,ask_from_code}.rs`, `src/notes/internals/domain/{list,told}.rs`,
`src/protocol/commands/answer.rs`; tests `tests/notes_putting_code.rs`, `tests/notes_going_on.rs`, `tests/notes_blocks.rs`,
`tests/tasks.rs`, `tests/support/task_core.rs`.

**Interfaces:** in `GiveTaskRequest`, `about` makes way for `seen: String` and `goes_on_from: Option<ConversationId>`. What is
seen is told before the instruction, and beside the place where there is one. `NotesList::above`, `NotesList::since` and
`notes_told` go.

- [ ] Tests: a question and a task in the notes are told all of the notes, also what stands below them; one that is asked in the
  code is told its place and the same; one that goes on from a conversation is told all as it is now, and so is one that is given
  anew because that is gone; what is asked on the start page before the notes were opened is told the code alone, and nothing fails.
- [ ] The tests of today that count on "above" or "since" get the new text. None is taken out without one in its place.
- [ ] How much was sent is a fact on the block, to judge the 256 KiB by after some weeks of use: `Asking::sent: Option<Sent>` with
  `Sent { bytes: usize, at: SystemTime }`, the bytes of all that the program was given and when. With the time of the end it says
  how long the answer took. It is set when the block is given, and anew when it is given again. It is numbers alone and never
  text, and no header shows it. On the wire it is `sent`, `{"bytes":5120,"at":1798571100}`, and is left out where there is none.
  Files: `src/documents/internals/domain/role.rs`, `src/documents/internals/adapters/{json_role,json_document_store}.rs`,
  `src/protocol/messages.rs`, and `Task::told_bytes: usize` of `tasks`, which `give_task` sets.
- [ ] Tests of that: it is the length of what the program got, for what is given in the notes and for what is asked in the code;
  it is there after the end and after a restart; a store of format 7 is read, without it, and written as 8.
  `cargo test --test documents_kept --test documents_roles --test protocol_roles --test program`.
- [ ] `HOW_TO_WORK` says that what the person sees comes with the task, that it is for context and asks for nothing by itself, and
  that code is to be read with the tools before it is changed, as it may be another by then.
- [ ] `cargo test --test notes_putting_code --test notes_going_on --test notes_blocks --test notes_code --test tasks --test
  tasks_runs --test protocol_tasks --test protocol_notes`; commit.



### Task 4: a task takes no code away from a note

**Files:** `src/documents/commands/show_code_under.rs`; test `tests/documents_code_under.rs`, `tests/notes_putting_code.rs`.

The rule: a block of code moves under another task only from under an answer, or from under a task that is not open. Anywhere
else a person put it, and it stays.

- [ ] Tests: under a note it stays, and the task counts 1 and folds nothing; at depth 0 it stays; under another task that is
  open it stays; under the answer of an earlier task it moves, as today; code that was put on the task itself goes under its
  answer once it is done.
- [ ] `with_one` asks for the block right above it in the nesting before `with_it_last_under`.
- [ ] `cargo test --test documents_code_under --test notes_code --test notes_putting_code`; commit.

### Task 5: the message, the key and the list in the notes

**Files:** `src/protocol/messages.rs`, `src/protocol/commands/answer.rs`, `view/src/exchange.rs`,
`view/src/view/{finding,for_actions,making_a_file,browsing,starting}.rs`, `view/src/keys/vim.toml`; tests
`tests/protocol_notes.rs`, `view/tests/notes_putting_code.rs` (new), `view/tests/notes_page.rs`.

**Interfaces:** `Request::PutCodeHere { at: Option<u64>, file: String, node: Option<WireNode>, byte: Option<WireByteInFile> }`,
read as `{"ask":"put_code_here","at":3,"file":"src/clock.rs","node":{…}}` and answered by `BlockAdded`.
`View::ask_to_show(file, node, byte)` is the one place that asks for a block: `AddBlock` in the code, `PutCodeHere` in the notes.
Both are awaited as `Asked::Added`, so a refusal leaves the list open.

- [ ] Test of the message: put in, told to the windows that watch, and refused where a part is shown.
- [ ] Tests of the view, over a core: `space a n o w enter` in the notes shows `now` under the note, the keys stay in the notes
  and the code buffer is as it was; what is typed behind `enter` goes to the new block; `space q` there and then a question and
  `enter` has the agent told of `now`; `u` takes the code out; a refusal is said and the list stays; `: find_file` in the notes
  puts the whole file there with a role; a core that does not know the request is said to be older; with the notes alone in the
  window it is the same.
- [ ] `vim.toml`: the line of `space a` in the layer of the notes goes, and the comment of the layer says so. The name there is
  `put code here`.
- [ ] The page of empty notes names it: `space a   put code here`. The page is still 40 columns at most.
- [ ] `cargo test --test protocol_notes`, `cargo test -p sorcerer-ide-view`; commit.

### Task 6: `enter` on code goes to the code

Today `enter` on a block of code says that a note is only for you, which is wrong there.

**Files:** `view/src/view/noting.rs`, `view/src/actions/{action,run}.rs`, `view/src/review_step.rs`; tests
`view/tests/notes_putting_code.rs`, `view/tests/actions.rs`.

**Interfaces:** `AgentAction::CodeAt { file: String, lines: (usize, usize), line: usize }`. For what was asked in the code `line`
is the first of `lines`, as today.

- [ ] Tests: `enter` on `now` with the cursor on line 36 has the keys in the code with the cursor on line 36, in the block that
  shows it or a new one; the block in the notes stays; on one that is out of date it says why, as today.
- [ ] `cargo test -p sorcerer-ide-view -p sorcerer-ide-window`; commit.

### Task 7: the documents, and a run with the real agent

- [ ] `docs/architecture.md`, `CLAUDE.md` and `.sorcerer/scry.toml`: the rule of the notes, and what `notes` names of
  `documents`. The spec's status: all seven steps are built.
- [ ] `cargo fmt --check`, clippy, the Windows lint, `spellbook check`, `spellbook sync --check`; commit.
- [ ] With the real `claude` in a trial repository, with `SORCERER_HISTORIES` set: a question on code under a note, and one
  with code under it. Each answer is about that code.
- [ ] One review of the whole branch by an Opus agent. The merge is the person's to decide.
