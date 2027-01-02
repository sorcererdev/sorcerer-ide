# Live progress: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** an agent at work is plain to see (a header that glows, a clock, one line that says what it does now), and its answer is
read as it is written.

**Architecture:** the reader of the program's output tells its partial messages too, and `tasks` keeps with the task what the
agent does now and what it has said so far. The windows get that as a small push of its own, 10 times in a second at most. The
view draws it below the block of the question, laid out by the same code that lays out the answer's block later, so that nothing
moves when that one comes. The window has the time, and paints the light.

**Tech stack:** Rust, the crates `sorcerer-ide`, `sorcerer-ide-view`, `sorcerer-ide-window` (GPUI).

**Spec:** `../specs/2027-01-01-live-progress-design.md`, approved on 2027-01-01. The look is A in `.superpowers/progress-line.html`
(not in Git).

## Global constraints

- Nothing that arrives moves the row of the cursor or what is being read. No key waits for any of it.
- The window asks for no frame and has no timer of this while no agent is at work, or while it is not the active window.
- News of a task goes out at most 10 times in a second, and that of an end at once.
- What a tool was called with, and the words, go in no log and no store. The answer becomes a block only at the end, as now.
- The view has no clock. Every timing is in `window/src/timings.rs`: 2.6 s for the light, 220 ms for the line, 500 ms for the fade.
- With reduced motion the header has its color and the clock counts, with no light, no push and no fade.
- Code is changed through the `mcp__sorcerer__` tools, and saved before `cargo`. Commits are signed off.
- Each task ends with its tests, `cargo clippy --workspace --all-targets -- -D warnings`, `spellbook sync --check` and
  `spellbook check` passing, and a commit. A task that changes a rule in `CLAUDE.md`, `docs/architecture.md`, `.sorcerer/scry.toml`
  or `rules.toml` changes that text with it.

## What the spec leaves open, and what is done

| Question | Ruling |
|---|---|
| What the program prints | Seen on 2027-01-01 with version 2.1.358. A `stream_event` line has an `event`. `content_block_start` has a `content_block` of the type `text`, `thinking` or `tool_use` (with its `name`, and an empty `input`). `content_block_delta` has a `delta`, `text_delta` with `text`. The whole `assistant` line of a block comes right before its `content_block_stop`. |
| The words for each tool | `nodes`, `read_node`: `reading <file>`. `find`, `search`: `looking for <name or text>`. `replace_node`, `insert_node`, `delete_node`: `changing <file>`. `create_file`: `making`. `delete_file`: `deleting`. `rename_file`: `renaming`. `save_file`: `saving`. `unsaved_files`: `looking at what is unsaved`. `blocks`: `looking at the code shown`. `add_blocks`: `picking code to show`. `remove_blocks`: `taking code out`. Any other: its name. Until the whole call has come, the first word or words alone. |
| Who makes these words | The view (`view/src/doing.rs`). The core sends the tool and what it was called with. |
| When it says `thinking` | From the start, and when a `thinking` block begins. Else the last line stays, so a fast call does not flicker. |
| When words replace the line | With the first letter that is no blank. A call or a thought after them brings the line back. |
| The start time in the header | `since 15:40` goes, as the clock says more. Before the window has told the time there is no clock. |
| Which clock | From `at` of the block's role in the header, and from the earliest `given_at` at work in the status row. Where the system's clock was set back it says `0:00`. |
| The color | The letters are the theme's `key_name`. The band is a quarter of that over `header_band`, and the light is 38 % of it at its peak. No theme gets new numbers. |
| An older window with a newer core | It closes its link on a push that it cannot read. So a connection says in its `watch` that it hears progress, and any other gets the whole list, as now. |
| A newer window with an older core | No progress comes. The line says `thinking` while the role says `at_work`. |

## Review focus

- A long answer fills the pane, the person has scrolled up in it and reads, and more words come, then the block: the row that is
  read stays where it is (Tasks 4 and 5).
- Two agents write at once, one above the cursor and one below: the row of the cursor stays (Task 4).
- The agent writes words, calls a tool, and then is stopped or fails: no words stay, and the rows below come back up in one paint
  (Task 5).
