# Review what agents changed, in a panel: Implementation Plan
> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.

**Goal:** `space r` lists what agents changed, by agent and definition; `a` accepts, `x` rejects, and a bar marks each
line not reviewed (issue #40).

**Architecture:** A new feature `review`, above `documents` and `agents`, keeps for each file its hunks: runs of lines
that agents wrote, with the reviewed lines they stand for. It follows every event after `documents`, by one rule for
each author. A reject is a typed edit of `documents`' history; an accept changes no text. The view reads the list.

**Spec:** [the design "Work with agents"](../specs/2026-12-29-work-with-agents-design.md), section 1. No new dependency.
Version A below is `fixed_clock.rs` of the tests: 38 lines, `fn at` on 28-31 (its doc comment on 28), `fn now` on 35-37,
`self.time` on line 36.
## Global constraints
- The rules of `CLAUDE.md` hold. Files change only through the `mcp__sorcerer__` tools; save before `cargo` and `git`.
- The review's lock is taken before `documents`' and `workspace`'s, never after, and never while `tell` runs. Its
  store's lock is taken before it. No file is parsed with it held. No key in the code and no command below takes it.
- `review`'s domain uses the kernel, std and what `workspace` re-exports. New message fields are `#[serde(default)]`.
- Features, commands, queries and ports are made with `spellbook new`, and module lines with `spellbook sync`.
- Tests: the files touched while working; before the commit the changed crates once, with `cargo build --workspace`,
  fmt, clippy, `spellbook check` and `sync --check`. No test sleeps; the clock is `FixedClock`.
- One signed-off commit for each task; the last has `Closes #40`. Each task changes the documents that it makes untrue.
## Review focus
1. The two texts are the same outside the hunks after every change, whoever made it, and no rule drops an old line.
2. Nothing is reviewed that a person did not type in or accept: not by `u`, a discard, the disk or a start.
3. A reject is known as one before anybody follows its edit, and `u` after it gives the bytes and the hunks back.
4. A key acts on the hunks that were read (`seen`), also with keys typed ahead, a second window and a working agent.
5. A change is followed once, in order, by the thread that joins or by a command that caught up; a panic loses none.
## Task 1: A change says what it takes back, and the definitions of lines (core, `workspace`)
**Files:** `src/workspace/internals/domain/changes.rs`, `author.rs`, `taking_back.rs`, `definition.rs`; a new
`queries/definitions_holding.rs`. Tests: `workspace_take_back.rs`, `workspace_definitions.rs`.\
**Produces:** `ChangeMade.takes_back: Option<ChangeNumber>`, and the same field on `Event::FileChanged`.
`definitions_holding(workspace: &Workspace, request: &DefinitionsHoldingRequest) -> Result<Vec<Option<Definition>>,
Refusal>` with `DefinitionsHoldingRequest { file: FilePath, version: Version, lines: Vec<(usize, usize)> }`.
- [ ] `(` typed into version A is change 1 with `takes_back: None`; taking it back is change 2 with `Some(1)`; taking
  that back is change 3 with `Some(2)`. A change by a session or the disk has `None`.
- [ ] `definitions_holding` gives, for each pair in order, the smallest definition whose own lines have both. Version
  A: `(36, 36)` and `(35, 37)` give `fn now`; `(28, 30)` `fn at`; `(30, 32)` `impl FixedClock`; `(31, 35)` and `(3, 3)`
  none. Typed edits are parsed in a copy with no lock held, and it is refused as `definition_at` is.
## Task 2: Typed edits of files as one step of the history (core, `documents`)
**Files:** a new `src/documents/commands/type_in_files.rs`; `internals/domain/groups.rs`, `own_changes.rs`,
`held_documents.rs`; `commands/undo.rs`. Tests: a new `tests/documents_in_files.rs`.\
**Produces:** `type_in_files(documents: &Documents, request: &TypeInFilesRequest) -> Result<TypedInFiles,
DocumentsRefusal>`; `TypeInFilesRequest { document: DocumentName, edits: Vec<TextEdit>, seen: LastChanges, author:
Author }`; `TypedInFiles { group: GroupNumber, changes: Vec<BlockChange>, files: Vec<FileEdited> }`. `Step::PutBack`.
- [ ] All edits or none, by `edit_text_unless_changed` with `seen`: a file that moved on is `TextChanged`, and nothing
  is typed. It is a closed group of its own and drops the undone groups. It does not loop: its caller works out anew.
- [ ] A text that goes into a block's bytes is the block's own edit; a file with no block in the document is edited all
  the same. `undo` and `redo` turn it as a `Typed` group, and the reply names each file whose text no shown block has.
- [ ] Version A, blocks `now` and `at`: replace line 36 by two lines and line 29 by one, in one call: one group; `u`
  gives version A; `ctrl-r`; `u`. The same with no block of the file. Edits in two files, the second moved on: none.
## Task 3: The hunks and their rules (core, a new feature `review`)
**Files:** `src/review/internals/domain/hunk.rs`, `file_hunks.rs`, `agent.rs`, `taken.rs`, `held_review.rs`;
`commands/follow_changes.rs`; `queries/lines_to_review.rs`; `main.rs`. Tests: a new `tests/review_following.rs`.\
**Produces:** `Review::in_memory(workspace, agents, documents, clock)`, each an `Arc`. `HunkNumber(u64)`, from 1, never
used twice. `AgentSeen { run: u64, session: SessionNumber }`. `Hunk { number, first_line: usize, new: Vec<String>, old:
Vec<String>, by: BTreeSet<AgentSeen> }`. `FileHunks { followed: LastChange, hunks, taken: BTreeMap<ChangeNumber, Taken>
}` with `after(&self, change: &ChangeMade, run: u64) -> FileHunks`. `Taken::{Out(Vec<Hunk>), PutBack(Vec<HunkNumber>)}`.
`follow_changes(review, events: &[Event])`. `lines_to_review(review, file) -> MarkedLines { change, lines, taken_out }`.
- [ ] Lines are whole: an edit touches each line with a byte of its range, and for an empty range the line of its point.
- [ ] Rule 1, session 1 on version A: line 36 replaced by `let time = self.time;` and `time`, indented as it was: one
  hunk, `first_line` 36, 2 new lines, old `["        self.time"]`; `lines` is `[(36, 37)]`. Replaced by the same
  text: no hunk. `fn at` deleted with its doc comment: a hunk with no new lines and 4 old ones, `taken_out` `[28]`.
- [ ] Session 2 then changes line 37: one hunk by both, old lines unchanged. A change of line 35 joins it: lines 35-37,
  old lines 35 and 36 of version A. A change of line 29 is a second hunk.
- [ ] Rule 2, after the first case: a person types in line 37: the hunk is line 36 with the old line. In line 36
  instead: the hunk is line 37 with the old line. `dd` on both: no hunk. A letter in line 3 moves nothing, and a new
  line above line 36 moves the hunk to 37-38.
- [ ] Rule 3: the disk rewrites line 36 of the hunk: one hunk, the same old line and names. The disk changes line 3: no
  hunk. A person's change that is a guess (`discard_edits`) goes by rule 2.
- [ ] Rule 4: a person's change that took lines out of hunks keeps `Taken::Out` under its number, for `KEPT_CHANGES`
  changes. One with `takes_back` of it puts those hunks back, numbers too, and keeps `Taken::PutBack`; taking that back
  takes them out again. Type in line 37, `u`: the hunk of 36-37 as before. `dG` from line 34, `u`, `ctrl-r`, `u`.
- [ ] `followed` skips a change that the file has. A random test of rules 1 to 4: the live text with every hunk turned
  back is the text that the same changes give with the agents' left out, where no person or disk touched a hunk.
## Task 4: The list, accept and reject (core)
**Files:** `src/review/queries/to_review.rs`; `commands/accept.rs`, `reject.rs`; `internals/domain/row.rs`,
`refusal.rs`. Tests: a new `tests/review_deciding.rs`.\
**Produces:** `to_review(review: &Review) -> ToReview { groups: Vec<Group> }`, `Group { by: Vec<AgentNow>, rows:
Vec<Row> }`, `AgentNow { agent: AgentSeen, client: Option<String>, first_change: SystemTime }`, `Row { file, what:
RowIs, lines: (usize, usize), hunks: Vec<Hunk>, seen: Seen }`, `RowIs::{Definition { word, name }, RestOfFile, NewFile,
DeletedFile, Renamed { from }}`. `RowSeen { file, hunks: Vec<HunkNumber>, seen }`. `accept(review, &[RowSeen]) ->
Decided { done, changed }` and `reject(review, &RejectRequest { document, rows }) -> Result<Rejected { decided, typed:
Option<TypedInFiles> }, ReviewRefusal>`.
- [ ] `to_review` copies the state, lets the lock go, takes each file through what waits (`text_and_changes`), and
  asks `definitions_holding` for each hunk's lines, or the line it stands before. `NotParsing`, and no definition, is
  `RestOfFile`. Groups: by first agent; rows: by file and line. `seen` hashes the hunks' numbers, old and new lines.
- [ ] The first case of task 3 lists one group of session 1 and one row, `fn now`, lines 35-38. With session 2's change
  of line 29: two groups, `fn now` and `fn at`. With session 2 in line 37 as well: `fn now` is under both agents.
- [ ] `accept`: under the lock, catch each file up (`changes_after`), then drop the hunks of each row whose hash is
  `seen`; the others are `changed`. No text changes, and `Undo` after it undoes the typing before it.
- [ ] `reject`: the same check, then one `type_in_files` with, for each hunk, its old lines in place of its new ones,
  measured at the change caught up to, with the lock held. `TextChanged`: catch up and check again, 3 times, then
  `NotNow`. The hunks go as `Taken::Out` under the edit's number, which `followed` then is: its event changes nothing.
- [ ] Reject `fn now`: version A, byte for byte, and no hunk. `Undo`: the two lines and the hunk again. `Redo`.
  Reject of a hunk with no new lines (the deleted `fn at`): the 4 lines are back, once. `Undo`, `Redo`.
- [ ] A person edits line 37, then rejects: line 36 is `self.time` again and the person's line stays. The agent
  changes the hunk after the list was read: `changed`, and nothing is typed. It changes `fn at` instead: the reject
  of `fn now` is made. A reject of two rows, one changed: the other is made and both are named.
## Task 5: Files made, deleted and renamed by an agent (core)
**Files:** `src/review/internals/domain/file_mark.rs`, `held_review.rs`; `commands/follow_changes.rs`, `accept.rs`,
`reject.rs`; `queries/to_review.rs`. Tests: a new `tests/review_files.rs`.\
**Produces:** `FileMark::{Made { by }, Deleted { by, text: String, hunks: FileHunks }, Renamed { by, from: FilePath }}`.
- [ ] By a session: `FileCreated` gives the mark and one hunk of all its lines (`text_and_changes`), and a person's
  line in it takes the mark away; `FileDeleted` keeps the text and the hunks; `FileRenamed` moves hunks and marks. By a
  person or the disk no mark is made. A file made at a deleted path has the mark's hunks again, before its change.
- [ ] Accept drops the mark, and for `NewFile` its hunk. Reject of `NewFile` is `delete_file` as the person; of
  `DeletedFile` `create_file` with the text, and its hunks again; of `Renamed` `rename_file` back. A refusal of
  `workspace` is given as it is, and the row stays. None of the three is in the history.
- [ ] A new file of 3 lines, rejected: gone from the in-memory disk. A deleted version A with a hunk in `fn now`,
  rejected: version A's live text, unsaved, with that hunk. Renamed and rejected while the old path is taken: refused.
## Task 6: The store, a start, and the thread that joins (core)
**Files:** `src/review/internals/ports/review_store.rs`, `adapters/json_review_store.rs`,
`in_memory_review_store.rs`, `domain/kept_review.rs`; `commands/keep_review.rs`, `restore_review.rs`; `src/main.rs`;
`src/workspace/internals/adapters/watched_folder.rs`. Tests: a new `tests/review_kept.rs`; `program.rs`.\
**Produces:** the port `ReviewStore`: `kept(&self) -> Option<KeptReview>`, `keep(&self, &KeptReview)`, `saved_text(
&self, &FilePath) -> Option<String>`, `keep_saved_text(&self, &FilePath, Option<&str>)`. `KeptReview { run, next_hunk,
agents: Vec<AgentNow>, files: Vec<KeptFile { file, saved: Version, hunks, mark }> }`. `Review::real(.., root: &Path)`.
- [ ] `FileSaved`: the file's hunks at that version are its kept ones, with a copy of the text; with none both go. An
  accept takes its hunks out of the kept ones too. `keep_review` writes as `keep_documents` does, with the lock free.
- [ ] Rule 7: a change that leaves a file at its kept version gives it the kept hunks. Unsaved `dG` over a saved
  hunk, then `discard_edits`: the hunk is there. An agent's unsaved hunk, then `discard_edits`: no hunk.
- [ ] `restore_review`, once, before the core says that it serves: the run is the kept one plus 1. A file with the
  kept version has its hunks. With another text, `diff` from the copy is followed as the disk's change. A file gone
  waits, held by `hold_file`. With no copy, a hunk stays whose new lines stand at its lines, and a fault is said once.
- [ ] A store of a later format, one that cannot be read, a second core and no Git folder: as `documents.json`.
- [ ] `src/main.rs`: `tell_of` calls `review`'s `follow_changes` after `documents`', then `keep_review`. After a panic
  there the file is followed again from `changes_after`. The watcher gives no hint for the store and its copies.
- [ ] A hunk, a save, a new core on that disk: listed under run 1; a new session 1 is another agent. Line 3 changed
  meanwhile: the hunk is on its lines. Its own lines changed: one hunk, the old line kept. 60,000 lines: one hunk kept.
## Task 7: On the wire and on the command line (core)
**Files:** `src/protocol/messages.rs`, `commands/answer.rs`, `push.rs`, `main.rs`; `src/cli/queries/`; `src/main.rs`.
Tests: a new `tests/protocol_review.rs`; `protocol_pushes.rs`, `cli_requests.rs`, `cli_replies.rs`.\
**Produces:** `Request::ToReview`, `Request::Accept { rows: Vec<WireRowSeen> }`, `Request::Reject { document, rows }`;
`Answer::ToReview { groups: Vec<WireReviewGroup> }`, `Answer::Accepted { done, changed }`, `Answer::Rejected { done,
changed, group: Option<u64>, changes: Vec<WireBlockChange> }`. `Push::ToReview { file, change: u64, lines: Vec<[u64;
2]>, taken_out: Vec<u64> }`. `WireBlock.to_review` and `.taken_out`, in the lines of the file.
- [ ] The push goes to every connection that watches, from the thread that joins, after each followed change of a file
  that has hunks or just lost its last. A reject is answered, then `pass_told_on` is called.
- [ ] `sorcerer-ide review` prints the groups and rows, and only reads. Accept and reject have no command there.
## Task 8: The bars, `] c` and `[ c` (view and window)
**Files:** a new `view/src/to_review.rs`; `view/src/frame.rs`, `exchange.rs`, `view/`, `actions/`, `keys/vim.toml`;
`window/src/painted_rows.rs`, `theme.rs`, `built_in_themes/`. Tests: a new `view/tests/to_review.rs`; `window.rs`.\
**Produces:** `Row::Line.margin: Margin`, one of `Nothing`, `ToReview` and `TakenOutAbove`. The actions
`move next_to_review` and `move previous_to_review`. The theme color `to_review`, light and dark.
- [ ] A push is taken when its `change` is not below the last change the view has of that file. Until then the view
  moves the marks by the lines its own edit adds or takes out, and drops those on the lines it touched.
- [ ] `] c` goes to the first line of the next hunk in the document, over blocks, and `[ c` back. At the last one the
  status row says `no more to review below`. The status row ends with `5 to review`, the hunks in the shown blocks.
- [ ] An agent's change of line 36 in a shown block: bars on 36 and 37 in the next frame after the push, in the margin
  that was left empty, and no text moves. A letter typed in line 37: its bar goes in the same frame. `u`: it is back.
## Task 9: The panel (view)
**Files:** a new `view/src/review_panel.rs`; `view/src/question.rs`, `context.rs`, `frame.rs`, `exchange.rs`;
`view/src/keys/built_in.rs`, `lookup.rs`, `vim.toml`; `view/src/actions/`; `view/src/view/`; `window/src/`; the
documents named in `CLAUDE.md`. Tests: a new `view/tests/review_panel.rs`; `menu.rs`, `mapping.rs`, `random_keys.rs`.\
**Produces:** the context `panel` with `closed` and `review`; while it is not `closed`, only layers whose condition
names `panel` are in force. The actions `review`, `row down|up`, `open_row`, `accept`, `reject`, `go_to_code`,
`read_again` and `close_panel`. `Frame.panel: Option<Panel>` with `Panel { title, rows: Vec<PanelRow>, cursor }`.
- [ ] `keys."space r" = { do = "review", name = "review what agents changed" }`; a layer with `when = "panel ==
  review"` binds `j`, `k`, `tab`, `a`, `x`, `enter`, `g`, `q`, `u` and `ctrl-r`. Any other key is `cancel`: it stays.
- [ ] The frames of the design, from task 4's list. An earlier run: `session 1 of 12-29 14:05`. None: `nothing here`.
- [ ] `a` and `x` send the row's hunks and `seen`; on a header, every row below it, after `accept 3 changes of session
  2? y/n` (the question of `space d`; `y` only). `x` on `NewFile` asks `delete src/x.rs, 40 lines? y/n`.
- [ ] The rows done leave the list and the cursor stays at its place. A row that came back `changed` is marked
  `changed: g reads it again`, and a second key on it is not sent. The list is replaced only by `g`.
- [ ] A push with the panel open changes the title to end with `the code changed since: g reads it again`, and no
  row. `a`, `a` typed fast accept two rows as they were read; had an agent changed the second, it comes back `changed`.
- [ ] `enter` closes the panel and puts the cursor on the row's first line to review. Where no block shows it, the
  definition is added at the bottom first (`AddBlock`), and the file for `RestOfFile` and `NewFile`.
- [ ] `u` after `x` brings the rows' text back, and the status row reads `undid a reject in fixed_clock.rs`.
- [ ] The documents get the feature `review`, its lock's order, the store, the messages, the keys and the context.
