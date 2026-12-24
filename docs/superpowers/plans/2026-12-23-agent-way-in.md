# The Agent's Way In Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Claude Code session started in a repository connects to the running core, is known to it as a session, and lists, reads, replaces and saves through five tools, with its name on every change.

**Architecture:** Two new features. `agents` holds the sessions connected now and what each may call. `tool_server` speaks MCP (one JSON object per line) and maps each tool to one command or query of `workspace`. `sorcerer-ide tools` is a pipe between Claude Code and a second Unix socket. The socket folder, its checks, the one lock and the loop that takes connections move out of `protocol`'s adapter into a `platform` port that both features' adapters use.

**Tech Stack:** Rust 1.100 (edition 2024). No dependency added. No async runtime, no libc.

**Spec:** `docs/superpowers/specs/2026-12-23-agent-way-in-design.md`. Read it first; "§" numbers below refer to it.

## Global Constraints

- Read `CLAUDE.md` first. "How the code reads" applies to every function; doc comments need a worked example; British spelling, plain words.
- New features, commands, queries and feature ports are made with `spellbook new …`, then filled in. Module lines in regions are written by `spellbook sync`, never typed. Where a generator's output does not fit this plan, change the generated file and add a line to the gaps list of Task 11.
- Every commit passes `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `spellbook check` and `spellbook sync --check` ("the full check list" below), and is signed off (`git commit -s`). Stage files by name.
- No I/O outside adapters and `src/main.rs`. Only a `main.rs` (and a test) names an adapter. A feature's `ports/` and `domain/` name nothing of `platform`.
- Only `tests/*_real_disk.rs`, `tests/*_unix_socket*.rs`, `tests/core_sockets.rs` and `tests/program.rs` touch the disk, each test in its own `tempfile::TempDir`. No test sleeps, starts Claude Code or calls a model.
- `src/platform/adapters/fixed_clock.rs` must not change: §2 and the hand run use its ids. Tests use the copy `tests/fixtures/fixed_clock_a.rs.txt` (`VERSION_A`).
- The code must still build on Windows, where the sockets answer `NotOnThisSystem`.
- Nothing private in the repository: no local paths, no personal names, nothing copied from a session's log but what a step names.
- Where a number in the spec disagrees with what the code produces, stop and report it. The ids, lines and counts of §2, §4.4 and §5.5 were checked against the program while this plan was written, and hold.

## Review Focus

1. **An absolute path.** Claude Code's own tools take absolute paths, so an agent will send `/work/ide/src/a.rs`. It is refused, and the refusal says to give the path from the root. Test in Task 7 (`an_absolute_path_is_refused_with_the_way_on`).
2. **Arguments nearly right.** `kind: null` means no kind; `line` for `lines` is refused by name rather than ignored; `lines: [60, 1]` finds nothing and says so. Tests in Task 7 (`null_is_the_same_as_absent`, `an_unknown_argument_is_named`, `no_nodes_says_so`).
3. **Text that JSON must escape.** Quotes, backslashes, `é`, tabs and `\r\n` in a replaced node arrive in the file byte for byte and come back the same from `read_node`. Test in Task 8 (`the_text_crosses_json_unchanged`).
4. **Input ending with a call outstanding.** When Claude Code closes the pipe right after a request, the reply still comes before the bridge ends. Test in Task 9 (`the_bridge_gives_every_reply_before_it_ends`).
5. **A bridge killed, not closed.** After `kill -9` of the bridge the session leaves `sessions`, and what it changed stays, unsaved, for the person. Test in Task 10 (`a_killed_bridge_ends_its_session`).

## Found while planning: a bug on main

`sorcerer-ide nodes src/kernel/kept.rs --kind identifier --lines 1-60` fails about 6 times in 10 on macOS with "the link to the core failed: … Invalid argument (os error 22)" (241 of 400 runs; 1 of 400 for `status`). The client sets a read timeout before each read. macOS refuses that call (EINVAL) once the core has written its reply and closed, although the reply is there to read. A `replace` that was made can therefore be reported as failed. Task 2 fixes it alone, so it can go to main without the rest.

## Decisions this plan makes (open to overrule)

1. **The platform port carries connections, not only paths** (`CoreSockets`: `listen` and `connect`). §5.6 names the folder, its checks and the lock. The loop that takes connections, ends them and wakes itself (about 120 lines) is needed by both adapters too, and with paths alone it would be copied. Each feature's adapter keeps only what differs: how a line is read, how long to wait, what a line means.
2. **The lock is held by whoever listens.** The first `listen` takes it, a second one on the same `CoreSockets` value shares it, and it is let go when the last listener is dropped. Nobody can bind without it, and `src/main.rs` has no lock to remember.
3. **`listen` and `serve` are two commands.** `listen` binds and gives a value; `serve` needs that value. `src/main.rs` prints "serving" between them (issue #3).
4. **The platform port's double is a fixed answer** (`RefusedCoreSockets`), like `FixedClock`. It lets a test check that a refusal reaches the caller; a full in-memory socket would only repeat the features' own in-memory links.
5. **The tools socket is `<16 hex digits>.mcp`**, beside `<16 hex digits>.sock`. It is one byte shorter, so no repository whose first socket fits in 103 bytes fails on the second.
6. **A panic is caught in the command, by the same means on both sides**: `serve` answers that request with the refusal `core_fault` and goes on (issue #4); `serve_tools` ends that session.
7. **A session's line may be 16 MiB**, as a request's may. A longer one gets one error and ends the session, since its id cannot be read.
8. **An unknown argument is refused**, naming the ones the tool takes.
9. **`lines` is an array of two whole numbers**, `[35, 37]`. `sessions` rounds minutes down.
10. **The short form of a node id is read in `workspace`** (`HeldNode`'s file), shared by `cli` and `tool_server`. `cli`'s behaviour does not change.
11. **The bridge ends with 0** when its input ended and when the core stopped; for the second it says so on standard error.
12. **The first half of issue #9 stays open.** Recording a discard as the disk's step would be one word, but it would then say "the file changed outside the editor" after a discard of the person's own edits, which is as wrong as today's text. The second half is closed by Task 5.

---

## File structure

```
src/platform/ports/core_sockets.rs               the port: CoreSockets, Listener, Connection
src/platform/adapters/unix_core_sockets.rs       folder, checks, lock, connection loop (moved)
src/platform/adapters/refused_core_sockets.rs    the double: one refusal for every call
src/protocol/
  main.rs            real(workspace, agents, sockets), in_memory(workspace, agents), Listening
  commands/{listen,serve,answer,send}.rs
  internals/adapters/socket_link.rs              was unix_socket_link.rs: requests as lines
src/workspace/internals/domain/
  author.rs          SessionNumber, Author::Session, FileSaved's author
  held_node.rs       ShortForm: the one reader of 106@5613ed51.76887934
src/agents/
  main.rs            Agents: the clock and the sessions
  commands/{open_session,name_client,close_session}.rs
  queries/{sessions,may_call}.rs
  internals/domain/{session,client,grant}.rs     a session and the cell of them; cleaned name; tools
src/tool_server/
  main.rs            ToolServer: workspace, agents, link; TestSessions for tests
  messages.rs        the JSON of MCP (serde), public as protocol's is
  commands/{listen_for_sessions,serve_tools,stop_serving,bridge,answer_message,call_tool}.rs
  queries/{tools_of_session,tool_text}.rs        what a session is shown; what an agent reads
  internals/domain/{tool,session_line,link_error}.rs
  internals/ports/session_link.rs
  internals/adapters/{socket_session_link,in_memory_session_link}.rs
src/cli/queries/{request_of_arguments,reply_text}.rs   `sessions`, `tools`
src/main.rs                                      two listeners; the bridge
.mcp.json
```

---

### Task 1: The experiment (nothing is built)

**Files:** none in the repository. The script and its log stay in the session's scratch folder. The answers go into the spec (§5.4, §8) and later the report.

**Interfaces:** Produces the answers that fix the rows of Task 8's message table.

- [ ] **Step 1: Write the throwaway server** (Python, standard library only). It appends each line it is sent, and each line it answers, to a log. It logs whether `PATH`, `USER`, `TMPDIR` and `XDG_RUNTIME_DIR` are set in its environment: yes or no, never the values. It answers `initialize` with protocol version `2025-11-25` and the `tools` capability, `tools/list` with one tool `echo_number { n }`, `tools/call` with the number as text, and **anything else that has an id with -32601**.
- [ ] **Step 2: Make a scratch Git repository** with a `.mcp.json` in the form of §5.8 naming the script (server name `sorcerer`), and run the installed Claude Code there, with the `CLAUDE_CODE_*` variables unset and `--model haiku`:
  - print mode, once with `--mcp-config` and once relying on `.mcp.json` alone: "call echo_number with 7";
  - print mode: "start a subagent and have it call echo_number with 8".
- [ ] **Step 3: Answer from the log:** (1) the first message sent, and whether -32601 to `server/discover` leads to `initialize`; if it does not, what does; (2) the `clientInfo`, exactly; (3) whether the subagent's call arrives, and on the same pipe; (4) whether the `.mcp.json` form is accepted, and what has to be approved first; (5) which of the four variables are set. (5) matters because the bridge finds the socket's folder from them: a core started in a terminal with `XDG_RUNTIME_DIR` set and a bridge started without it look in different folders. State the platform tested; Linux may differ.
- [ ] **Step 4: CHECKPOINT.** Give the maintainer the answers with the log lines they rest on, and any row of §5.4 that changes. Do not start Task 3 before they have answered. (Task 2 depends on nothing here.)
- [ ] **Step 5:** Write the answers into §5.4 and §8 of the spec. Commit `Agent way in: what Claude Code sends`.

### Task 2: A reply is read after the core has closed (bug on main)

**Files:**
- Modify: `src/protocol/internals/adapters/unix_socket_link.rs` (`Deadline::read`, `Socket::connect`)
- Test: `tests/protocol_unix_socket.rs`

- [ ] **Step 1: Write the failing test** `every_reply_longer_than_one_read_arrives`: with a core serving, send `Nodes` of `A_PATH` (all 116 nodes, a reply of several 8 KB reads) 200 times; collect the outcomes, and after the core has stopped assert that all 200 are `Ok(Reply::Ok(Answer::Nodes(lines)))` with 116 lines.
- [ ] **Step 2: Run it:** `cargo test --test protocol_unix_socket every_reply` on macOS. Expected: FAIL with `Broken("…Invalid argument (os error 22)")`. On Linux it passes before the fix too; say which was run.
- [ ] **Step 3: Fix.** In `Deadline::read`, an `InvalidInput` from `set_read_timeout` is not an error: the other end has closed, so the read that follows gives what is left, or the end, without waiting. (A zero wait gives the same error kind; it is already caught above as `TimedOut`.) In `Socket::connect`, the same kind from `set_write_timeout` is `NoCore`: the core closed before anything was sent. Say why in a comment at each place.
- [ ] **Step 4: Run the test 5 times:** PASS each time. Then the full check list.
- [ ] **Step 5:** Commit `Protocol: read a reply after the core has closed the connection`.

### Task 3: The core's sockets become a platform port; `listen` before "serving"

**Files:**
- Create: `src/platform/ports/core_sockets.rs`, `src/platform/adapters/unix_core_sockets.rs`, `src/platform/adapters/refused_core_sockets.rs`, `src/protocol/commands/listen.rs`
- Rename: `src/protocol/internals/adapters/unix_socket_link.rs` → `socket_link.rs`
- Modify: `src/protocol/{main.rs,commands/serve.rs,internals/ports/link.rs,internals/adapters/in_memory_link.rs}`, `src/main.rs`
- Test: create `tests/core_sockets.rs`; modify `tests/protocol_unix_socket.rs`, `tests/protocol_link.rs`, `tests/program.rs`

**Interfaces:**

Produces, in `platform::ports::core_sockets`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoreSocket { Requests, Tools }              // files <16 hex>.sock and <16 hex>.mcp

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreSocketsError { NoCore, AlreadyServing, NotOnThisSystem, Broken(String) }

pub trait CoreSockets: Send + Sync {
    fn listen(&self, socket: CoreSocket) -> Result<Box<dyn Listener>, CoreSocketsError>;
    fn connect(&self, socket: CoreSocket) -> Result<Arc<dyn Connection>, CoreSocketsError>;
}
pub trait Listener: Send + Sync {
    /// Each connection on its own thread, until `stop`; returns once every one has finished.
    fn take_connections(&self, serve_one: &(dyn Fn(&dyn Connection) + Sync)) -> Result<(), CoreSocketsError>;
    /// From any thread, also before `take_connections`: takes no more, and ends the reading
    /// side of every open connection. A reply being written is still written.
    fn stop(&self);
}
pub trait Connection: Send + Sync {
    /// `Ok(0)` at the end. Past `until`: `ErrorKind::TimedOut`. `None` waits for ever.
    fn read(&self, buffer: &mut [u8], until: Option<Instant>) -> io::Result<usize>;
    /// A write waits at most 30 seconds for the other end to take it.
    fn write_all(&self, bytes: &[u8]) -> io::Result<()>;
    /// The other end reads the end of the input; this end can still read.
    fn end_writing(&self);
}
```

- `UnixCoreSockets::for_root(root: &Path)`, `UnixCoreSockets::in_folder(folder: &Path, root: &Path)`, `.path_of(CoreSocket) -> PathBuf`; `RefusedCoreSockets::with(CoreSocketsError)`.
- `Protocol::real(workspace: Arc<Workspace>, sockets: Arc<dyn CoreSockets>)`. `real_with_socket_folder`, `socket_path` and `socket_path_in` go.
- `protocol::main::Listening` (its one field `pub(super) Box<dyn RequestListener>`), `listen(&Protocol) -> Result<Listening, LinkError>`, `serve(&Protocol, Listening) -> Result<(), LinkError>`.
- The port `Link` has `listen(&self) -> Result<Box<dyn RequestListener>, LinkError>` and `send` as today; `RequestListener: Send + Sync` has `serve(&self, answer: &(dyn Fn(Request) -> Reply + Sync)) -> Result<(), LinkError>`.

How it moves:
- `Socket`'s folder, probe, lock-file and bind methods, `Connections`, `worth_trying_again` and the wake-up connect go to `unix_core_sockets.rs` unchanged in behaviour, with their comments and error texts. Dropping a `Listener` removes its socket file, then lets its share of the lock go.
- The lock, in `UnixCoreSockets`, is a `Mutex<Weak<…>>` to a value holding the locked file and the set of sockets bound under it. `listen` of a socket already in the set is `AlreadyServing`; without this the second `listen` would remove the first one's live file as left over.
- `socket_link.rs` keeps the request and reply lines, the 30-second waits, the 16 MiB limit and the mapping of write and read errors to `LinkError` (a closed connection while writing is `NoCore`, after writing is `Broken`). It has no `cfg(unix)`. The Task 2 rule moves into `Connection::read` and `connect`.
- `src/main.rs`: `listen`, then print the serving line, then `serve`.

- [ ] **Step 1: Write the failing tests.**
  `tests/core_sockets.rs` (`#![cfg(unix)]`), each with `UnixCoreSockets::in_folder` in a TempDir:
  - `both_sockets_share_one_lock`: `listen(Requests)` and `listen(Tools)` on one value are `Ok`; on a second value for the same root either is `AlreadyServing`; after dropping the first listener still `AlreadyServing`; after dropping both, `Ok`.
  - `one_socket_is_listened_on_once`: a second `listen(Requests)` on the same value is `AlreadyServing`, and a `connect(Requests)` still succeeds.
  - `the_tools_socket_s_path_is_not_longer`: `path_of(Tools)` ends `.mcp`, has the stem of `path_of(Requests)`, and is not longer.
  - `what_was_written_is_read_after_the_other_end_closed`: `serve_one` writes 5 bytes and returns; the client waits for the listener to have finished (`stop`, then join the thread), then reads the 5 bytes with a deadline, then `Ok(0)`.
  - `stop_before_taking_ends_at_once`: `listen`, `stop`, `take_connections` returns `Ok(())`.
  - `stop_ends_an_idle_connection`: `serve_one` reads with `None`; `stop`; `take_connections` returns and the read gave `Ok(0)`.
  - `end_writing_leaves_reading_open`: the client writes, ends writing, and still reads what `serve_one` answers after reading to the end.
  `tests/protocol_link.rs`: `a_refusal_of_the_sockets_reaches_the_caller`: with `RefusedCoreSockets::with(e)`, for each of the four errors, `listen` and `send` give the `LinkError` of the same name.
  `tests/program.rs`: `serving_is_printed_once_it_is_true` (issue #3): read the first line of `serve`'s standard output, then run `status` **once**, with no retry: it succeeds. A second `serve` prints nothing on standard output and exits 1 with `a core is already serving this repository`.
- [ ] **Step 2: Run them.** Expected: they do not compile (no `core_sockets`).
- [ ] **Step 3: Implement** as above.
- [ ] **Step 4: Bring the existing tests over.** `with_a_core` calls `listen(protocol).unwrap()` and moves the result into the serving thread; `send_once_serving` and `wait_until_serving` go, since nothing has to be tried again. A test that expected `serve` to be refused expects it of `listen`. No assertion is weakened or dropped.
- [ ] **Step 5:** All tests PASS; the full check list; `cargo check --target x86_64-pc-windows-gnu --lib` when that target is installed, else say that Windows is left to CI.
- [ ] **Step 6:** Commit `Platform: the core's sockets as a port; serving is said once bound` with `Closes #3`.

### Task 4: A panic ends one request, not the core

**Files:**
- Modify: `src/protocol/commands/serve.rs`, `src/workspace/main.rs` (`TestDisk`), `src/workspace/internals/adapters/in_memory_files.rs`
- Test: `tests/protocol_link.rs`

**Interfaces:** Produces `TestDisk::panic_when_read(&self, path: &str)`: from then on a read of `path` panics, to play a fault in the core. Task 9 uses it.

- [ ] **Step 1: Write the failing test** `a_panic_answers_that_request_and_the_core_goes_on`: disk with `A_PATH` and `bad.rs`, `panic_when_read("bad.rs")`; `Nodes` of `bad.rs` gives `Refused` with reason `core_fault`; `Nodes` of `A_PATH` then gives 116 nodes; `Stop` gives `Stopped`; `serve` returns `Ok(())`.
- [ ] **Step 2:** Run it: FAIL (the serving thread panics).
- [ ] **Step 3: Implement** in `serve`: `std::panic::catch_unwind(AssertUnwindSafe(|| answer(protocol, request)))`; an `Err` becomes the `core_fault` refusal with the text ``the core failed on this request. `sorcerer-ide status` lists what is unsaved.`` The comment says why asserting is safe: `workspace` swaps its state in whole and takes over a poisoned lock.
- [ ] **Step 4:** PASS; the full check list.
- [ ] **Step 5:** Commit `Protocol: a panic ends one request, not the core` with `Closes #4`.

### Task 5: `workspace`: a session as an author, and the short form of a node id

**Files:**
- Modify: `src/workspace/internals/domain/{author,held_node}.rs`, `src/workspace/commands/save_file.rs`, `src/workspace/mod.rs`, `src/protocol/commands/answer.rs`, `src/protocol/messages.rs` (doc of `WireEvent`), `src/cli/queries/request_of_arguments.rs`
- Test: `tests/workspace_save.rs`, `tests/workspace_replace.rs`, `tests/protocol_answer.rs`; create `tests/workspace_short_form.rs`

**Interfaces:** Produces, re-exported by `workspace`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionNumber(u64);          // FIRST (1), next(self) -> SessionNumber, get(self) -> u64
pub enum Author { Person, Disk, Session(SessionNumber) }   // Display: person, disk, session 1
Event::FileSaved { file: FilePath, version: Version, author: Author }

pub struct ShortForm<'a> { pub position: u32, pub version: &'a str, pub hash: &'a str }
impl<'a> ShortForm<'a> {
    pub fn parse(text: &'a str) -> Option<ShortForm<'a>>;     // the shape only
    pub fn held(&self) -> Result<HeldNode, HexStartError>;    // judges the digits
}
```

`protocol`'s `author_name` becomes `Author`'s `Display`, and a `file_saved` event on the wire carries its author. `cli`'s `node_of_text` uses `ShortForm::parse` and keeps its error text.

- [ ] **Step 1: Write the failing tests:**
  - `a_save_carries_its_author`: replace `now`, save as `Author::Session(SessionNumber::FIRST)`: the one event is `FileSaved` with that author.
  - `a_replace_carries_a_session_as_its_author`: the `FileChanged` runs from `5613ed51…` to `82d8e9cc…` with that author.
  - `authors_as_text`: `person`, `disk`, `session 1`, `session 2` (`FIRST.next()`).
  - `protocol_answer.rs`, in `replace_then_save`: both events carry `author: Some("person")`.
  - `workspace_short_form.rs`: `106@5613ed51.76887934` gives its three parts; `106-5613`, `x@5613ed51.76887934`, `106@5613ed51`, `106@.76887934` and the empty string give `None`; `106@5613.76887934` parses, and `held()` is `Err(TooShort { digits: 4 })`.
- [ ] **Step 2–4:** FAIL, implement, PASS (existing `cli` tests unchanged); the full check list.
- [ ] **Step 5:** Commit `Workspace: a session as an author, on saves too`. The body names issue #9 (second half) without closing it.

### Task 6: `agents`, and `sorcerer-ide sessions`

**Files:**
- Generate: `spellbook new feature --set feature=agents --set "purpose=the sessions connected now, and what each may call."`; its three commands and two queries
- Create: `src/agents/internals/domain/{session,client,grant}.rs`
- Modify: `src/protocol/{main.rs,messages.rs,commands/answer.rs}`, `src/cli/queries/{request_of_arguments,reply_text}.rs`, `src/main.rs`
- Test: create `tests/agents.rs`, `tests/support/moved_clock.rs`; modify `tests/protocol_answer.rs`, `tests/cli_requests.rs`, `tests/cli_replies.rs`

**Interfaces:** Consumes `SessionNumber` (Task 5) and `Clock`. Produces:

```rust
Agents::real() -> Agents                                  // SystemClock
Agents::in_memory(clock: Arc<dyn Clock>) -> Agents

pub struct Grant(BTreeSet<String>);                       // Grant::of(names: impl IntoIterator<Item = &str>)
pub struct Client { pub name: String, pub version: String }   // Client::cleaned(name: &str, version: &str)
pub enum Permission { Allowed, Refused }
pub struct SessionNow { pub number: SessionNumber, pub client: Option<Client>, pub connected_for: Duration }

open_session(&Agents, &OpenSessionRequest { may_call: Grant }) -> SessionNumber
name_client(&Agents, &NameClientRequest { session, client: Client })
close_session(&Agents, &CloseSessionRequest { session })
sessions(&Agents) -> Vec<SessionNow>                      // in order of number
may_call(&Agents, &MayCallRequest { session, tool: &str }) -> Permission
```

- The sessions and the next number sit behind one `Mutex`; a poisoned lock is taken over, as in `OpenFilesCell`.
- A session that is not connected may call nothing; naming or closing one does nothing.
- `connected_for` is zero when the clock has gone back.
- `Client::cleaned` keeps letters, digits, `.`, `-` and space, then the first 64 characters of each part.
- `Protocol::real(workspace, agents: Arc<Agents>, sockets)` and `Protocol::in_memory(workspace, agents)`. `Request::Sessions` (`{"ask":"sessions"}`), `Answer::Sessions(Vec<WireSession>)`, `WireSession { number: u64, client: Option<String>, connected_seconds: u64 }`, where `client` is the name and version with a space between, trimmed, and `None` when that leaves nothing.
- `src/main.rs` builds one `Agents::real()`; the send-only path builds its own unused one, as it does the workspace.
- `sorcerer-ide sessions` prints the two forms of §5.7. The client column is padded to its widest entry, `(not yet named)` included; two spaces between columns; whole minutes, rounded down.

- [ ] **Step 1: Write the failing tests.** `MovedClock` in `tests/support` implements `Clock` over an `AtomicU64` of seconds, with `forward(seconds)` and `back(seconds)`.
  - `agents.rs`: `numbers_are_given_in_order_and_never_reused` (open 1 and 2, close 2, open: 3); `close_removes_one`; `seconds_connected_come_from_the_clock` (forward 185: 185 s; back 500: 0 s); `a_client_s_name_is_cleaned` (`"claude\u{1b}[31m-code"` gives `claude31m-code`; 100 letters give 64); `a_session_may_call_only_what_it_was_given`; `a_closed_session_may_call_nothing`.
  - `protocol_answer.rs`: `sessions_with_none_one_and_two`, the second not yet named.
  - `cli_requests.rs`: `sessions_asks_for_the_sessions`. `cli_replies.rs`: `sessions_text_as_in_section_5_7` (185 s and 20 s give exactly the two lines of §5.7), `no_sessions_text` (`no sessions are connected`).
- [ ] **Step 2–4:** FAIL, implement, PASS; the full check list.
- [ ] **Step 5:** Commit `Agents: the sessions connected now, and what each may call`.

### Task 7: `tool_server`: the five tools

**Files:**
- Generate: `spellbook new feature --set feature=tool_server --set "purpose=the agent's way in: each tool mapped to one command or query of the workspace."`; command `call_tool`; query `tool_text`
- Create: `src/tool_server/internals/domain/tool.rs`
- Test: `tests/tool_server_calls.rs`

**Interfaces:** Consumes Tasks 5 and 6 and the workspace's commands and queries. Produces:

```rust
ToolServer::in_memory(workspace: Arc<Workspace>, agents: Arc<Agents>) -> ToolServer
pub enum Tool { Nodes, ReadNode, ReplaceNode, SaveFile, UnsavedFiles }  // Tool::ALL, name(), named(&str) -> Option<Tool>
pub struct CallToolRequest { pub session: SessionNumber, pub tool: Tool, pub arguments: serde_json::Map<String, Value> }
pub struct ToolAnswer { pub text: String, pub refused: bool, pub events: Vec<Event> }
pub fn call_tool(server: &ToolServer, request: &CallToolRequest) -> ToolAnswer
```

`call_tool` is steps 2 to 5 of "What a call goes through" (§5.5), each its own function. Step 1, the unknown name, is Task 8's. `events` are the workspace's, for `history` later; Task 8 sends the agent only the text. A string is taken as given, never trimmed. `null` for an optional argument is the same as leaving it out.

**The texts** (all in `tool_text.rs`; exact copy):

| when | text |
|---|---|
| `nodes`, 1 to 200 nodes | the lines of §2, laid out as `cli` lays them out: position right-aligned, two spaces between columns |
| `nodes`, none | ``no nodes there. Try another kind or other lines, or call `nodes` with the file alone.`` |
| `nodes`, over 200, not narrowed | `6,320 nodes. Narrow by kind or by lines. 1,122 identifier, 642 field_identifier, …` (every kind, most frequent first, ties by name) |
| over 200, by lines only | `<n> nodes on lines 1-900. Narrow by kind as well. <the counts>` |
| over 200, by kind only | `1,122 identifier nodes. Narrow by lines as well.` |
| over 200, by both | `<n> identifier nodes on lines 1-900. Narrow to fewer lines.` |
| `read_node` | `106@5613ed51.76887934  lines 35-37`, a line break, the text |
| `replace_node` | `changed, not saved. The node is now 106@82d8e9cc.89d5d34a` |
| `replace_node`, node gone | ``changed, not saved. The new text is not one node of the same kind, so the id leads nowhere: call `nodes` for fresh ids.`` |
| `save_file` | `saved <file>`, or `nothing to save in <file>` |
| `unsaved_files` | per file `<file>  unsaved` or `<file>  unsaved, and changed on disk`; `nothing unsaved` |
| not allowed | ``this session may not call `replace_node`.`` |
| argument missing | ``` `read_node` needs `node`. ``` |
| argument of the wrong type | ``` `file` must be text. ``` or ``` `lines` must be two whole numbers, the first and last line, such as [35, 37]. ``` |
| unknown argument | ``` `nodes` takes no `line`. It takes `file`, `kind`, `lines`. ``` (`unsaved_files`: `It takes no arguments.`) |
| not a node id | ``` `<text>` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934. ``` |
| `NodeChanged` | the text of §5.5, exactly |
| `ReadAgain(ChangedOutside)` | ``the file changed outside the editor; call `nodes` again for a fresh id.`` |
| `ReadAgain(GuessedInsideAReplace)` | ``the node was followed through a replace only by a guess; call `nodes` again for a fresh id.`` |
| `ReadAgain(VersionNotKept)` | ``that version of the file is no longer kept; call `nodes` again for a fresh id.`` |
| `NodeGone`, `NoSuchNode` | ``the node is gone; call `nodes` again.`` and ``that version has no such node; call `nodes` again.`` |
| `TwoVersionsFit` | ``two versions of the file start with `<start>`; give the id with more digits.`` |
| `BreaksTheParse` | `the new text would leave the file with a parse error. Nothing was changed.` |
| `EmptyText` | `the new text is empty. A node cannot be deleted with this tool.` |
| `ChangedOnDisk` | `<file> changed on disk since it was opened, so it was not saved. Only the person can settle this, with ``sorcerer-ide discard <file>``.` (single backticks in the output) |
| `PathOutsideTheRoot` | ``` `<path>` is not a path inside the repository. Give the path from its root, such as `src/main.rs`. ``` |
| `Closed` | `the core is stopping. Nothing was done.` |
| every other refusal | the workspace's own `Refusal::text()`; list the variants, so that a new one does not compile until it is placed |

- [ ] **Step 1: Write the failing tests** (`Workspace::in_memory`, a session opened with all five tools unless said):
  - `the_calls_of_section_2`: `nodes` with `kind: "function_item"` gives the two lines of §2; `read_node` its text; `replace_node` with `NOW_COMMENTED` gives `changed, not saved. The node is now 106@82d8e9cc.89d5d34a`; `unsaved_files` lists the file; `save_file` gives `saved src/platform/adapters/fixed_clock.rs`, and `TestDisk::read` has the new text. The replace's `events` are one `FileChanged` and the save's one `FileSaved`, both with `Author::Session(SessionNumber::FIRST)`.
  - `two_sessions_and_one_node`: session 2 replaces `now`; session 1's replace with the A id is `refused` with exactly the text of §5.5.
  - `a_session_with_two_tools_may_not_replace`: a grant of `nodes` and `read_node`; `replace_node` is refused by name, and `unsaved_files` of the workspace is empty.
  - `a_long_list_is_counted`: a generated Rust file of 60 lines `fn f<n>() {}` (over 200 nodes): the un-narrowed text starts with the total and lists the kinds in order of count; `kind: "function_item"` gives 60 lines; a file with 201 `identifier` nodes, asked by that kind, gives `201 identifier nodes. Narrow by lines as well.`; exactly 200 gives the list.
  - `an_absolute_path_is_refused_with_the_way_on` (`/work/ide/src/a.rs`).
  - `null_is_the_same_as_absent`, `an_unknown_argument_is_named`, `a_missing_argument_is_named`, `lines_of_the_wrong_shape` (`"1-60"`, `[1]`, `[1, 2, 3]`, `[1.5, 2]`, `[-1, 2]`), `no_nodes_says_so` (`lines: [60, 1]`), `a_bad_node_id_is_refused` (`106` and `106@5613.7688`).
  - `each_refusal_names_the_next_call`: the disk changed under a file with nothing unsaved, a parse break, an empty text, a disk moved under unsaved edits at `save_file`, and a closed workspace each give their row.
  - `tool_server_never_refuses_what_workspace_accepts`: each call of §2 has `refused == false`.
- [ ] **Step 2–4:** FAIL, implement, PASS; the full check list.
- [ ] **Step 5:** Commit `Tool server: five tools, each one call of the workspace`.

### Task 8: `tool_server`: one MCP message, one answer

**Files:**
- Generate: command `answer_message`; query `tools_of_session`
- Create: `src/tool_server/messages.rs` (and `pub mod messages;` in its `mod.rs`)
- Test: `tests/tool_server_messages.rs`

**Interfaces:** Consumes Task 7, Task 6 and the answers of Task 1. Produces

```rust
pub fn answer_message(server: &ToolServer, session: SessionNumber, line: &[u8]) -> Option<String>  // no line end
pub fn tools_of_session(server: &ToolServer, session: SessionNumber) -> Vec<ToolDescription>
```

- The rows are §5.4's, as changed at Task 1's checkpoint. Added here: a notification (no id) of any other method gets no answer; a JSON array, a message with neither `method` nor a usable id, and a null id are "invalid request" with id null; the id goes back exactly as it came, number or string.
- `tools/call` with no `params.name`, or with a name that is not one of the five, is the error -32602 (`unknown tool: frobnicate`). `arguments` may be missing, which is the same as `{}`.
- `initialize` gives protocol version `2025-11-25` whatever the client asked, capabilities `{"tools":{}}`, server info `sorcerer` with `CARGO_PKG_VERSION`, and the instructions. `clientInfo` goes to `name_client`; without it nothing is named.
- The instructions, exactly:

```
These tools read and change the code held by the Sorcerer IDE core for this repository.
Find a node with `nodes`, narrowed by `kind` (such as function_item) or by `lines`. Read it with `read_node`.
`replace_node` names the node by the id you read, such as 106@5613ed51.76887934, and is refused if the node changed since.
When a call is refused, do what the refusal says.
A change is not on the disk until `save_file`. Save before you run anything that reads the file, and before you change it with another tool.
Paths are given from the repository's root.
```

- Each tool's schema is an object with `additionalProperties: false`, and `required` as in §5.5: `file` (string), `kind` (string), `lines` (array of integers, `minItems` and `maxItems` 2), `node` (string), `text` (string). Descriptions:

| tool | description |
|---|---|
| `nodes` | The nodes of a file: id, kind, lines and first line of each. Over 200 nodes it gives a count of each kind instead, so narrow by `kind` or `lines`. |
| `read_node` | The text of one node as it is now, with its id and lines. |
| `replace_node` | Replace the whole text of one node with `text`, exactly as given, with no line break added. Give the id you read; it is refused if the node changed since. The change is not on the disk until `save_file`. |
| `save_file` | Write one file's changes to the disk. |
| `unsaved_files` | The files with changes not yet on the disk, whoever made them. |

- [ ] **Step 1: Write the failing tests:**
  - `the_session_of_section_2_as_lines`: `initialize`, `notifications/initialized` (no answer), `tools/list` (five names, in the order of §5.5), then the four calls; the reply to id 7 equals the second object of §2 when both are parsed as JSON; `sessions` then shows the client name sent.
  - `each_row_of_the_message_table`, one assertion a row: `ping`; an unknown method with an id (-32601) and without (none); `not json` (-32700, id null); `[]`, `42` and `{"id":1}` (-32600); a string id comes back a string; an unknown tool (-32602); the first message Claude Code was seen to send in Task 1.
  - `a_missing_argument_is_an_ordinary_answer`: `isError` true, no `error`.
  - `tools_list_shows_what_the_session_may_call`: two tools for a grant of two.
  - `the_text_crosses_json_unchanged`: replace `now` with a body holding `"a\\b"`, `é`, a tab and `\r\n`; `read_node` with the id given back returns the same string, and the reply is one line.
- [ ] **Step 2–4:** FAIL, implement, PASS; the full check list.
- [ ] **Step 5:** Commit `Tool server: the messages of MCP`.

### Task 9: Sessions over a link: serve, stop, bridge

**Files:**
- Generate: port `session_link` with adapter `socket_session_link`; commands `listen_for_sessions`, `serve_tools`, `stop_serving`, `bridge`
- Create: `src/tool_server/internals/domain/{session_line,link_error}.rs`
- Test: `tests/tool_server_sessions.rs`, `tests/tool_server_unix_socket.rs` (`#![cfg(unix)]`)

**Interfaces:** Consumes `CoreSockets` (Task 3), `answer_message` (Task 8), `TestDisk::panic_when_read` (Task 4). Produces:

```rust
ToolServer::real(workspace: Arc<Workspace>, agents: Arc<Agents>, sockets: Arc<dyn CoreSockets>) -> ToolServer
ToolServer::in_memory_with_sessions(workspace, agents) -> (ToolServer, TestSessions)   // in_memory drops the second
listen_for_sessions(&ToolServer) -> Result<SessionListening, ToolsLinkError>
serve_tools(&ToolServer, &SessionListening) -> Result<(), ToolsLinkError>
stop_serving(&ToolServer, &SessionListening)
bridge(&ToolServer) -> Result<BridgeEnd, ToolsLinkError>
pub enum BridgeEnd { InputEnded, CoreClosed }
pub enum ToolsLinkError { NoCore, AlreadyServing, NotOnThisSystem, Broken(String) }

// the port
trait SessionLink: Send + Sync { fn listen(&self) -> Result<Box<dyn SessionListener>, ToolsLinkError>; fn bridge(&self) -> Result<BridgeEnd, ToolsLinkError>; }
trait SessionListener: Send + Sync { fn serve(&self, hold: &(dyn Fn(&mut dyn SessionLines) + Sync)) -> Result<(), ToolsLinkError>; fn stop(&self); }
trait SessionLines { fn next(&mut self) -> Option<SessionLine>; fn reply(&mut self, line: &str) -> Reached; }
enum SessionLine { Whole(Vec<u8>), TooLong }      enum Reached { Client, Nobody }
```

- `serve_tools` holds each connection as: `open_session` with `Grant::of` the five names, then for each line `answer_message` under `catch_unwind` (a panic ends the loop with no reply), then `close_session`. The close is in the `Drop` of a small guard, so it happens on every way out.
- `TooLong` gets one -32600 error with id null (`the message is over 16 MiB`), and the session ends.
- The socket adapter reads with no deadline, through one `BufReader` kept for the whole connection. A last line with no line end is given like any other: a message cut short is not valid JSON, so it can only be answered with an error.
- The bridge's real adapter connects first, then runs one plain (not scoped) thread from standard input to the connection, which calls `end_writing` when the input ends, while the calling thread copies from the connection to standard output, flushing after each read. It returns when the connection ends, whatever the other thread is waiting for; the process then exits and takes that thread with it. `InputEnded` if the input had ended, or standard output is closed; else `CoreClosed`. It copies bytes as they come and looks at none of them.
- `TestSessions`: `connect() -> TestSession` (`send(&str)`, `next_reply() -> Option<String>`, and `end(self)`, which closes the connection and returns once the core has let the session go) and `run_bridge_with(lines)`, whose replies `bridge_output()` gives after `bridge` returns. `stop` must wake a session waiting for a line, so the double sends an end marker down each open session's channel.

- [ ] **Step 1: Write the failing tests.**
  `tool_server_sessions.rs`, in memory:
  - `two_connections_are_two_sessions`; `closing_one_ends_that_session`: `ping` on both, `sessions` lists 1 and 2; `end()` the first; `sessions` lists 2 only.
  - `stop_ends_an_idle_session`: after one `ping`, `stop_serving`; `serve_tools` returns `Ok(())`; `next_reply` is `None`; `sessions` is empty.
  - `a_panic_ends_one_session`: `nodes` of a `panic_when_read` file: `next_reply` is `None`; a new session answers `ping`; `stop_serving` returns cleanly.
  - `the_bridge_gives_every_reply_before_it_ends`: three pings; three replies; `InputEnded`.
  - `a_refusal_of_the_sockets_reaches_the_caller`, with `RefusedCoreSockets`, for `listen_for_sessions` and `bridge`.
  `tool_server_unix_socket.rs`, over `UnixCoreSockets::in_folder`:
  - `two_connections_over_the_socket`: connect two streams with `connect(CoreSocket::Tools)`; `ping` on each; `sessions` lists 1 and 2; end one and read it to its end; `sessions` lists the other only. The core closes its end only after `close_session`, so reading to the end is enough to wait on.
  - `a_line_over_16_mib_ends_the_session`: one error with id null, then the end.
  - `a_line_of_1_mib_is_answered`: a `replace_node` with a 1 MiB comment in `now`.
- [ ] **Step 2–4:** FAIL, implement, PASS; the full check list; the two new files 20 times in a row (`for i in $(seq 20)`), all PASS.
- [ ] **Step 5:** Commit `Tool server: a connection is a session; the bridge`.

### Task 10: The program: two listeners and `sorcerer-ide tools`

**Files:**
- Modify: `src/main.rs`, `src/cli/queries/{request_of_arguments,reply_text}.rs`
- Test: `tests/program.rs`, `tests/cli_requests.rs`, `tests/cli_replies.rs`

**Interfaces:** Consumes everything above. `Invocation::Tools`; `bridge_error_text(&ToolsLinkError) -> String` and `core_closed_text() -> &'static str` in `reply_text.rs`.

- `serve_repository`, in order: build the sockets, the workspace and agents (once each), both ways in; `listen`; `listen_for_sessions`; print the serving line; in a `thread::scope`, `serve_tools` on a second thread and `serve` on this one; when `serve` returns, whatever it returned, `stop_serving`, then join. If `serve_tools` fails while the core serves, its thread reports `agents can no longer connect: …` on standard error, and the core goes on.
- `tools`: `bridge` with the repository found from the current folder. Nothing but MCP lines on standard output. `NoCore`: ``no core is serving this repository; start one with `sorcerer-ide serve` `` on standard error, status 1. `CoreClosed`: `the core stopped` on standard error, status 0.
- The subcommand's help: `Connect an agent to the running core over standard input and output (an agent starts this; see .mcp.json).`

- [ ] **Step 1: Write the failing tests:**
  - `an_agent_s_session`: `serve`; start `tools` with piped input and output; send the lines of §2 one at a time, reading each reply; `sessions` prints `1  claude-code 2.1.337  connected for 0 min`; `replace` typed with the A id is refused, showing `106@82d8e9cc.89d5d34a`; `save_file` puts the text on the disk; `stop` prints `stopped`; the bridge ends with 0, `the core stopped` on standard error, and only JSON lines on standard output.
  - `tools_with_no_core`: status 1, the text above, empty standard output.
  - `a_killed_bridge_ends_its_session`: replace through the bridge, `kill()` it and wait; run `sessions` until it prints `no sessions are connected` (at most 100,000 tries, `yield_now` between); `status` still lists the file as unsaved.
  - `stop_is_refused_for_a_session_s_unsaved_edits`: then `stop --discard` ends core and bridge.
  - `cli`: `tools_is_not_a_request`; the two texts.
- [ ] **Step 2–4:** FAIL, implement, PASS; the full check list; `tests/program.rs` 20 times in a row.
- [ ] **Step 5:** Commit `The program: agents connect with sorcerer-ide tools`.

### Task 11: The repository in step, the hand run, the report

**Files:**
- Create: `.mcp.json`, `docs/measurements/2026-12-23-agent-way-in.md`, `docs/reports/2026-12-23-agent-way-in.md`
- Modify: `CLAUDE.md`, `CONTRIBUTING.md`, `README.md`, `docs/architecture.md`, `.sorcerer/spellbook/rules.toml`, `.sorcerer/scry.toml`, the spec's status line

- [ ] **Step 1: `.mcp.json`**, exactly as §5.8.
- [ ] **Step 2: The documents.**
  - `CLAUDE.md`, a section "Changing code through the core": when the `sorcerer` tools are there, change existing Rust code with `nodes`, `read_node`, `replace_node`, `save_file`; use the ordinary file tools for new files, new functions and files that are not Rust; call `save_file` before `cargo` and before using Edit on the same file; a file that "changed on disk since it was opened" is for the person to settle.
  - `CONTRIBUTING.md`: what `.mcp.json` is for, `cargo install --path .`, that declining it is safe.
  - `docs/architecture.md`: `agents` and `tool_server` as built; `protocol` resting on `agents`; the `CoreSockets` port, its lock and its two sockets; what ends first when the core stops; the subagent question answered from Task 1 and taken out of the open ones.
  - `rules.toml` and `scry.toml`: comments and lists that name the features, and `serde` in `tool_server/messages.rs`. `README.md`: the layout's "none yet" and what `cargo run` does.
- [ ] **Step 3: The measurement** (§8): release build, the core serving this repository, the file read once; a throwaway script starts `sorcerer-ide tools` and times 200 `read_node` calls of `106@5613ed51.76887934`, from the line written to the line read. Record p50, p90, p99, the machine and the build, as in `docs/measurements/2026-12-23-thin-path.md`.
- [ ] **Step 4: A dry run of the hand run**, by the builder: the session of §2 with the installed Claude Code in print mode (`--model haiku`) on a clone of this repository in a temporary folder. Put right whatever stops it before the maintainer is asked to do anything.
- [ ] **Step 5: The report:** what was built; the answers of Task 1; the dry run; the measurement; each gap in the generators and in `spellbook check` (at least: no generator for a platform port, the feature generator's `in_memory()` with no arguments, public files such as `messages.rs`); the Decisions above that the build changed.
- [ ] **Step 6:** The full check list. Commit `Agent way in: the repository in step`.
- [ ] **Step 7: CHECKPOINT: the hand run, by the maintainer** (§8), one command to a line, after `cargo install --path .`:
  1. in one terminal `sorcerer-ide serve`, in another `claude`, approving the server; ask for the change of §2; meanwhile `sorcerer-ide sessions` in a third;
  2. a second `claude`: `sessions` lists two; both read `now`, one changes it, the other's change is refused;
  3. `sorcerer-ide stop --discard`: Claude Code shows the server as gone;
  4. `git checkout -- src/platform/adapters/fixed_clock.rs`, then `git status` is clean.
  Write what was seen into the report. Then the whole-branch review.

---

## Self-review notes

- **Spec coverage:** §4.4 → Task 7; §5.1 → 3 and 10; §5.2 → 6; §5.3 → 5; §5.4 → 1, 8 and 9; §5.5 → 7; §5.6 → 3, 4 and 9; §5.7 → 5, 6 and 10; §5.8 → 11; §5.9 → 7 (`each_refusal_names_the_next_call`) and 11; §7 → each task's tests; §8 → 1 and 11; §10 → Decisions.
- **Where the plan goes past the spec:** the port carries connections (Decision 1); `listen` is a command of both features (Decision 3); unknown arguments are refused (Decision 8); the Task 2 bug.
- **Not covered by a test:** a client that stops reading its replies (a write gives up after 30 seconds, which a test would have to wait for); a socket folder made by another user, as before; Linux with `XDG_RUNTIME_DIR` missing from the bridge's environment, unless Task 1 is also run there.
