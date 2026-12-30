# Give an agent a task from the editor: Implementation Plan
> **For agentic workers:** use superpowers:executing-plans. Steps use checkboxes.
**Goal:** `space t` gives an agent a task about the code at the cursor; the panel of #40 shows it, `s` stops it (#41).\
**Architecture:** `agents` gets the port `AgentPrograms`, and tickets by which it knows the session of a program that it
started. A new feature `tasks`, above `agents` and `documents`, keeps the tasks of this run. The adapter reads each program
on a thread of its own and tells `tasks`; one more thread of `src/main.rs` pushes what is new. `review` knows no tasks.\
**Spec:** [the design "Work with agents"](../specs/2026-12-29-work-with-agents-design.md), section 2. **Order:** tasks 1 to 4
need nothing of #40 that is not built; task 5 needs its task 7, and task 7 its task 9.
## Where the design cannot hold, and the smallest change
1. **Any process of the user can say a task's number**, `tools --task 2` typed in time. The bridge says a ticket instead: 32
   random hex digits, good for one session. `ps` shows it to the same user, who can reach the requests socket anyway: it
   keeps sessions apart, and is no wall against that user.
2. **The flags leave more than the ten tools** (by the documentation, not tried). `--strict-mcp-config` still loads the
   program's own server for publishing pages, and hooks run without `--bare`, which cannot use the person's login. So one
   flag more: `--settings '{"disableAllHooks":true,"enableArtifact":false}'`. Hooks that an organization manages still run. A
   call of a tool that is not the core's stops the task: that tells of a leak, and does not prevent it.
3. **`"command":"sorcerer-ide"` is looked up in PATH**, which may have another version. It is the running core's own path.
4. **The core reads PATH,** and nothing else, to find `claude`. A relative entry would run a file of the repository.
5. **"`stop` stops every agent first"**: a `stop` refused for unsaved edits would have stopped them for nothing. The
   workspace is closed first, which can be refused, then the agents are stopped, and then the core ends.
6. **`working 14 s` needs a clock that ticks**, and the view has none. It is `working since 14:05: replace_node`.
7. **Messages:** `a` on a header with no rows needs `ForgetTask`, and the push must carry the tasks, not only their count.
8. **Windows:** the core does not serve there, so no task and no program can start. Sockets there will need a job object.
## Global constraints
- The rules of `CLAUDE.md` hold: changes through the `mcp__sorcerer__` tools, `spellbook new` and `sync`, one signed-off
  commit for each task, each with the documents that it makes untrue; the last has `Closes #41`.
- The lock of `tasks` is the last one taken: no other feature, no port and no `heard` is called with it held.
- No test calls a model, uses the network or sleeps. The double has the real command line and the real reader of lines, over
  bytes that the test gives. Only `tests/program.rs` starts a program for a task: a script that stands in for `claude`, in a
  PATH that has nothing else. Nobody runs `claude` before the list at the end, with the owner.
- The core writes nothing of a task to a log, standard error or a file, but its name in the review's store. New dependencies,
  both in `Cargo.lock` already: `getrandom`, and `rustix` (`process`) for Unix. No `unsafe`.
## Task 1: An agent's name outlives its session (core, `agents` and `review`; worth merging alone)
Today `about` asks the open sessions only, so a session that closes before its last change is followed is listed without a
name. A program that ends right after its last edit would do that each time.\
**Files:** `src/agents/internals/domain/connected_sessions.rs`; a new `queries/name_of_session.rs`;
`src/review/queries/to_review.rs`. Tests: `agents.rs`, `review_deciding.rs`.\
**Produces:** `name_of_session(agents: &Agents, session: SessionNumber) -> Option<String>`, kept for the core's run.
- [ ] `a_closed_session_keeps_its_name`: session 1 named `claude-code 2.1`, closed: the name is given, `sessions` is empty,
  and it may call nothing. One that never said a name: `None`.
