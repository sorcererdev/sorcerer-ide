# Follow-ups to an agent: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** a question or a task that is made on an exchange goes on with its conversation, and where that is gone it starts anew with
the notes above.

**Architecture:** the conversation of a done question is a fact on its block, in the store. A follow-up is marked as one when it is
made, and when it is given the order of the list says which conversation it goes on from. It goes on in a copy of that one, so a
conversation that was had never changes. `notes` decides all of this; `tasks` and `agents` only pass a conversation on.

**Spec:** [One buffer of blocks for work with agents](../specs/2026-12-31-buffer-of-blocks-design.md), section 6, and step 5 of
section 13.

## The trial of `--resume`

Made with version 2.1.358 and the flags of `claude_command.rs`, on 2027-01-01:

| Tried | What came |
|---|---|
| `--resume A --fork-session --session-id B` | It knows all of A, and is B from then on. A can be gone on from again. |
| The same, with more tools than A had | It has them, and calls them. |
| `--resume` with an id that is not known | A `result` with `is_error` and no text, and exit 1. No `system` `init` line comes before. The bridge was started all the same. |

So a ticket can be used up by a program that was refused, and a second start needs a ticket of its own.

## What the spec leaves open, and what is done

| Question | Ruling |
|---|---|
| The same conversation, or a copy | A copy. Two follow-ups to one answer can work at one time, and one that failed or was stopped leaves nothing behind. |
| Which one it goes on from | The nearest question or task above it, as deep and under the same block, that is done and has a conversation. No block names another: after a move the order says it anew. |
| What makes a follow-up | `space q` and `space t` on a question, a task or an answer (`Begins::FromAbove`). One made on a note, or asked in the code, begins anew. |
| The one above is still at work, or failed | It is passed over. Nobody waits: the follow-up starts at once, from an earlier conversation or from none. |
| What it is told | The notes from the block that it goes on from, as they are now, 8 KiB at most. So it hears of an answer that the person changed, and of what came between. |
| Where the conversation is refused | The same block is given again, once, with all that stands above it. The refused task is forgotten. Nobody sees a failure. |
| How a refusal is known | By the missing `init` line, and not by the words of the program, which may change. |
| Whether it is seen | No. The place says it, as in the spec. |
| A conversation on the wire | No. It is in the store of the documents and on the command line of a program, and nowhere else. |

## Global constraints

- The rules of `CLAUDE.md` hold. No text is changed, no key waits, and no instruction is an argument.
- What the store says is a conversation is a UUID or the store is not read: it becomes an argument of a program.
- The format of the store of the documents is 6. Formats 1 to 5 are read.
- Each commit builds, and its tests pass.

## Review focus

1. A refused conversation is given anew once and never in a circle (task 3).
2. The person stops a follow-up before its program has begun: it is open, and nothing starts again (task 3).
3. All 4 slots are taken when a refused one is to start anew: the block says why it failed (task 3).
4. A follow-up is taken out while its conversation is being refused: nothing starts until it is back (task 3).
5. A store with `--help` or an empty text as a conversation is set aside (task 2).

## Task 1: A program goes on from a conversation

**Files:** modify `src/agents/internals/domain/{program_start,program_said}.rs`,
`src/agents/internals/adapters/{claude_command,claude_output,claude_program,in_memory_agent_programs}.rs`,
`src/agents/commands/start_program.rs`, `src/tasks/commands/give_task.rs`, `src/tasks/internals/domain/{instruction,task}.rs`.
Test in `tests/agent_programs.rs`, `tests/tasks.rs`.

**Produces:**

```rust
impl ConversationId { pub fn read(text: &str) -> Option<ConversationId> }   // 8-4-4-4-12 small hex digits
ProgramStart { goes_on_from: Option<ConversationId>, .. }                   // and so StartProgramRequest
WhyFailed::NotTakenUp        // "claude did not take the conversation up again"
impl ClaudeOutput { pub fn of(start: &ProgramStart) -> ClaudeOutput }
About::GoingOn { conversation: ConversationId, since: String }
```

- [ ] `tests/agent_programs.rs`: the command line of one that goes on is the other one, and then `--resume`, the old id and
  `--fork-session`. Ended with a fault or with no result before the `init` line it is `NotTakenUp`; behind that line it is
  `ServiceFailed` and `NoAnswer`. A new one is never `NotTakenUp`. A fault that the program names, as `rate_limit`, stays that.