- Words with a wide letter or `é` cut between two pieces, a tab, `\r\n`, a code fence that is still open, or 8 KiB and more: no
  panic, and the rows are those that the block has at the end (Tasks 3 and 5).
- A file name of 300 characters or with a line end in it: one row, cut with `…`, and no control character (Tasks 1 and 4).

### Task 1: the program tells what it does as it does it

**Files:** `src/agents/internals/adapters/claude_command.rs`, `claude_output.rs`, new `claude_call.rs`,
`src/agents/internals/domain/program_said.rs`, `src/tasks/commands/give_task.rs` and `held_tasks.rs` (only to build); tests
`tests/agent_programs.rs`.

**Interfaces:**

- `ProgramSaid::{Thinks, BeginsToSpeak, Piece(String), Words(String), Called(ToolCalled), Ended(ProgramEnd)}`. `Words` is a whole
  saying and takes the place of its pieces.
- `ToolCalled::{OfTheCore { tool: String, about: Option<String> }, Other(String)}`. A call is told twice: as it begins with
  `about: None`, and once it is whole.
- `claude_call::about(tool: &str, input: &Value) -> Option<String>`: `name` for `find`, `text` for `search`, and else `file`. The
  first 200 characters, without control characters. Never another argument: `text` of `replace_node` is code.

- [ ] Tests: the command line has `--include-partial-messages` behind `--verbose`. The lines of the ruling above, with a text, a
  `read_node` and a text, give `BeginsToSpeak, Piece, Piece, Words, Called(None), Called(Some("src/clock.rs")), BeginsToSpeak,
  Piece, Words`. The same cut into pieces of 1 byte gives the same. A `thinking` block gives `Thinks`, and its text is not told. A
  tool that is not the core's is told when it begins. `HARMLESS` tools tell nothing. A `stream_event` with a
  `parent_tool_use_id`, or of a shape that is not known, tells nothing. Without partial lines all is as before. `about` has no
  code of a `replace_node` or a `create_file`, and the two inputs of the last line of the review focus give one clean line.
- [ ] Run `cargo test --test agent_programs`: it fails. Write it. It passes, with `--test tasks --test tasks_runs`; commit.

### Task 2: the task keeps it, and tells it at a pace

**Files:** `src/tasks/internals/domain/{task,held_tasks,shared_tasks}.rs`, new `pace.rs`, `src/tasks/main.rs`, `mod.rs`,
`src/tasks/commands/{give_task,wait_for_news}.rs`, new `src/tasks/queries/news_due.rs`; tests new `tests/tasks_progress.rs`,
`tests/support/moved_clock.rs` (gets `forward_by(Duration)`).

**Interfaces:**

- `Task::doing: Doing`, `Doing::{Thinks, Calls { tool: String, about: Option<String> }, Says}`, re-exported by `tasks`.
  `State::Working { tool }` stays, for the panel.
- `Task::words` grows with the pieces. They are gathered beside the task, and take the place of the last saying with their first
  letter that is no blank. 8 KiB at most, as now.
- `news_due(&Tasks) -> NewsDue`, `NewsDue::{Nothing, Now, In(Duration)}`. `NEWS_APART` is 100 ms, in `Tasks::real`.
  `Tasks::in_memory` has none, and `Tasks::with_news_apart(self, Duration) -> Tasks` sets it.
- `wait_for_news(&Tasks) -> Option<Vec<Task>>` as now. It waits for news, then until that is due or a task is over, whichever is
  first, and then gives what there is. The clock is read before the lock is taken.

- [ ] Tests, over a program played from a script: the order of `doing` and `words` through a thought, a call, words, a call and
  words; `words` keep the last saying until the next has a letter; pieces and then their `Words` are the same text once; words
  over 8 KiB end at a whole letter; `stop` while it speaks.
- [ ] Tests of the pace with 100 ms and a moved clock: the first news is `Now`; a piece 40 ms later is `In(60 ms)`, and 60 ms on
  `Now`; an end is `Now` at once, and so is that its changes were followed; with the clock set back it is never more than 100 ms.
- [ ] Run them: they fail. Write it. They pass, with `--test tasks --test tasks_ends --test tasks_runs`; commit.

