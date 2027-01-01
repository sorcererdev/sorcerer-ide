# Flat notes

2027-01-01. Status: **approved on 2027-01-01**, to be built by `../plans/2027-01-01-flat-notes.md`. It changes parts 2 and 4 of
`2026-12-31-buffer-of-blocks-design.md`, where blocks were nested. First of three: live progress and the sizes of the panes follow.

## 1. Why

The notes are a scratch file for thinking fast. Blocks were nested by where the cursor was when they were made, so the editor
guessed relationships that the person never made, drew them, and told them to agents. Most moves were refused, as a block only
changed places with one under the same block.

## 2. What it is to be

```
─ text ──────────────────────────────────
Sort out the clock before the release.
─ ● question ──────────── answered 18:04
Why does `since` return zero?
─ answer · 3 places ─────────────────────
A clock can be set back while a task runs.
─ ■ task ─────── done 18:20 · 2 changed
Name the case in the doc comment.
─ src/clock.rs:31-44 ──────────────────▸
─ text ──────────────────────────────────
Ask about the time zones too.
```

**Goals**

- The notes are one flat list. Nothing is indented, and no block is under another.
- There are two relationships: a question and its answer, and a task and its results (what the agent said and the code that it
  changed). Nothing else is related, and nothing says so, to the person or to an agent.
- An agent that was started in the editor never changes what the code buffer shows. It offers.

**Not goals:** other links between blocks, groups, headings that fold, and tags.

**It has failed if** the editor shows or tells a relationship that nobody made, an answer stands apart from its question, a
text is lost from old notes, or a block that the person made moves without them. (Two things move by themselves: the result of a
task, when a later task changed the same lines, and once, as old notes are opened, what stood inside an exchange.)

## 3. Approaches

1. **A stored link, and no depth** (chosen). An answer, and code that a task changed, say on their role which block they belong
   to. All else follows from that one fact.
2. **No link: what belongs together is told from the order.** It needs no new fact. But code that a person puts behind an
   answer would be taken for a result of the task, which is the guess that this design is to end.
3. **Keep the depth and do not draw it.** The least work. Moves would still be refused, and agents still told of nesting.

## 4. The model

- A role has a kind and no depth. `Answer` and `Code` can have `of`: the number of a question or a task. Code that a person
  put in the notes has none.
- **An exchange** is a question or a task with all blocks that are `of` it. Any other block stands alone.
- **An exchange is always in one piece**: the question or the task, then the answer, then the code. Nothing comes in between,
  whoever adds, moves, undoes or restores. This is a rule of the list in `documents`' domain, kept in one place, and no care that
  each command takes.
- The kind `note` is called `text`, in the header, the messages and the store.

What the keys do:

| Key | On a block that stands alone | In an exchange |
|---|---|---|
| `alt-j`, `alt-k` | It changes places with the block or the whole exchange beside it. | The whole exchange does. |
| `space x` | It goes. | On the question, the task or the answer all of it goes. On one piece of code that piece goes. |
| `tab` | It closes to its header, or opens. | The same: that one block. |
| `i`, `a`, `o` where nobody types | | A text begins below the exchange, as now. |
| `space q`, a task | It begins right below, and begins anew. | It begins below the exchange, and goes on from that conversation. |
| `space X` | It goes. | It goes, but one at work stays. |

- `alt-h` and `alt-l` are gone, with the actions that they had.
- One `u` takes each of these back, but for `tab`, which is no step.
- Follow-ups stay with `space x`, as they are exchanges of their own.
- **A closed block** is one row, its header with `▸`, and the cursor can rest on it. `j` and `k` take it as one row. `tab` and
  `enter` open it and do no more; a key that begins to type opens it first. `space x`, `alt-j` and `alt-k` work on it. Operators
  and selections pass over it, so nothing that is out of sight is changed. The window has its text all along, so opening never
  waits.

**Going on from a conversation.** A question or a task that is made in an exchange keeps the number of the question or the
task that it goes on from (`Begins::From`), in place of `FromAbove`. So a move changes nothing of it. When it is sent and that
one is not done, it goes on from what that one went on from. Where none is left it begins anew. This is no relationship that is
shown, and an agent is told of none: the agent has the conversation itself.

**Results.** An answer comes right behind its question. Code that a task changed comes closed, behind the answer, or behind the
task where there is none, 20 pieces at most. Where a later task changed the same lines their block goes to that task, as
now, unless a cursor is in it. No block is closed over a cursor. Code that a person puts in with the cursor in an exchange goes
below the whole of it, and is `of` nothing.

**What an agent is told.** The notes are written one below the other, with no blanks before them. An answer says which block it
answers, and code which task changed it.

## 5. Agents only offer code

- A session that the editor started can call `add_blocks`, and the core shows nothing for it: it keeps the places as offered on
  the question or the task, with the line of why. The reply tells the agent so. `remove_blocks` is refused to it.
- The header of the answer says `3 places`; without an answer that of the question or the task does.
- `enter` on that block shows them in the code buffer and goes to the first. They keep the agent's name and its line of why, but
  it is a step of the person: one `u` there takes them out. Where a place is gone by then the others come, and the status row
  says how many did not. On a task with places and no answer this comes before the jump to its first change. All else that
  `enter` does stays as it is.
- Nothing asks and nothing waits: an offer that nobody takes is only a number in a header. That holds too where the person
  asked to be shown something.
- An agent that the person started in a terminal has `add_blocks` and `remove_blocks` as now.

## 6. Old notes

The store takes format 9. One of format 8 is read once, and its order stays:

- An answer that was right under a question or a task is `of` that. Code that was under the answer or the task, and folded
  there as a result, is too. All other depths are dropped.
- `FromAbove` becomes the number of the nearest question or task above that is as deep and under the same block, done or not. The
  rule for sending finds the conversation from there.
- A block that was folded away is closed. So the notes do not open as a wall of text.
- Where that leaves an exchange in two pieces, what stood between comes behind it.

No text is changed or lost. An older core leaves a store of format 9 alone, as the rule is: who goes back to one starts with
the code buffer empty, and with the notes as they are in `.sorcerer-ide/blocks/`.

**A window and a core of different ages.** The request that opens the notes gets a new name, so a window of before is refused
with the words that `older_window` has. A new window with an older core says that the core is to be started again, and shows no
notes until then. The code works in both cases.

## 7. Tests

At the service level, as all others. The ones that matter most:

- The list of the hand run (text, question, answer, question, answer, text): each block moved to both ends, and back with `u`.
- `alt-j` with a press that also types `∆`, as a Mac sends it.
- An exchange is in one piece after every command and every undo, in any order: a test over many made-up orders.
- A store of format 8 with depths, folds and follow-ups opens with every text in it.
- An agent that the editor started cannot change the code buffer, whatever it calls.

`CLAUDE.md`, `docs/architecture.md`, `scry.toml` and `rules.toml` change with the code. `src/kernel/nesting.rs` goes.

## 8. Left to the builder

How the offered places are kept so that they are found again after an edit; the names of types; how the work is cut into steps,
where each step leaves `main` whole.