- [ ] `ConversationId::read` has a doc test: a UUID is read, and `--help`, an empty text and one with a large letter are not.
- [ ] `tests/tasks.rs`: a task with `GoingOn` is told that the person goes on, how to change or how to answer, that the code may
  have changed, the notes since, and the task at the end. It is not told how to work again.
- [ ] Run `cargo test --test agent_programs --test tasks --test tasks_runs` and the doc tests of `program_start`, commit.

## Task 2: The facts on the block

**Files:** modify `src/documents/internals/domain/role.rs`, `src/documents/internals/adapters/{json_role,json_document_store}.rs`,
`src/documents/mod.rs`, `src/protocol/commands/answer.rs`, and each place that makes an `Asking` or a `Done`. Test in
`tests/documents_kept.rs`, `tests/protocol_roles.rs`.

**Produces:**

```rust
/// What the agent of a question or a task begins with.
pub enum Begins { Anew, FromAbove }                       // `Anew` is the default
Asking { begins: Begins, .. }
AskingState::Done { at: Option<SystemTime>, conversation: Option<ConversationId> }
```

In the store `"begins":"from_above"` is beside the state, and `"conversation":"<uuid>"` in `done`. Each is left out where there is
nothing to say.

- [ ] `tests/documents_kept.rs`: both are read as they are written. The store is of format 6, and one of format 5 is read and
  written as 6. A conversation of `--help`, of an empty text and of a UUID with a letter too many has the store set aside.
- [ ] `tests/protocol_roles.rs`: a done question with a conversation has the same message as one without.
- [ ] Run the touched files and `documents_roles`, `notes_old`, commit.

## Task 3: The notes go on

**Files:** modify `src/notes/internals/domain/list.rs`, `src/notes/commands/{make_here,give_block,write_answers,ask_from_code}.rs`.
Test in `tests/notes_going_on.rs` (new) and `view/tests/notes.rs`.

**Produces:**

```rust
impl NotesList {
    /// The one that `number` goes on from, and its conversation.
    pub fn goes_on_from(&self, number: BlockNumber) -> Option<(BlockNumber, &ConversationId)>
    /// The blocks from `first` to the one above `number`, the nearest first.
    pub fn since(&self, first: BlockNumber, number: BlockNumber) -> impl Iterator<Item = &BlockListed>
}
pub(super) fn give_anew(notes: &Notes, number: BlockNumber) -> Result<Task, NotesRefusal>   // in give_block.rs
```

- [ ] `tests/notes_going_on.rs`, each over `BlocksCore`:
  - made on the question, or on its answer, and given: the program has `--resume` with the id of the first and another id of its
    own, and is told the changed answer and a note between, and nothing that stands above the first question
  - a follow-up of a follow-up goes on from the second; with the second taken out, from the first
  - two follow-ups to one answer are at work at once, both from the first
  - made on a note, asked in the code, or under another block: no `--resume`
  - the one above is at work, failed or from old notes: no `--resume`, and all above is told
  - a task on an answer has the tools that change, and a question on a task has not
  - an empty follow-up that is turned into a task is still a follow-up
  - after a restart it still goes on
  - refused: the second program has no `--resume`, a ticket of its own that is good, and all above; one task is in the list, and the
    block is at work and then done. A second fault is a failure and no third program is started
  - refused after a stop: open, and no second program
  - refused with the slots full: failed, with the reason of `TooMany`
  - refused while it is taken out: a second program only once an undo shows it
- [ ] `view/tests/notes.rs`: `space q` on an answer, typed and sent, starts a program with `--resume`.
- [ ] Run the touched files, `notes_blocks`, `notes_list`, `protocol_notes`, and `view`'s `notes`, commit.

## Task 4: The documents, and the whole

- [ ] `CLAUDE.md`, `.sorcerer/scry.toml`, `.sorcerer/spellbook/rules.toml` and `docs/architecture.md`: `documents`' domain names
  `agents`' `ConversationId`, and `notes`' too; where a conversation may be; how a follow-up goes on; format 6. The spec says that
  step 5 is built.
- [ ] By hand, with the real `claude` in a repository of its own: a question, a follow-up, and a follow-up whose conversation is
  deleted.
- [ ] `cargo fmt --check`, clippy, `spellbook check`, `spellbook sync --check`, the Windows lint, and the tests of all three crates,
  as the core's vocabulary is used by all. Commit, and have the branch reviewed.