### Task 3: a push with what was added

**Files:** `src/protocol/messages.rs`, `src/protocol/main.rs`, `src/protocol/commands/{push_tasks,answer,serve}.rs`,
`src/protocol/internals/adapters/{watchers,socket_link,in_memory_link}.rs`, `src/notes/internals/domain/told.rs` (to new
`src/kernel/words.rs`), `view/src/tasks.rs`, `view/src/view/{from_core,browsing}.rs`; tests new `tests/protocol_progress.rs`,
`tests/protocol_tasks.rs`, `view/tests/tasks_in_the_panel.rs`.

**Interfaces:**

- `WireTask::doing: Option<WireDoing>`, left out where there is none. `WireDoing { is: String, tool: Option<String>, about:
  Option<String> }` with `is` one of `thinks`, `calls`, `says`.
- `Push::Progress { tasks: Vec<WireProgress> }`, `WireProgress { task: u64, doing: WireDoing, from: usize, text: String }`: the
  words are those of before up to byte `from`, and then `text`. As JSON
  `{"push":"progress","tasks":[{"task":2,"doing":{"is":"says"},"from":12,"text":" back"}]}`. A task with nothing new is not in it.
- `Request::Watch { document: String, progress: bool }`, `progress` left out where it is false. Both adapters that open a
  connection to watch send `true`.
- `Push::is_for(&self, watching: &Watching) -> bool` in place of `is_for_a_watcher_of`, `Watching { document: String, progress:
  bool }`. Who does not hear progress is pushed `Push::Tasks` in its place.
- `Protocol` keeps the tasks that it pushed last under the lock of `one_telling_at_a_time`. `push_tasks` sends `Progress` where
  only `doing`, `tool` and `words` are others, and else `Tasks`. A new `Watch` has it send `Tasks`.
- `Tasks::take_progress(&mut self, &[WireProgress])` in the view. One that does not fit (`from` past the end or inside a letter, or
  a task that is not known) is left, and the next list has all of it. A call sets `tool` too.
- `kernel::words::text_of_words(&str) -> String` is `text_of_a_block` under a name for both crates.

- [ ] Tests: the JSON of both, and of a `watch` with and without `progress`; three pieces are one list and then two small pushes,
  and the words that a client puts together are those of `tasks_now`; a saying that replaces another has `from` 0 or what both
  begin with; `é` is never cut; a window that opens while an agent writes has all the words, and the next push fits for it and for
  the one from before; a watcher without `progress` gets lists alone; `the_messages_have_nothing_private` holds for both.
- [ ] Run them: they fail. Write it. They pass, with `cargo test -p sorcerer-ide-view --test tasks_in_the_panel`; commit.

### Task 4: one line, and the words, below the block

**Files:** new `view/src/doing.rs`, new `view/src/progress.rs`, `view/src/{layout,shown_document,frame,tasks}.rs`,
`view/src/selections/text.rs`, `view/src/view/{from_core,reviewing}.rs`; tests new `view/tests/progress.rs`, `view/tests/held_row.rs`.

**Interfaces:**

- `doing::doing_text(&WireDoing) -> String`, by the table above.
- `Progress::{Does(String), Says(String)}`, and `progress::of_the_blocks(&Tasks, &[WireBlock]) -> BTreeMap<u64, Progress>`: for each
  block that is `at_work`, by the newest task whose `in_block` it is, and `Does("thinking")` where there is none. `Says` has
  `text_of_words` of the words. A closed block has none.
- `Row::Doing { block: u64, text: String }`, one row, cut with `…` at the last column.
- In the layout `Below::{Nothing, TheLine(String), TheAnswer(Box<BlockLayout>, Box<WireBlock>)}` on a `BlockLayout`. The answer is a
  `WireBlock` with number 0, the role `answer` and the file of its question, laid out by `BlockLayout::of`. So its header, its
  breaks and its colors are those of the block to come.
- `rows_of_a_block(shown, rows, below)`: header, rows, `below`, gap. `below` is 0, 1 for the line, and for an answer its gap, its
  header and its rows. `BlockText::rows_below` carries it to `DocumentText`, which has no text, no cursor and no match there.
