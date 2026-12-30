# Finding definitions and files: Implementation Plan

> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** `space a` finds any definition of the repository by a few letters and `space f` any file, and `enter` puts it
below the block with the cursor, or goes to where the document shows it already (issue #37).

**Architecture:** A new feature `definitions`, above `workspace` and below `protocol`, holds the paths and definitions
of the repository as one value, which a thread of its own replaces part by part. The core sends the best 50 rows, and
the view shows them in the prompt with rows that is there now. `documents` decides what adding means where text is
shown already.

**Spec:** [the design](../specs/2026-12-29-find-and-open-anything-design.md), section 1. It rests on #36. Checked
against `main` at `b4c0e03`, after the review panel (#40) and the tasks (#41), and built after smooth movement (#47).

## What changes in the design

The model stays, and these rules take the place of cases. The new wording in section 1:

- *What is seen*, third point, at its end: `Those blocks go away, as #36 has it: they follow their file, and an older
  undo still finds its text. Only a text that a block shows in part is refused.` The fourth point, at its end: `It adds
  below the block with the cursor by the same rules, so each of its rows can be chosen, also one marked (in the
  document).`
- *What matches*, for its last paragraph: `A row has a short name and a long one: now and FixedClock::now, or clock.rs
  and the whole path. The first word is looked for in both, and the better counts. Of two that are as good, the one
  found in the shorter text comes first, and then the order of the paths. The other words only have to be there.` So
  `FixedClock` comes before `FixedClock::at`, and `the file's own name counts for more` needs no rule of its own.
- *When it reads*, from `After that`: `After that it reads again when a window has the core look at the disk: when it
  gets the focus, when a list opens, and after an add that was refused. A reading lists the files and reads those whose
  mark is another. No answer waits for it. The watcher has no part in it.`
- *While it still reads*: `Until the first reading has ended the answer is marked as not complete, and the list says
  "reading the repository". The paths are there first, and then the definitions. The core pushes a line when either is
  another than before, and a list that is open asks again.`
- *The paragraph on waiting in line*, for its end: `The rows say which line they are of. While that is not the line as
  it is, the view asks for that line as soon as nothing else is awaited, and enter, ctrl-n and ctrl-p wait. A push or a
  refused add makes the rows of no line.`
- *Messages*: `Find { what, typed }`, with no document, as no answer rests on one. `AddBlock` names a definition by its
  node, and a whole file by its path alone: that is the file as it is now, so it is never out of date. `An add that is
  refused, for whatever reason, leaves the list open with its line, says why, and the rows are asked for again.`

## Global constraints

- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools, with a core serving; save before
  `cargo` and `git`. The feature, its commands, queries and port come from the generators (`spellbook new …`), and the
  module lists from `spellbook sync`.
- No file is read or parsed with the lock of the list or of the documents held, but for the one read in `add_block` of a
  file that is open by then. A search and a reading take no command lock, so no key waits for them.
- The lock of `definitions` is held to take or to swap a value, and for nothing else. No port and no other feature is
  called under it, so it has no place in the order of the locks.
- New message fields are `#[serde(default)]`. The store's format does not change.
- No file of `view/src` names a mode, and no key is handled outside the mapping.
- Tests: the files touched while working; before the commit the changed crates once (`cargo test -p sorcerer-ide`, and
  `-p sorcerer-ide-view -p sorcerer-ide-window` where they changed), with `cargo build --workspace`, fmt, clippy,
  `spellbook check` and `sync --check`.
- One signed-off commit for each task; the last has `Closes #37`. Each task changes the documents that it makes untrue.
- Where the window goes after an add or to a block that was there is a jump, and the rule of smooth movement decides
  it: only what a person scrolled slides (`Frame::scrolled`).

## Review focus

1. The end of a reading and the answer to a search cross: no list stays at `reading the repository`, or at old rows. The
   list is swapped before the push, and a push waits behind the reply that is being made.
2. A search is asked again only for another line, a push or a refused add, and a reading starts only for a look: no
   loop, also while a build writes files.
3. A block goes away for a larger one: an older undo changes only text that is shown, and no two shown blocks overlap.
4. `enter` never takes a row that was found for another line, nor one of the list that was open before this one.
5. What is typed behind `enter` goes into the block that comes, and nowhere when the add is refused.
6. From the review panel, letters typed behind `space a` or `space f` accept, reject and stop nothing.

## Task 1: Where a block goes, and text that is there already

**Files:** `src/documents/commands/add_block.rs`; `internals/domain/document.rs`, `block.rs`, `blocks_turned.rs`;
`src/documents/mod.rs`; `src/protocol/messages.rs`, `commands/answer.rs`; `src/cli/queries/request_of_arguments.rs`,
`reply_text.rs`; `view/src/exchange.rs`, `opening.rs`, `review_step.rs`, `choosing.rs`, `prompt.rs`,
`view/src/view/for_actions.rs`, `from_core.rs`; `benches/type_in_blocks/running_core.rs`.
Tests: a new `tests/documents_adding.rs`; `documents.rs`, `protocol_documents.rs`, `cli_requests.rs`, `cli_replies.rs`,
`view/tests/choosing.rs`.

**Reused:** `Block::holds_more_than`, `Block::apart_from`, `Document::with_block_away` and the rule of
`that_make_way_for`, all built for #36.

**Produces:** `Place::{Top, Bottom, Below(BlockNumber)}`, and `WirePlace::Below(u64)`, as JSON `{"below":3}`.
`AddBlockRequest.node: Option<HeldNode>` and `Request::AddBlock.node: Option<WireNode>`; `None` is the whole file.
`add_block(..) -> Result<Added, DocumentsRefusal>` with `Added { block: BlockNow, at: usize }`; `Answer::BlockAdded`
gains `at`.
`Document::with_block(file, measured, text, place) -> Result<Placed, DocumentsRefusal>` with
`Placed::{New(Document, Block), ShownAlready(BlockNumber)}`.

- [ ] One rule, over the shown blocks of the file that overlap the new one. If one of them has every byte of the new
  lines, it shows them already. Else, if the new one holds each of them, they go away and it stands where the first of
  them stood, whatever `place` says. Else `BlockOverlaps` names the first that is shown in part. A whole file holds
  every block of it, a lost one too, which `holds_more_than` says already.
- [ ] They go through `with_block_away(number, Some(text))` and are in no group: adding is not in the history. Share the
  search for those in the way with `that_make_way_for`, and do not write it twice.
- [ ] `at` is the first byte of the lines that is no blank, counted in the block that shows them, for a new block too.
- [ ] `add_block` opens the file with one `open_lines` before the documents' lock is taken, so the one under it parses
  nothing. Test `a_key_does_not_wait_for_the_parse_of_an_added_file`: during the parse (`during_the_next`) another block
  is typed in, and that ends before the add does.
- [ ] `Below` a block that is not shown is refused as `NoSuchBlock`, unless the text is there already or takes the place
  of others: the place is asked only where it counts. `ShownAlready` changes nothing and tells nobody.
- [ ] Tests in `documents_adding.rs`, on version A of `fixed_clock.rs`, with a second file as block 1:
  - `below_a_block`: `now` below 1, with a block 2 under it, gives the order `[1, 3, 2]`, and lines 35 to 37.
  - `what_is_shown_already_is_not_added`: `now` again gives block 3 and `at` 4; the list and its number are as before, and
    nothing is told.
  - `a_definition_in_a_file_that_is_shown`: with the whole file shown, `now` gives that block and `at` 990.
  - `a_larger_one_takes_the_place_of_the_smaller`: `at` and `now` are blocks 2 and 3 with another file's 4 between them;
    the `impl` gives `[1, 5, 4]`, in one `BlocksChanged`.
  - `a_text_shown_in_part_is_refused`: `BlockOverlaps`, and the document is as it was.
  - `typing_in_a_block_that_went`: typed in `now`, then the file added: `u` takes the typing back, the file's block shows
    it, and the order is as before the `u`. The save writes the typing.
  - `a_block_taken_out_stays_away`: `now` removed, the file added, undo: `now` is not in the list.
  - `a_section_and_the_one_in_it`: Markdown `## B` at the end of `# T`, a line typed at the end of `B`, `T` added, undo,
    redo: after the finding the line is in `T`, and in it alone.
  - `two_windows_add_at_once`: two connections add `now` and the `impl`, in either order: one block is left, the `impl`.
  - `the_whole_file_needs_no_node`: `node: None` after the file has changed adds the file as it is now.
- [ ] These tests of `tests/documents.rs` say the old rule and get the new one: `a_function_inside_the_files_block_
  overlaps_it`, `the_whole_file_overlaps_a_function_in_it`, `a_function_added_twice_overlaps_itself`; in
  `documents_finding.rs` the one of a lost block, `…in_the_way_of_nothing_but_the_whole_file`. Every other
  `AddBlockRequest { … }` and `Request::AddBlock { … }` in tests, supports and benches takes `Some(node)`.
- [ ] The command line's `add` has the same arguments, and says `it is there already, in block 3` when nothing was added.
- [ ] View: `add_to_document` adds below the block with the first head, or at the bottom with no cursor. The cursor
  lands at `at`, also in a block that was there. In `Choosing` the stepping over marked rows goes (`choosable_before`,
  `can_be_chosen`): a choice is an index. The mark `(in the document)` stays. **`ChoiceIs::NotToBeChosen` stays too**: the
  prompt of a task shows its notice as such a row.
- [ ] The opening keeps its own rule (`block_at_the_top`), and the review panel keeps `ReviewStep::Add` with the smallest
  free node at the `Bottom`. Neither sends an add that could take a block away.

## Task 2: The definitions of one file (core, `workspace`)

**Files:** new `src/workspace/queries/definitions_of.rs` and `file_mark.rs`; new
`internals/domain/listed_definition.rs` and `file_mark.rs`; `internals/domain/line_facts.rs`, `definition.rs`;
`internals/adapters/language.rs`; `queries/nodes_of_whole_lines.rs`; `src/workspace/mod.rs`. Tests:
`tests/workspace_definitions.rs`, `workspace_real_disk.rs`.

**Reused:** `definition_kinds` of #36, `unit_that_goes`, and `held_or_on_the_disk` of `nodes_of_whole_lines`, which is to
move to where both queries can call it.

**Produces:** `ListedDefinition { node: NodeId, name: String, inside: Option<String>, word: String }`. It is a type of
its own: `Definition` also has the lines and their hash, which a list of 200,000 has no use for, and has a function
called `around`.
`definitions_of(&Workspace, &FilePath) -> Result<Vec<ListedDefinition>, Refusal>`.
`FileMark::{Held(Version), OnDisk(DiskStamp)}` and `file_mark(&Workspace, &FilePath) -> Result<Option<FileMark>,
Refusal>`.

- [ ] In the order of the file, and only those that have their lines to themselves, so each can be added. Test
  `one_that_shares_its_line_is_left_out`: `mod a { fn b() {} }` gives `a` alone.
- [ ] `inside` is, in Rust, the name of the nearest definition around it, and for an `impl` its type without bounds and
  arguments. Test `the_name_around_a_method`: `now` in `impl Clock for FixedClock` has `FixedClock`; `len` in
  `impl<T> List<T>` has `List`; a free `fn` has `None`; so has every definition in Markdown and TOML.
- [ ] A held file gives its text with unsaved edits, and the disk is not looked at. Any other is read and stays closed.
  A file that does not parse gives none. Test `a_language_without_definitions_is_not_read`: a JSON file gives none, and
  `reads_of` is 0. Test `it_stays_closed`: `unsaved_files` and the open files are as before.
- [ ] `file_mark` reads no bytes. Test `what_changes_a_mark`: typing in a held file does, saving it does not, another
  text on the disk does, a file that is gone has `None`. Closing or opening a file changes it too: that costs one more
  reading of that file and nothing else.

## Task 3: The list of the repository (core, `definitions`)

**Files:** a new feature `src/definitions/`: `mod.rs`, `main.rs`; `commands/read_the_repository.rs`,
`ask_for_a_reading.rs`, `wait_for_a_reading.rs`, `end_readings.rs`; `queries/find.rs`; in `internals/`:
`domain/shared_list.rs`, `domain/repository.rs`, `domain/fit.rs`, `ports/workers.rs`, `adapters/thread_workers.rs`,
`adapters/workers_in_turn.rs`; `src/lib.rs`; `CLAUDE.md`, `rules.toml`, `scry.toml`, `docs/architecture.md`. Tests: new
`tests/definitions_fit.rs`, `tests/definitions_reading.rs`.

**The model:** the pattern of `tasks` (`SharedTasks`, `wait_for_news`, `end_news`). One value behind one `Mutex` with a
`Condvar`: the repository as an `Arc`, and whether a reading is `Due`, `NotDue` or `Ended`. So there is no port for the
asks, and `real` and `in_memory` both give one value.

**Produces:** `Definitions::real(Arc<Workspace>) -> Definitions`, and `in_memory`, with its work done in turn. A new one
has a reading due.
`ask_for_a_reading(&Definitions)`. `wait_for_a_reading(&Definitions) -> Option<ReadingDue>`, which blocks, and gives
`None` once `end_readings(&Definitions)` was called.
`read_the_repository(&Definitions, tell: impl Fn(What)) -> Result<(), Refusal>`. `What::{Definitions, Files}`.
`find(&Definitions, &FindRequest { what, typed }) -> Result<FoundRows, Refusal>`; `FoundRows { rows: Vec<FoundRow>,
complete: bool }`; `FoundRow { name, word, file, node: Option<NodeId>, in_name, in_file }`, the last two
`Vec<Range<usize>>`.

- [ ] Ranking, a test for each in `definitions_fit.rs`:
  - `now` gives `now`, `now_or_never`, `run_now`, `unknown`, `narrow`, in that order.
  - `fc` finds `fixed_clock` and `FixedClock` as starts of words, before `ifcfg`. `HTTPServer` has the words `HTTP` and
    `Server`.
  - `fixedclock` gives the struct, then `FixedClock::at`. `now clock` gives the three rows of the design, in its order.
  - `Now` does not find `now`. `clo` for files finds `ports/clock.rs` before `clones/a.rs`.
  - `İ` in a name: every mark begins and ends at a character of the name as it is written.
- [ ] A row of a file has an empty `name` and `word`. With nothing typed: the first 50 in the order of the paths. The
  order is total: fit, characters of the text it was found in, path, place in the file.
- [ ] `find` takes the `Arc` and lets go of the lock before it matches. Marks are worked out for the 50 alone.
- [ ] A reading, as steps of one level: list the files and swap the paths in, those still there with what they had; tell
  `Files` if the paths are others; then, in parts of 256 files over the `Workers`, ask for each mark, and where it is
  another for the definitions, the mark always first; swap each part in; at the end tell `Definitions` if a file was read
  or went. The first reading tells both. `tell` is called with no lock held. The version is held once for each file.
- [ ] Two readings never run at once: a lock of its own is held for a whole reading, so a test may make one beside the
  thread.
- [ ] Tests in `definitions_reading.rs`, with the disk in memory:
  - `only_what_changed_is_read`: one file changed, one made, one renamed, one deleted between two readings: the rows are
    right, and `reads_of` is 1 for all others.
  - `a_reading_with_nothing_new_tells_nothing`.
  - `unsaved_edits_are_found`; `a_file_made_here_and_not_saved_is_found`, as a file and by its definitions.
  - `a_file_typed_broken_is_found_as_a_file`, and its definitions are back once it parses.
  - `a_file_that_changes_while_it_is_read` and `one_that_goes_while_it_is_read`: the next reading has it right.
  - `a_file_that_is_no_text`: a `.rs` file that is not UTF-8 has no definitions, and is read again only for another mark.
  - `two_asks_are_one_more_reading`; `an_end_is_heard_at_the_next_part`: with 600 files and the end called while the
    first part is read, no file of the third is read.
  - `a_listing_that_is_refused_leaves_the_list`; with no list before it `find` is refused as `FilesNotListed`.
  - `a_job_that_panics_ends_alone` (`panic_when_read`): its file keeps what it had, and the next reading tries it again.
  - In `workspace_real_disk.rs`: `an_ignored_file_is_not_listed`.
- [ ] `ThreadWorkers` uses half of the machine's threads, at least 1.
- [ ] The vocabulary that this domain takes from `workspace` (`FilePath`, `FileMark`, `ListedDefinition`, `Refusal`) goes
  into the lists in `CLAUDE.md`, the comment of `rules.toml`, `scry.toml` and `docs/architecture.md`.

## Task 4: Finding over the link (core)

**Files:** `src/protocol/main.rs`, `messages.rs`, `commands/answer.rs`, a new `commands/push_list_read.rs`;
`src/cli/queries/reply_text.rs`; `src/main.rs`; `view/src/link/in_process_core.rs`, `socket_core_link.rs`;
`view/tests/support/core.rs`, `window/tests/support/core.rs`, and each other caller of `Protocol::real` and
`Protocol::in_memory` (about 15, in `tests/`, `view/`, `window/` and `benches/`). Tests: `tests/protocol_answer.rs`, a new
`tests/protocol_finding.rs`, `program.rs`.

**Produces:** `Request::Find { what: WireWhat, typed: String }`, `WireWhat::{Definitions, Files}`; `Answer::Found {
rows: Vec<WireFound>, complete: bool }`; `WireFound` with the fields of `FoundRow`; `Push::ListRead { what: WireWhat }`,
for which `Push::is_for_a_watcher_of` is `true`, as for `Tasks`. `Protocol::real` and `in_memory` take `definitions`
after `documents`.

- [ ] `LookAtTheDisk` also calls `ask_for_a_reading`, and is still answered at once.
- [ ] `src/main.rs` gets a fourth thread, `read_when_asked`: wait, read, push. The first reading is due from the start, so
  nothing waits for it before "serving" is printed. A reading that panics is reported by a `…_text` function and the
  thread goes on, by `going_on_after_a_panic`. A guard `EndsReadingsWhenDropped` calls `end_readings`, beside the three
  that are there. `InProcessCore` has the same thread, and ends it in its `drop`.
- [ ] Tests of the protocol: `a_search_has_its_rows`, with the marks and the node; `every_watcher_is_told`, whichever
  document it watches; `a_look_has_the_repository_read_again`; `a_push_is_behind_the_reply_that_is_being_made`.
- [ ] Tests of the program: with 300 files a watcher that asks, and once more after `ListRead`, has the row. A file made
  with no window told: after `LookAtTheDisk` a `ListRead` comes, and the row is there. With nothing changed no push comes
  before the reply to the next request. `stop` during the first reading ends the core.
- [ ] A core that runs now sends `ListRead` of itself soon after it starts. Tests of the program and
  `benches/type_in_blocks/running_core.rs` (`read_a_push` takes the next push for the key's own) pass over it or wait for
  it first.
- [ ] `TestCore` keeps its `Definitions` and gets `read_the_repository()`, which makes a reading on the test's thread. A
  test calls it after it has put its files on the disk. After that a look finds nothing new, so no push comes at a
  moment that nobody chose.
- [ ] `docs/architecture.md`: the stack, the thread, the messages, and what `definitions` is as built. `CLAUDE.md`: a short
  rule for the thread, in step with `scry.toml`.

## Task 5: `space a` and `space f` (view and window)

**Files:** a new `view/src/finding.rs` (the value) and `view/src/view/finding.rs` (what the view does with it);
`view/src/prompt.rs`, `exchange.rs`, `frame.rs`, `columns.rs`; `view/src/view/the_view.rs`, `from_core.rs`,
`for_actions.rs`, `giving_a_task.rs`; `view/src/actions/action.rs`, `registry.rs`, `run.rs`; `view/src/keys/vim.toml`;
`window/src/painted_rows.rs`; `README.md`, `CONTRIBUTING.md`, `docs/architecture.md`, `CLAUDE.md` (it says that the list to
add from is the prompt with rows). Tests: a new `view/tests/finding.rs`; `choosing.rs`, `mapping.rs`, `menu.rs`,
`key_list.rs`, `begun_keys.rs`, `list_changes.rs`, `to_review.rs`, `changes.rs`, `deleting.rs`, `review_panel.rs`,
`tasks_in_the_panel.rs`, `random_keys.rs`, `random_panel.rs`; `window/tests/window.rs`, `theme.rs`.

**The model:** what is to be asked follows from what is shown, as with the definition of a task. The list knows the line
that its rows are of. While that is not the line in the prompt, the rows are due, and the next request is a search for
the line as it is at that moment. Nothing about a search is kept in line or counted, so there is none to take back.

**Reused:** the prompt with rows (`Choices`, `Choice`), `shown_around` and `CHOICE_ROWS` for 10 of 50 rows,
`cut_at_the_end` and `length_within` of `columns.rs`, `Ran::PausesAndRunsAgain`, `have_the_core_look`,
`read_again_and_land`, and the layer `list == open`, which has `ctrl-n`, `ctrl-p` and the arrows.

**Produces:** the actions `find_definition` and `find_file`. `AsksFor::ARow(Finding)`, with `Finding { what, rows,
rows_are_of: Option<String>, chosen, complete }`. `Asked::Found { what, typed }`. `Choice` gains `marks:
Vec<Range<usize>>`.

### The keys

| Key | In the document | In the review panel |
|---|---|---|
| `space a` | `find_definition`, `find a definition` | `["close_panel", "find_definition"]`, `close, and find a definition` |
| `space f` (free now) | `find_file`, `open a file` | `["close_panel", "find_file"]`, `close, and open a file` |

- [ ] `space f` has to be bound in the panel's layer too: unbound there it is `cancel`, and the letters behind it would
  accept (`a`), reject (`x`) and stop a task (`s`). `space n` stays free for #39.
- [ ] `add_to_document` has no key, and `:` runs it. The tests of its list open it by a mapping of their own, with
  `parent = "vim"`, or by `:`; what they say of the list stays.
- [ ] Both open like `add_to_document`: an operator or a count that waits is given up, and an indent that nobody typed
  after goes out first.

### Asking and typing

- [ ] Opening calls `have_the_core_look`. No row of actions pauses, so a letter changes the line at once. The old rows stay
  until others come.
- [ ] `View::next_request` gives the exchange's own request, and when that has none, nothing is awaited, and the rows are
  due, it gives `Find` for the line as it is. `View::settled` is false while rows are due. So the search has a place of
  its own behind all else, and is never one of `Wanted`.
- [ ] An answer is taken when a list of its `what` is open, and its rows are then of `typed`, which may be due again. Else
  it is dropped. `ListRead` of the list's `what` makes `rows_are_of` `None`.
- [ ] Rows for another line choose the first. Where only the repository changed, the row with the same file, name and word
  stays chosen, else the first.
- [ ] `prompt_accept` and the two that choose a row give `Ran::PausesAndRunsAgain` while the rows are due (`choose_a_row`
  then returns a `Ran`). With no row left `enter` does nothing.
- [ ] `enter` asks for the add below the block with the first head, or at the bottom with no cursor. The prompt stays open
  until the block has come, as with a task; then it closes, the document is read once, and the cursor lands at `at` with
  the window at it. A block that was there already is the same case.
- [ ] A refused add: the keys in line are let go, the row ends, the list and its line stay, the rows are of no line, and
  the core is to look. The notice is `it changed since it was listed: choose again` for `node_changed`, `read_again`,
  `node_gone`, `no_such_node` and `not_parsing`, and else the core's text. It goes with the next key, as every notice.
- [ ] A refused search closes the list and is said. `escape`, a backspace on the empty line and the close of the
  connection close it, also while an answer is awaited. `is_choosing` and `is_adding_a_block` have the new list and its
  add among theirs, so that what was typed for them is never typed in another block.

### What is drawn

- [ ] The labels are `definitions: ` and `files: `. A row is the name, the word and the path, in columns as wide as the
  widest of the rows shown. A name is at most 40 columns, by its width on the screen, and is cut with `cut_at_the_end`;
  the marks behind the cut go.
- [ ] What there is to say (the notice, a doubt, or `reading the repository` until `complete`) is one last row,
  `NotToBeChosen`, made by the function that the prompt of a task uses for its own. No new field in `Choices`.
- [ ] `choice_rows` of the window keeps that last row when it has too few for all: the others share what is left, and the
  chosen one is among them. Test with a window of 4 rows and the sixth of 10 chosen.
- [ ] The marks are drawn on `found`. In `theme.rs`, `letters_are_read_on_a_match_in_every_theme`: `key_name` and the plain
  letters have a contrast of 4.5 on `found`, in light and dark.

### Tests in `view/tests/finding.rs`

- [ ] `a_definition_is_found_and_added_below`: with two blocks and the cursor in the first, `space a n o w enter` gives
  the order first, `now`, second, and the cursor is on `fn`.
- [ ] `an_empty_document_gets_its_first_block`; `what_is_shown_already_is_gone_to`: no block more, and the head in it.
- [ ] `a_file_is_found_by_its_name`: `space f c l o enter` adds the whole file, with no node in the request.
- [ ] `the_letters_that_matched_are_marked`; `a_long_name_is_cut`, also one of wide characters.
- [ ] `a_repository_that_is_still_read_says_so`: by hand, `complete: false`, then `ListRead`, then one more `Find`, and the
  row is gone.
- [ ] `a_refused_add_leaves_the_list`, with a core: a function that an agent changed, a file deleted, a picture, and the
  block of the cursor taken out by another window. Each has its notice, its line, and rows asked for again.
- [ ] `the_chosen_row_stays_when_the_repository_changes`, and `another_line_chooses_the_first`.

Keys typed ahead of the core's answers, with replies made by hand, so that the test says in which order each comes:

- [ ] `one_search_for_all_that_was_typed`: `space a n o w` is pressed before any answer. `next_request` gives
  `LookAtTheDisk`; after its reply exactly one `Find` for `now`, and after that `None`.
- [ ] `letters_typed_while_a_search_is_awaited`: `Find` for `n` is out, `o` and `w` are pressed, the rows of `n` come and
  are shown, and the next request is `Find` for `now`; none is sent for `no`.
- [ ] `enter_waits_for_the_rows_of_its_line`: `n o` is out, `w enter x` is pressed. The rows of `no` come: no `AddBlock` is
  sent, but `Find` for `now`. Its rows come: `AddBlock` for the first of them. The block comes: one edit, `x`, in that
  block.
- [ ] `behind_an_edit`: `i a escape space a n o w enter i x` is pressed while the `a` is awaited. The requests are the
  edit, the look, one `Find` for `now`, the add and the reading, and the last edit is `x` in the new block. The first
  block has the `a` alone.
- [ ] `ctrl_n_waits_too`: `space a n o w ctrl-n enter` ahead of all answers adds the second row of `now`.
- [ ] `what_is_behind_a_refused_add_is_let_go`: `enter d d` with the add refused: no edit, the line is still `now`.
- [ ] `an_answer_for_a_list_that_was_closed`: `space a n escape space f`, then the rows of `n` for definitions come: the
  list of files has none of them, and asks for its own.
- [ ] `a_push_beside_an_answer`, both ways: the push before the rows leaves them as they are; the push behind them has them
  asked for once more. No third request comes in either.
- [ ] `the_link_closes_while_an_add_is_awaited`: the prompt closes, and no key is typed in the text.
- [ ] `random_keys.rs`: a test beside those of searches and tasks, `finds_at_random_moments_leave_the_text_of_finds_with_a_
  pause_after_each_key`, with `space a`, `space f`, letters, `ctrl-n`, `backspace`, `enter`, `escape` and typing behind
  `enter`. The repository is read before the first key, and both desks then have the same document and text.
- [ ] `random_panel.rs`: `space a` and `space f` join the keys that close the panel, with `a`, `x`, `s` and `u` behind them.
  `what_begins_a_line_closes_the_panel_first` in `tasks_in_the_panel.rs` gets `space f`, and its harmless requests are now
  `LookAtTheDisk` and `Find`.

## Task 6: The measurement

**Files:** new `benches/find.rs`, `benches/find/` and a report in `docs/measurements/`; `Cargo.toml` (`[[bench]]`,
`harness = false`). Reused: `benches/support/harness.rs`, and of `benches/type_in_blocks/running_core.rs` what serves a
repository and asks over the socket, moved to `benches/support/`.

- [ ] It makes a repository of 10,000 files with 200,000 definitions in a temporary folder, the same on every run,
  serves it with the built program in release, and times from the request written to the reply read, over the socket.
- [ ] Rows, as p50, p99 and greatest: one letter that most names have, `fc`, `now clock`, a word that nothing has, and
  the same for files. The budget is 50 ms at the greatest, and the report says what the view and the window add to it.
- [ ] Also: the first reading, a reading with nothing changed and one after 1,000 files changed, the memory before and
  after, and a key typed during the first reading beside one with none.
- [ ] Over the budget, the matching goes over the `Workers`, and is measured again. Commit with `Closes #37`.

## What #39 finds here

Nothing in it is built now. `space n` is free in both layers. `AddBlock` with no node takes a file that was just made
and not saved, and `Below` puts it under the cursor's block. The first screen can name both keys as the mapping does.