- [ ] `a_change_followed_after_its_session_closed_has_the_name`: change, close, follow: the group has the name.
## Task 2: The session that the core expects (core, `agents`, `tool_server`, `cli`)
**Files:** a new port `src/platform/ports/random_bytes.rs` with a system and a counted adapter; `src/agents/`: the domain
`ticket.rs` and `expected_sessions.rs`, a file for each command and query below; `src/tool_server/`: `serve_tools.rs`,
`bridge.rs`, the port `session_link.rs` and its adapters; `request_of_arguments.rs`; `src/main.rs`. Tests: `agents.rs`,
`tool_server_sessions.rs`, `tool_server_unix_socket.rs`, `cli_requests.rs`.\
**Produces:** `RandomBytes::sixteen(&self) -> [u8; 16]`. `Ticket`, whose `Debug` does not show it, with `Ticket::read(&str)
-> Option<Ticket>`. `expect_session(agents, name: &str) -> Ticket`; `claim_session(agents, &ClaimSessionRequest { session,
ticket }) -> Claimed::{Yes, No}`; `session_of_ticket(agents, &Ticket) -> Option<SessionNumber>`; `expect_no_more(agents,
&Ticket)`. `Invocation::Tools { ticket: Option<String> }`; `bridge(tool_server, first_line: Option<&str>)`.\
**On the wire,** the bridge's own first line, before any input. It is a notification, so nothing answers it:
`{"jsonrpc":"2.0","method":"sorcerer/claim","params":{"ticket":"9f0c4e…"}}`
- [ ] Only the first line of a connection can claim. A wrong, used or withdrawn ticket ends the session with no reply; the
  bridge then says `the core closed the connection` on standard error, and nothing on standard output. A session that claimed
  has the expected name (`task 2  make now monotonic`), also after `initialize`.
- [ ] `a_ticket_is_good_for_one_session`; `a_wrong_ticket_ends_the_connection`; `two_claims_at_once_give_one_session`;
  `a_claim_on_the_second_line_does_nothing`; `a_session_without_a_ticket_is_as_before`.
- [ ] `the_bridge_claims_before_its_input`: the core reads the claim, then `initialize`, in that order, and three pings still
  give three replies. `tools --task` with no value, or one that is not 32 hex digits, ends with 2.
## Task 3: The program behind a port (core, `agents`)
**Files:** `src/agents/`: the port `agent_programs.rs`; the domain `program_said.rs`, `program_start.rs`; the adapters
`claude_command.rs`, `claude_output.rs` (its lines), `claude_program.rs` (Unix), `refused_agent_programs.rs` (elsewhere),
`in_memory_agent_programs.rs`; `commands/start_program.rs`. Tests: `tests/agent_programs.rs`.\
**Produces:** the port `AgentPrograms`: `start(&self, &ProgramStart, heard: Heard) -> Result<Arc<dyn RunningProgram>,
NotStarted>`, with `Heard = Box<dyn Fn(ProgramSaid) + Send>`, called in order; its last call, always made and made once, is
`Ended`, when the program is gone. `RunningProgram::stop(&self, StopHow)` returns at once, and again is harmless.
`ProgramStart { instruction: String, ticket: Ticket, conversation: ConversationId, tools: Vec<String> }`.
`ProgramSaid::{Words(String), Called(ToolCalled), Ended(ProgramEnd)}`; `ToolCalled::{OfTheCore(String), Other(String)}`;
`ProgramEnd::{Answered(String), Failed(WhyFailed)}`; `WhyFailed::{NotLoggedIn, LimitReached, ServiceFailed, NoAnswer}`;
`StopHow::{EndTheTurn, AtOnce}`; `NotStarted::{NotFound, NotOnThisSystem, Failed}`. `Agents::real(root: &Path)`. The double,
`TestPrograms`: `prints(program, bytes)`, `ends`, `started() -> Vec<StartedAs { arguments, input }>`, `stops`, `is_missing`.
- [ ] **The command line** is the design's, with changes 2 and 3 and `"alwaysLoad":true` for the server, so that its tools
  are there from the start. The ten names are handed down from `src/main.rs`: `agents` does not rest on `tool_server`.
- [ ] **The instruction is only ever on standard input**, written by a thread of its own and then closed. So `-x`, quotes and
  line ends are bytes like any others, and there is no shell.
- [ ] **The reader** takes `assistant` lines (`text` blocks, the `name` of `tool_use` blocks, the word in `error`) and the
  last `result` (`is_error`, `result`). It skips any other line: not JSON, not UTF-8, another `type`, `system` among them. A
  line over 16 MiB is dropped as it comes, and never held. `authentication_failed` is `NotLoggedIn`, `rate_limit` and
  `billing_error` are `LimitReached`, any other fault is `ServiceFailed`, and an end with no `result` is `NoAnswer`.
  `ToolSearch`, `WaitForMcpServers` and `EndConversation` are harmless and not told.