- `DocumentLayout::with_progress(self, &[WireBlock], &BTreeMap<u64, Progress>, &dyn Colors)` lays out nothing but what is below.
- `RowSeen::at` becomes `SeenAt::{Text(Position), OfAnAnswer { asked: u64, byte: usize }}`. `rows_to_hold` has the rows of words in
  their order from the top too. With the top row among the words the row drawn there is the header of the answer.

- [ ] Tests: the rows of the two pictures in the spec's part 2; each tool's words; `gg`, `G`, `j`, `V`, a copy of all and a search
  for a word of the answer know nothing of these rows, and a click on them goes where one on a gap does; a closed block shows its
  header alone, and the line once it is opened; the wheel reaches the last word; a narrower window breaks the words anew.
- [ ] Tests of what stays: with the cursor in sight, above and below, its row stays through a line, 40 rows of words and the line
  again; with it out of sight the first row that is seen stays, also where that is the 12th of the words; two agents at once;
  `Frame::scrolled` is the same through it all.
- [ ] Run them: they fail. Write it. They pass, with `--test wrapped_rows --test closed_block --test held_row` and the whole view
  crate once; commit.

### Task 5: the block takes the place of the words

**Files:** `view/src/progress.rs`, `view/src/view/from_core.rs`, `view/src/selections/through_the_list.rs`; tests
`view/tests/progress.rs`, `view/tests/support/two_buffers.rs`.

The core tells of the end in up to three pushes: the role is `done`, the answer's block is there, the task is over. The window can
paint between any two.

**Interfaces:** `of_the_blocks` keeps `Says` for a block that is `done` while its task is still listed with words and no block is
the answer `of` it. Any other state has nothing below. `SeenAt::OfAnAnswer` is found in the block `of` that question once it is there.

- [ ] Tests over the core in the process: the rows of the frame are the same after each of those pushes, but for the header of the
  question, for an answer of prose, one with a list and an open code fence, one with a tab and `\r\n`, one of 8 KiB, and one
  scrolled to its middle. An answer with code of the task behind it: the rows above that code are the same. Where the agent failed
  or was stopped, or ended with no words, nothing is below, and the row of the cursor stays. `u` after the end is about what the
  person did last.
- [ ] A test over made-up runs, with a fixed seed: 300 runs of 30 steps (a piece, a call, a key that moves, the wheel, an end,
  another question). After each thing that arrives the cursor, if it was seen, is on its row, and every block is there once.
- [ ] Run them: they fail. Write it. They pass; commit.

### Task 6: the clock in the header and in the status row

**Files:** new `view/src/clock.rs`, `view/src/{input,frame,role_header,layout,tasks,buffers,star}.rs`,
`view/src/view/the_view.rs`; tests `view/tests/{stars,role_header,progress}.rs`.

**Interfaces:**

- `Input::TimeIs { seconds: u64 }`, since the start of 1970, UTC. Both views take it. It is no key: nothing that has begun ends.
- `clock::clock_text(since: u64, now: u64) -> String`.
- `Row::Header` gets `block: u64` (0 for the answer that is still written) and `at_work: Option<AtWork>`, `AtWork { clock:
  Option<String> }`, with the blanks before the clock in it, so that it ends at the last column. A header that is too long is cut
  with `…` two blanks before the clock.
- `Frame::is_at_work: bool`, whether the status row counts a clock.

- [ ] Tests: 0, 4, 750 and 3,750 seconds are `0:00`, `0:04`, `12:30` and `1:02:30`; a `since` later than now is `0:00`; the header
  is `✦ question  src/clock.rs:35` with the clock at column 80 of 80, and in 24 columns the clock is whole; the status is
  `main  1 block  ✦ 1 at work 0:04`, with two at work that of the one that began first; without `TimeIs` there is no clock; at the
  end the header is `● question  answered 01-01 18:04`; an open prompt has the status row for itself.
- [ ] Run them: they fail. Write it. They pass; commit.

### Task 7: the header glows, and the window has the time

**Files:** new `window/src/glowing.rs`, `window/src/{timings,theme,frame_element,painted_rows,document_window,messages}.rs`; tests new
`window/tests/at_work.rs`, `window/tests/theme.rs`.

**Interfaces:**

- `LIGHT: Duration` 2,600 ms, `A_SECOND` for the clock, in `timings.rs`.
- `Palette::at_work(&self) -> Hsla`, `Palette::at_work_band(&self) -> Hsla`, by the ruling on the color.
- `glowing::light_at(since_it_began: Duration, width: Pixels) -> Range<Pixels>`: 45 % of the width, which goes from 110 % of itself
  before the left edge to 330 % of itself, with a soft start and end. It is painted as two gradients, clear to peak and peak to
  clear, clipped to the band and behind the letters.
- `DocumentWindow::follow_the_work(&mut self, &Window, &Context<DocumentWindow>)`, called where `follow_the_stars` is. The time comes
  from a `fn() -> SystemTime` that the tests set, and is given to the views before each paint when its second is another.
- While a header with the light is painted each paint asks for the next frame. Else one timer runs to the next full second. Neither
  runs with nobody at work or in a window that is not the active one. A window that becomes active is told the time at once.

- [ ] Tests: the band and the letters have the two colors, also for the header with the cursor; the light is before the left edge at
  0, begins at 49.5 % of the width at 1.3 s and is past the right edge just before 2.6 s; scrolled out of sight there is one paint
  in a second; with reduced motion too, with no light; with nobody at work, and once the window is left, no frame is asked for and
  no timer is there over 10 s; the last agent ends and the same holds. In all themes, light and dark, the letters have a contrast
  of 4.5 on the band, and of 3 under the light (`window/tests/theme.rs`).
- [ ] Run `cargo test -p sorcerer-ide-window --test at_work --test stars --test theme`: they fail. Write it. They pass.
- [ ] `--measure-typing` in a repository in the temporary folder, with an agent at work in sight and without: the median differs by
  less than 1 ms. Write both numbers in `docs/measurements/`; commit.

### Task 8: the line is pushed out, and the glow fades

**Files:** new `window/src/lines_pushed.rs`, `window/src/{pane_motion,frame_element,glowing,timings}.rs`; tests
`window/tests/at_work.rs`.

**Interfaces:**

- `LINE_PUSH: Duration` 220 ms, `GLOW_FADE: Duration` 500 ms.
- `PaneMotion` keeps, by the number of a block, the line painted last and the one that goes, and when a glow ended. What was not on
  the screen in the paint before has neither. A line that changes while another goes out begins anew from the one that is seen.
- The line that goes moves 14 px up and fades. The new one comes 14 px from below. Both are clipped to their row, and the text
  around them does not move.

- [ ] Tests: at 110 ms both are painted in the row, and at 220 ms one; the line that gives way to words goes at once; at 250 ms after
  the end the band is between the two colors, at 500 ms it is `header_band` and no frame is asked for; a pane that opens, a block
  that scrolls into sight and reduced motion have none of it.
- [ ] Run them: they fail. Write it. They pass; commit.

### Task 9: the whole way, and the documents

**Files:** `CLAUDE.md`, `docs/architecture.md`, `.sorcerer/scry.toml`, `view/tests/whole_way.rs`.

- [ ] A test over both views: a question from the code with `space q`, its line, its words, its answer, with the keys in the code all
  along. The cursor of the code never moves, and the status row of the code has the clock.
- [ ] The documents say: the two things that move by themselves (the stars, and what shows an agent at work); what is drawn below a
  block and is no text; that progress is a push of its own and who gets it; the pace; what the view takes from the kernel
  (`words.rs`). The rule in `scry.toml` on the one timer names both.
- [ ] `cargo fmt --all --check`, clippy with `--target x86_64-pc-windows-msvc` (see the memory "Windows lint on this Mac"), and the
  tests of all three crates; commit.
- [ ] A review of the whole branch by a fresh Opus agent, with the spec, this plan and the review focus. Repair what it finds.
- [ ] Merge once the checks on Linux and Windows and the conventions pass, install the core and the window together, and hand over.

**Hand run, by eye:** a question whose agent reads three files; a long answer, read from its top while it is written; typing in the
code meanwhile; a question that is stopped from the panel (`space r`, then `s`); the window left and come back to; each theme, light
and dark; and the three timings.