- [ ] **Finding it:** at each start, `program_on_the_path(path: &OsStr, name: &str)`: the first absolute entry that has it.
- [ ] **The process:** in the root, standard error to nowhere, in the core's own process group, so that `ctrl-c` and a closed
  terminal reach it too. `EndTheTurn` is an interrupt, 2 seconds later the end signal, 2 more later a kill; `AtOnce` begins
  with the end signal. After a `result`, a closed output or a panic of the reader it has 10 seconds, and then `AtOnce`. A
  signal is sent only under the lock that also reaps, so never to another process's number.
- [ ] Its one child, the bridge, ends with it. By the documentation the program sends it an interrupt at its end, the end
  signal 100 ms later and then a kill, and does not close its input first; a bridge that is ended so signals nobody. When
  the program is killed, the input closes and the bridge ends by that. A grandchild that holds the output
  open does not hold up the end: once the program is reaped, reading goes on for 1 second at most.
- [ ] Tests: `the_command_line_is_this` (whole, for a core at `/a b/sorcerer-ide`, whose JSON reads back);
  `the_instruction_is_no_argument` (`-p "x"\n--tools Bash`: in `input` byte for byte, in no argument); `a_run_that_works`;
  `broken_and_long_lines_are_skipped` (half a line, `[]`, no text, 17 MiB, then a `result`); `a_line_in_three_pieces_is_one`;
  `an_end_without_a_result_is_no_answer`; `each_fault_has_its_kind`; `nothing_of_the_first_message_is_told`;
  `only_absolute_folders_of_the_path_count` (nothing is run; not `.`, an empty entry or a folder `claude`).
## Task 4: The tasks (core, `documents` and a new feature `tasks`)
**Files:** `src/documents/queries/place_in_block.rs`, which shares its way to the file with `definition_in_block.rs`;
`src/tasks/`: the domain `task.rs`, `held_tasks.rs`, `instruction.rs` and `refusal.rs`, a file for each command and query
below, `news.rs`, `main.rs`. Tests: new `tests/tasks.rs` and `tests/documents_place.rs`.\
**Produces:** `place_in_block(documents, &PlaceInBlockRequest { document, block, version, last_change, finding, range }) ->
Result<PlaceInFile { file, lines, definition: Option<Definition> }, DocumentsRefusal>`. `give_task(tasks, &GiveTaskRequest {
place: PlaceInBlockRequest, instruction: String }) -> Result<Task, TasksRefusal>`; `stop_task` and `forget_task(tasks,
TaskNumber) -> Result<(), TasksRefusal>`; `stop_every_task(tasks)`, which waits until all are gone; `tasks_now(tasks) ->
Vec<Task>`. `Task { number, title, place, instruction, given_at, state, words, session: Option<SessionNumber>, conversation
}`. `State::{Starting, Working { tool: Option<String> }, Stopping, Done, Stopped, Failed(Why)}`; `Why` is a `WhyFailed`,
`NoTools` or `OtherTool(String)`. `TasksRefusal::{TooMany, BadInstruction, NoSuchTask, StillWorking, NotStarted(NotStarted),
Closing, Documents(DocumentsRefusal)}`. `wait_for_news(tasks) -> Option<Vec<Task>>` and `end_news(tasks)`, as `Announced` has
them: many changes between two waits are one piece of news.
- [ ] `give_task`: the place; one of 4 slots, under the lock; a ticket; the start, with no lock held. A stop that came
  meanwhile is sent now. A refused start gives slot and ticket back, and nobody sees the task. A ticket ends with its task.
- [ ] The text sent: the fixed paragraph, the file, lines, word, name and node id, whether the lines were selected, then the
  instruction. So it never begins with a `/`. Where the file does not parse there is no definition, only lines.
- [ ] An instruction is 1 to 4,096 bytes and not only blanks. The title is its first line that has text, without control
  characters, 64 at most. The words kept are the last text, 8 KiB of it. The 20 newest tasks are kept, and all that run.
- [ ] `Done` with a ticket that nobody claimed is `Failed(NoTools)`, and so is an end with no answer when the session is
  closed or never came. `Called(Other)` stops it and ends as `OtherTool`. After
  `s` any end is `Stopped`. One that hangs has no time limit: its header keeps the time, and the person stops it.
- [ ] Tests: `the_place_of_a_selection` (36-37 in `fn now`; 30-32 in `impl FixedClock`; 31-35 in none; typed edits);
  `a_task_that_works_and_is_done`; `a_question_is_the_last_words`; `a_fifth_is_refused`; `a_missing_program_leaves_no_task`
  and no ticket; `stopped_while_it_starts`; `one_that_never_ends_is_stopping_until_it_is_gone`; `it_ended_without_its_tools`;
  `a_tool_that_is_not_the_core_s_stops_it`; `stop_every_task_waits_for_all`, and `give_task` is then `Closing`;
  `the_twenty_first_drops_the_oldest_that_ended`; `its_changes_have_its_name` (one group).
## Task 5: On the wire, and the program (core)
**Files:** `src/protocol/`: `messages.rs`, `answer.rs`, a new `commands/push_tasks.rs`, `main.rs`; `src/main.rs`;
`view/src/link/in_process_core.rs`. Tests: a new `protocol_tasks.rs`; `protocol_pushes.rs`, `program.rs`.\
**The messages,** new fields with `#[serde(default)]`; `range` is in bytes of the block, empty for the cursor alone:
```
{"ask":"give_task","document":"main","block":1,"version":"5613ed51","last_change":0,"finding":0,"range":[44,44],
 "instruction":"make now monotonic"}  ->  {"ok":{"task_given":{"task":{…}}}}
{"ask":"stop_task","task":2}  ->  {"ok":"task_stopping"}      {"ask":"forget_task","task":2}  ->  {"ok":"task_forgotten"}
{"push":"tasks","working":1,"tasks":[{"number":2,"title":"make now monotonic","file":"src/a.rs","lines":[35,37],
 "instruction":"make now monotonic","given_at":1798571100,"state":"working","tool":"nodes","why":null,"words":"","session":3}]}
```
`state` is `starting`, `working`, `stopping`, `done`, `stopped` or `failed`. A refusal's `reason` is `too_many_tasks`,
`bad_instruction`, `no_such_task`, `task_still_working`, `program_not_found`, `program_not_started`, `not_on_this_system` or
`closing`. `WireReviewGroup` gains `task: Option<u64>`, for a group whose one agent is a task's session of this run.
- [ ] The push is the whole list (250 KB at the very most), to every connection that watches, and again after each `Watch`.
- [ ] No text on the wire has the ticket, the conversation, a folder outside the repository or the program's fault. One
  function writes `not logged in: run claude in a terminal` and its like, by kind. No tool and no command gives a task.
- [ ] `src/main.rs`: a thread `pass_tasks_on` waits for news and pushes; a panic ends that push only. A guard calls
  `stop_every_task` with `AtOnce` once `serve` has returned, before the agents' sessions end, also after a panic.
- [ ] `giving_a_task_is_answered_and_pushed`; `each_refusal_has_its_reason`; `a_new_window_is_told_of_the_tasks`;
  `a_group_has_its_task`; `a_refused_stop_stops_no_task`; `the_messages_have_nothing_private` (the double prints a folder, an
  account and a ticket). In `program.rs` `with_no_program_the_task_is_refused`: the core's `PATH` is one empty folder, so
  nothing can start; `give_task` is `program_not_found`, and `stop` ends the core.
## Task 6: `space t` (view)
**Files:** `view/src/prompt.rs`, a new `view/src/view/giving_a_task.rs`, `view/from_core.rs`, `exchange.rs`, `frame.rs`,
`actions/`, `keys/vim.toml`; `window/src/frame_element.rs`. Tests: a new `giving_a_task.rs`; `prompt.rs`, `menu.rs`.\
**Produces:** the action `give_task`, `keys."space t" = { do = "give_task", name = "give an agent a task" }` where `prompt ==
closed` and nobody types; `AsksFor::ATask { label: String, about: Covered }`; the frame's `prompt_mark` is a `String`.
- [ ] The label comes from `DefinitionAt`, asked as `space d` asks it: `task for fn now: `; with a selection inside it, `task
  for lines 36-37 of fn now: `; else `task for line 3 of fixed_clock.rs: `. Of a selection over two blocks it is the part in
  the first. Keys typed before the answer wait and go into the line.
- [ ] The place follows changes as a selection does. If nothing is left of it, `enter` says `the code of this task is gone`.
  `enter` on blanks closes the prompt. The status row ends with `1 task working`, from the push, and with nothing at 0.
- [ ] The prompt closes on `task_given` and on nothing else: after a refusal or a closed connection the line is still there,
  and the status row has the core's text, `the claude program was not found`. No task is sent twice.
- [ ] `a_task_for_the_definition`; `a_task_for_a_selection`; `where_there_is_no_definition`; `keys_typed_ahead`;
  `an_agent_moves_the_code_meanwhile` (lines above are added: the range sent is that of the new version);
  `a_refusal_keeps_the_line`; `quotes_and_a_dash_are_sent_as_typed`; `escape_gives_nothing`; `the_status_row_counts`.
## Task 7: The tasks in the panel (view, documents)
**Files:** `view/src/review_panel.rs`, `question.rs`, `exchange.rs`, `keys/vim.toml`, `actions/`; the documents named in
`CLAUDE.md`. Tests: `view/tests/review_panel.rs`, `menu.rs`, `random_keys.rs`.\
**Produces:** `PanelRow` for a task's header; the action `stop_task`, bound to `s` in the panel's layer.
- [ ] The tasks come first, the newest on top, each with its group's rows; then the other groups, a forgotten task's too.
- [ ] The header: `starting`, `working since 14:05: replace_node`, `stopping`, `done: ` or `stopped: ` with the first line of
  the words, or `failed: ` with why. `s stops it` stands only where it does. A push changes the headers and no row.
- [ ] `tab` shows the instruction and the words, all lines, above the rows. `a` and `x` on a header with no rows send
  `ForgetTask`, or say `the task is still working`; with rows they are #40's. `s` elsewhere does nothing.
- [ ] `the_header_goes_through_its_states`; `a_push_moves_no_row_and_keeps_the_cursor`; `tab_shows_all_the_words`;
  `s_stops_the_task_and_its_rows_stay`; `a_task_with_no_rows_is_forgotten`; `a_row_by_two_sessions_is_in_no_task`.
- [ ] `docs/architecture.md` and the files in step with it get the feature, ticket, thread, lock and these limits: when the core
  is killed, a program that ignores the end signal of its bridge runs on with no tools until its turn ends; it keeps its own
  transcript, with the person's words, for 30 days; `s` can take 4 seconds.
## What only a real run can show: once, with the owner, after their yes (each run uses their account)
1. The ten tools are there, and no other is: ask it to list them. No hook runs. How long is it from `enter` to `working`?
2. The bridge starts in the root and finds the socket, its ticket is taken, and the panel has the task's name.
3. The lines have the form that task 3 reads, a long `replace_node` among them. Logged out: the header says so.
4. `s` during an answer and during a tool call: what is printed, and after how long the program is gone.
5. `sorcerer-ide stop`, `ctrl-c` and closing the core's terminal, and `kill -9` of the core, with a task at work: after 5
   seconds `ps` shows no `claude` and no `sorcerer-ide tools`. On Linux too.
6. A core started from inside an agent's session, whose environment says so (`CLAUDECODE`): does the program start?
7. `@src/a.rs` in an instruction: does the program add the text from the disk, without unsaved edits? Does this repository's
   `CLAUDE.md` send it after things that it cannot do?
8. Two tasks at once on neighboring functions, and a question answered by a second task.

## The first real run, step by step
Do these once, by hand, in a scratch repository with a core that serves it. Write down what you see.

1. Run the core's own command line for `claude` in a terminal, with the prompt `say hi` on its standard input. The first line
   it prints (`init`) must list the ten `mcp__sorcerer__` tools and one server. Besides them it may list `ToolSearch`,
   `WaitForMcpServers` and `EndConversation`. Note any other name.
2. Give a task, and while it works run `ps -o pid,ppid,command`. There must be one `sorcerer-ide tools --task`, and its
   parent must be `claude` itself, not a shell. Look again after several tool calls: it must still be the same one.
3. With a task at work, end the core with `kill -9`. Within 5 seconds no `claude` and no `sorcerer-ide tools` may be left.
   Then start the core again, give a task, and end only the bridge with `kill`. The task should end as `failed`. If it ends
   as `done`, that is known limit 16 of the design, seen for real: tell of it.
4. Give a task in a Markdown section whose heading is `@README.md`, and one whose words name `@src/a.rs`. Ask the agent
   whether it was given the text of a file before it called a tool. It must say no.
5. Ask the agent which instructions it was given. The repository's `CLAUDE.md` must be there only after the agent read it with
   its tools. Note whether your own `~/.claude/CLAUDE.md` and the project's memory are there.
6. Press `s` while the agent answers, and once more, with another task, while it calls a tool. Each task must be `stopped`
   within 4 seconds. Note the last line that the program printed.
7. In the shell that starts the core, run `env | grep -E 'ANTHROPIC|CLAUDE'`. It must print nothing, or only what you know
   of. A key that is set there is used before your login.
