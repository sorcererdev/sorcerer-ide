# The agent's way in: `agents` and `tool_server`

2026-12-23. Status: **built 2026-12-23; the hand run by the maintainer is still to come** (section 8; the
report is `docs/reports/2026-12-23-agent-way-in.md`). Build step 4.

## 1. Why

The core can list a file's nodes, read one, replace one and save, for whoever types at the
command line. The aim of the first milestone is agent-led development done through the IDE. This
step opens the second way in: a Claude Code session started in a repository connects to the
running core, is known to it as a session, and reads and changes code through a fixed set of
tools.

It is thin on purpose, as step 3 was. It adds no new kind of edit. A session can do through the
core exactly what the command line can do today: list, read, replace, save. For everything else
(a new file, a new function, a TOML file, `cargo test`) Claude Code keeps its own tools. So this
step is not yet real dogfooding. Its job is to settle the shape the later steps fill in:

- what a session is, and how the core knows which session is calling;
- where the check on what a session may call lives;
- how a change says who made it;
- that `tool_server` holds no rule of its own, as `protocol` holds none.

The steps after this add the missing edits one at a time, until Claude Code's own file tools can
be switched off.

## 2. The example

The file is step 3's: `src/platform/adapters/fixed_clock.rs`, 38 lines, 1,046 bytes, 116 nodes,
version A (`5613ed51`). The node is `now`, `106@5613ed51.76887934`, lines 35–37.

In one terminal the core runs. In another, Claude Code is started in the repository. It reads
`.mcp.json`, starts `sorcerer-ide tools`, and from then on has five more tools.

```
$ sorcerer-ide serve
serving this repository; stop with `sorcerer-ide stop`

$ claude
> In FixedClock, add a comment line "// the time given" to the body of now.

  sorcerer · nodes      file: src/platform/adapters/fixed_clock.rs, kind: function_item
     88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {
    106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {

  sorcerer · read_node  file: …/fixed_clock.rs, node: 106@5613ed51.76887934
    106@5613ed51.76887934  lines 35-37
    fn now(&self) -> SystemTime {
            self.time
        }

  sorcerer · replace_node  file: …/fixed_clock.rs, node: 106@5613ed51.76887934, text: …
    changed, not saved. The node is now 106@82d8e9cc.89d5d34a

  sorcerer · save_file  file: src/platform/adapters/fixed_clock.rs
    saved src/platform/adapters/fixed_clock.rs

  Bash · cargo test                       (Claude Code's own tool, as before)
```

Meanwhile, from a third terminal:

```
$ sorcerer-ide sessions
1  claude-code 2.1.337  connected for 3 min
```

The replace's event says who made the change: `file_changed`, from `5613ed51` to `82d8e9cc`,
author `session 1`. The same replace typed at the command line says author `person`.

What crosses between Claude Code and the core is the Model Context Protocol (MCP): one JSON
object per line. The read above is these two lines (shown wrapped):

```
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"read_node","arguments":
 {"file":"src/platform/adapters/fixed_clock.rs","node":"106@5613ed51.76887934"}}}

{"jsonrpc":"2.0","id":7,"result":{"content":[{"type":"text","text":
 "106@5613ed51.76887934  lines 35-37\nfn now(&self) -> SystemTime {\n        self.time\n    }"}],
 "isError":false}}
```

## 3. Goals, non-goals, anti-goals

**Goals**

- The session of section 2 works on this repository with the installed Claude Code.
- A session is a connection. The core knows which session a call comes from without being told.
- One place says what a session may call (`agents`), and every tool call is checked there.
- Every change and every save carries its author: a person, the disk, or a session.
- `tool_server` maps each tool to one command or query and adds no rule about code.
- Nothing in the core is specific to Claude Code. Any program that speaks MCP over standard
  input and output can be a session.

**Non-goals** (each belongs to a later step)

- New kinds of edit: adding and deleting a node, a new file, files that are not Rust.
- Running commands (`cargo test`) through the core, and switching off Claude Code's own file
  tools.
- The core starting a session itself, and tasks handed to one.
- A record of what each session did. The events carry the author; `history` keeps them, when it
  exists. `sessions` lists only who is connected now.
- Search. A node is still found by listing a file's nodes.
- A different grant for each session. Every session gets the same five tools in this step.
- Windows. `tools` is built for Unix, as `serve` is.

**Anti-goals**

- A session that can pass as another session, or as the person.
- A free-text channel. A tool takes named, typed arguments and returns what the core gives;
  there is no tool for "say this to the person".
- A rule in `tool_server`. If it refuses a change `workspace` would accept, other than "this
  session may not call this tool", the rule is in the wrong place.
- A second way of doing anything. A tool call and the same request typed at the command line end
  in the same command of `workspace`.

## 4. Approaches

### 4.1 How a session reaches the core

- **A thin pipe to a `tool_server` inside the core.** Claude Code starts `sorcerer-ide tools`,
  which copies lines between its standard input and output and a second Unix socket. Everything
  else happens in the core. **Chosen** (the maintainer asked for a recommendation; this is it). The
  connection is the session, so no message can claim to be another one; the check on what a
  session may call is in one process; and it matches the two ways in that
  `docs/architecture.md` draws. It costs a second socket and a listener thread.
- **The bridge as a `protocol` client.** `sorcerer-ide tools` would speak MCP itself and send
  each call as a `protocol` request on the existing socket. One socket, less to build. But a
  request would need a "sent by session 1" field that any client could fill in, the check would
  be split between two processes, and every tool would have to be a window message first.
- **The core serves MCP over HTTP on this machine.** No bridge process. But a port is open to
  every local process, so it needs a token; it brings an HTTP stack; and a session no longer
  ends when a process does.

### 4.2 Speaking MCP

- **By hand.** A tools-only server answers four or five methods, each one JSON object on a line.
  **Chosen.** The core uses threads and has no async runtime; the MCP libraries for Rust bring
  one.
- **A library.** It follows the specification as it changes, which matters: the July 2026
  revision dropped the opening handshake. If keeping up by hand becomes a burden, the library
  goes behind the same port and nothing else changes.

### 4.3 What names a session

- **The connection, numbered by the core.** The first connection since the core started is
  session 1. What the client says it is (`claude-code 2.1.337`) is recorded beside the number
  and shown, and decides nothing. **Chosen.** It does not depend on which revision of MCP the
  client speaks, or on anything the client says.
- **The name the client gives.** Readable, but it is a claim, and two Claude Code sessions give
  the same one.

### 4.4 A file's list of nodes is too big for an agent

`nodes` on its own gives every named node. Measured on this repository:

| file | lines | nodes | size of the list | `function_item` only |
|---|---|---|---|---|
| `src/platform/adapters/fixed_clock.rs` | 38 | 116 | 8 KB | 2 nodes, 170 bytes |
| `src/workspace/commands/replace_node.rs` | 167 | 954 | 70 KB | 7 nodes, 709 bytes |
| `src/kernel/kept.rs` | 1,172 | 6,320 | 451 KB | 76 nodes, 8 KB |

Claude Code warns when a tool's answer passes about 10,000 tokens and cuts it at 25,000. At
roughly four bytes to a token, the full list of a 167-line file is already over the first limit
and `kept.rs` is over the second four times.

- **The `nodes` tool answers a long list with a count for each kind.** When the list has more
  than 200 nodes, the answer is not the list but, for `kept.rs`: "6,320 nodes. Narrow by kind or
  by lines. 1,122 identifier, 642 field_identifier, … 76 function_item, …". **Chosen.** It needs
  nothing new from `workspace`, and the agent's next call is the one it wanted.
- **A new way to walk the tree** (a node's children only). It is the better tool in the end, and
  it is a new query of `workspace`. It belongs with the step that adds new edits, where "inside
  which node" is needed anyway.
- **Cut the list at a size.** The agent gets the first 200 identifiers and learns nothing.

The limit is how the tool shows an answer, not a rule about code: the command line's `nodes` is
unchanged.

## 5. Design

### 5.1 The pieces

```
  Claude Code                              a terminal
      |  standard input and output             |  arguments
  sorcerer-ide tools   (copies lines)         cli
      |  the tools socket                      |  the socket of step 3
  tool_server                               protocol
      |         \                           /      |
      |          agents  <-----------------        |
      |          (who is connected, what each may call)
       \                                          /
        ----------------  workspace  ------------
                              |
                            kernel
```

`src/main.rs` builds `workspace` and `agents` once and hands both to `protocol` and to
`tool_server`. `serve` then runs two listeners: `protocol`'s on the thread it has today, and
`tool_server`'s on a second one.

The stack, lowest first: `kernel`, `workspace`, `agents`, then the two ways in. `agents` rests on
`workspace` only for the type of a session's number (section 5.3). `protocol` now rests on
`agents` as well, to answer `sessions`, so it is built with both. Neither way in calls the other.

**Starting.** One lock says "a core is serving this repository"; it covers both sockets. Both
sockets are bound before `serve` prints that it is serving, so a client started on seeing that
line always finds them. (This closes issue #3.)

**Stopping.** `stop` arrives through `protocol`, which closes the workspace and replies
"stopped", as today. `protocol` cannot tell `tool_server` to stop: that call would go sideways.
So `src/main.rs` does it. When `protocol`'s `serve` returns, it calls `tool_server`'s
`stop_serving`, which stops taking connections and shuts every open one, waking a session
thread that is waiting for a line. `main` waits for the listener to end and then exits. The
client that sent `stop` therefore has its reply a moment before the bridges end. A tool call
that arrives in between is refused by `workspace` as `closed`.

Both ways in reach the same commands of `workspace`, so its one lock still puts every change in
order, whoever sends it.

### 5.2 `agents`

It holds the sessions connected now, behind a lock, as `workspace` holds the open files.

A session is:

- its number (1, 2, 3 … from when the core started; a number is never used twice in one run);
- when it connected, read from the `Clock` port;
- what the client said it is, once it has said so: a name and a version;
- the tools it may call, as a set of names.

| | name | what it does |
|---|---|---|
| command | `open_session` | a new session with the tools it may call; gives its number |
| command | `name_client` | record what the client says it is |
| command | `close_session` | the session is gone |
| query | `sessions` | the sessions connected now, in order of number |
| query | `may_call` | whether a session may call a tool |

`agents` has no port of its own; it uses the `Clock`. It does not start anything, and it does
not know what MCP or Claude Code is. Starting a session, and the port for the provider behind
it, arrive with the step where the core starts sessions.

The client's name and version are text from outside. They are kept to 64 characters each, with
anything that is not a letter, a digit, a dot, a dash or a space dropped, because `sessions`
prints them in a terminal.

### 5.3 The author

`workspace` has `Author::Person` and `Author::Disk`. This step adds `Author::Session`, carrying
the session's number.

- `replace_node` and `save_file` called by `tool_server` carry `Author::Session(1)`.
- `file_changed` already carries its author. `file_saved` gains one, so a save says who saved.
  This uses `SaveFileRequest.author`, which today is taken and dropped (issue #9, second half).
- The type of a session's number is part of `workspace`'s vocabulary, beside `Author`, because
  `workspace` is the lower feature and cannot name `agents`. `agents` gives out the numbers.
- `workspace` does not check that a session exists. It records the author it is given, as it
  does for a person.

Events still go back in the reply and nowhere else. `tool_server` does not pass them to the
agent, which has no use for them. They are there for `history`.

### 5.4 `tool_server`

One connection is one session:

1. A connection opens. `tool_server` calls `open_session` with the five tools.
2. Each line that arrives is one MCP message. It is answered in the order it arrived, with at
   most one line back.
3. The connection closes (Claude Code exited, or the pipe broke). `tool_server` calls
   `close_session`.

The function the tests drive takes a session and one message, and gives the reply or nothing.
It needs no socket.

**The messages**

| message | answer |
|---|---|
| `initialize` | the protocol version, "tools" as the only capability, the server's name and version, and a short text of instructions (below). Its `clientInfo` goes to `name_client`. |
| `notifications/initialized`, `notifications/cancelled` | none |
| `ping` | an empty result |
| `tools/list` | the tools this session may call |
| `tools/call` | section 5.5 |
| anything else with an id | the error "method not found" (-32601) |
| a line that is not JSON, or not a request | the error "parse error" (-32700) or "invalid request" (-32600) |

The handshake is the one of the 2025-11-25 revision. The 2026-07-28 revision has no handshake and
opens with `server/discover`. Claude Code 2.1.337 sends that first, with the id
`"server-discover-probe-1"` (a string). The "method not found" of the table is enough: it then
sends `initialize`, about 2 milliseconds later, on the same connection (section 8). If the newer
revision has to be spoken one day, it is more rows in this table: nothing else here depends on
the handshake, since a session is a connection.

What Claude Code sends carries more than we read: a title, a description and a website in
`clientInfo`, and a `_meta` object in the `params` of `tools/call`. Both are ignored.

**The instructions** sent with `initialize`, in a few lines: these tools read and change the
code held by the Sorcerer IDE core; find a node with `nodes`, narrowed by kind or lines; a
change names the node id it read; after a refusal, do what the refusal says; a change is not on
the disk until `save_file`.

### 5.5 The tools

| tool | arguments | calls | may change code |
|---|---|---|---|
| `nodes` | `file`; `kind` and `lines` optional | `workspace::nodes` | no |
| `read_node` | `file`, `node` | `workspace::read_node` | no |
| `replace_node` | `file`, `node`, `text` | `workspace::replace_node` | yes |
| `save_file` | `file` | `workspace::save_file` | yes |
| `unsaved_files` | none | `workspace::unsaved_files` | no |

- `file` is a path from the repository's root. `node` is the short form the command line takes,
  `106@5613ed51.76887934`. `lines` is two numbers, first and last.
- `save_file` must name a file. Saving everything is the person's (`sorcerer-ide save`), because
  it writes edits the session did not make.
- A session may not discard edits and may not stop the core. There is no tool for either.
- Claude Code shows the tools as `mcp__sorcerer__nodes` and so on. The server is named
  `sorcerer`; Claude Code keeps some names for itself and silently drops a server that uses one.

**What a call goes through**

1. The tool's name is one of the five, or the reply is the error "unknown tool" (-32602).
2. `may_call(session, tool)`, or the answer is a refusal: "this session may not call
   `replace_node`".
3. The arguments are there and have the right types, or the answer is a refusal that names the
   missing one.
4. The matching command or query of `workspace` is called, with `Author::Session(n)`.
5. Its outcome, or its refusal, becomes the answer's text.

A refusal is an ordinary answer with `isError` set, so the agent reads it and goes on. An MCP
error is kept for a message the server cannot make sense of.

**The texts** are `tool_server`'s own, written for an agent, and say what to call next by tool
name. They are close to the command line's and not shared with it; `cli` does not change. When
session 2 sends the replace of section 2 again, or session 1 sends its own a second time with
the id it first read (the node changed since it was read):

```
the node changed since you read it. It is now:
106@82d8e9cc.89d5d34a  lines 35-38
fn now(&self) -> SystemTime {
        // the time given
        self.time
    }
```

and after a change from outside the core: "the file changed outside the editor; call `nodes`
again for a fresh id."

**A long list.** `nodes` with more than 200 nodes in its answer gives the counts of section 4.4
in place of the list, most frequent kind first, and says to narrow by `kind` or `lines`. The
limit applies to the list after narrowing. `kind: identifier` on `kept.rs` is still 1,122 nodes,
so the answer is "1,122 identifier nodes. Narrow by lines as well."; with `lines: [1, 60]` added
it is a list.

### 5.6 The bridge and the tools socket

`sorcerer-ide tools` finds the repository from the folder it is started in, connects to the
tools socket of that repository's core, and copies lines both ways until either side closes.
It reads nothing of what it copies.

- **No core is serving.** It prints "no core is serving this repository; start one with
  `sorcerer-ide serve`" on standard error and ends with status 1. Claude Code then shows the
  server as failed. Start the core and reconnect from Claude Code (`/mcp`).
- **The core stops.** The connection closes, the bridge ends, and Claude Code shows the server
  as gone. `stop` is not refused because a session is connected; it is refused for unsaved
  edits, as today.
- **Standard output carries only MCP lines.** Anything else the bridge has to say goes to
  standard error.

The tools socket sits beside step 3's socket, in the same folder that only the user can open,
with the same checks on who owns the folder, and under the same lock. The folder, its checks
and the lock are needed by two features now. They become a port of `platform` ("the place where
this repository's core keeps its sockets") with a real adapter and a double. `src/main.rs`
builds it once and hands it to both features, whose socket adapters use it. No adapter names
another, and nothing is copied.

In the core, a thread serves each connection.

- A session may sit idle for as long as Claude Code runs. The 30-second wait for a line that
  `protocol`'s socket has does not apply here.
- One line may be as long as a whole file (the text of a replace), so the limit on a line is
  stated and tested.
- A panic while answering one message ends that session and nothing else: its connection is
  closed, `close_session` is called, and the core and a later `stop` are unharmed. (Issue #4 is
  the same fault on `protocol`'s side; it is fixed here if the same means serve both.)

`tool_server` has one port, the link to sessions. Its commands:

- `serve_tools`: take connections until `stop_serving`; each connection is a session.
- `stop_serving`: as above.
- `bridge`: the client's end, which `sorcerer-ide tools` runs. The real adapter copies the
  process's standard input to the socket and the socket to standard output. Reading and writing
  those streams is I/O, so it is the adapter's, not `src/main.rs`'s. The in-memory double
  takes the lines a test gives it and keeps the lines that come back.

### 5.7 `protocol` and `cli`

One new request, `sessions`, answered by the `agents` query: for each session its number, the
client's name and version if known, and how many seconds it has been connected.

```
$ sorcerer-ide sessions
1  claude-code 2.1.337  connected for 3 min
2  (not yet named)      connected for 0 min

$ sorcerer-ide sessions          # when there are none
no sessions are connected
```

`sorcerer-ide tools` is a new subcommand. Like `serve`, it is not a request.

The author in an event is written `person`, `disk` or `session 1`.

### 5.8 The repository

- **`.mcp.json`**, committed at the root:
  `{"mcpServers":{"sorcerer":{"command":"sorcerer-ide","args":["tools"]}}}`. An interactive
  Claude Code wants each person's approval first; print mode (`claude -p`) starts the server
  without asking (section 8). `sorcerer-ide` must be on the path (`cargo install --path .`).
- **`CLAUDE.md`** gains a short section: when the `sorcerer` tools are there, change existing
  Rust code with them (`nodes`, `read_node`, `replace_node`, `save_file`), and use the ordinary
  file tools for what they cannot do yet: new files, new functions, files that are not Rust.
- **`CONTRIBUTING.md`** says what `.mcp.json` is for and that it is safe to decline.
- `docs/architecture.md`, `rules.toml` and `scry.toml` are brought in step: the two new
  features, and `protocol` resting on `agents`.

### 5.9 What mixing the two kinds of tool does

Claude Code's own Edit writes straight to the disk. The core sees that as it sees any outside
change (step 3, section 5.5):

- **Nothing unsaved in that file.** The next tool call takes in the disk's text. Every id held
  on that file is then refused with "call `nodes` again". One more call, and the agent goes on.
- **The session had unsaved edits in that file.** `save_file` is refused: "the file changed on
  disk since it was opened". The session cannot discard, so the person decides:
  `sorcerer-ide discard <file>` keeps the disk's text. This is a rough edge of the step, and the
  instructions in `CLAUDE.md` say how to stay off it: save before using Edit on the same file.

## 6. Dependencies

None added.

## 7. Tests

Service level, in memory, on the example file:

- the session of section 2, sent as MCP lines to the function of section 5.4: `initialize`,
  `tools/list` (five tools), then the four calls, with the ids and texts of section 2;
- the replace's event carries `Author::Session(1)`; the save's event carries it too; the same
  two requests through `protocol` carry `Author::Person`;
- two sessions: both read `now` as `106@5613ed51.76887934`; session 2 replaces it; session 1's
  replace is refused with the text of section 5.5, naming `106@82d8e9cc.89d5d34a`;
- a session opened with only `nodes` and `read_node`: `tools/list` shows two tools, and a call
  of `replace_node` is refused and changes nothing;
- `nodes` on a file of more than 200 nodes gives the counts; narrowed by kind it gives the list;
  narrowed to a kind that still has more than 200, it gives one count;
- `stop_serving` with a session idle: the session ends and `serve_tools` returns;
- a panic while answering one message ends that session, and the next session works;
- each row of the message table, among them a line that is not JSON and a call with a missing
  argument;
- `agents`: numbers are given in order and never reused; `close_session` removes one;
  `sessions` reports seconds connected from a fixed clock; a client name with control characters
  is cleaned;
- `protocol` and `cli`: `sessions` with none, one and two sessions;
- a request `workspace` would accept is never refused by `tool_server` for a session that may
  call the tool.

The real adapter gets one test of its own in a temporary folder (Unix only): two connections are
two sessions, and closing one ends that session. `tests/program.rs` gains a run of the built
program: `serve`, then `tools` with piped input and output speaking the lines of section 2,
then `sessions`, then `stop`, which ends the bridge.

No test starts Claude Code or calls a model.

## 8. What you can run at the end

- The session of section 2 with the installed Claude Code, on this repository, with
  `sorcerer-ide sessions` in another terminal.
- Two Claude Code sessions at once: `sessions` lists two, and a node one of them changed is
  refused to the other.
- `sorcerer-ide stop` while a session is connected: the core stops, and Claude Code shows the
  server as gone.

**The plan's first task is a short experiment** with a throwaway MCP server (a script that logs
every line it is sent), before anything is built:

1. what the installed Claude Code sends first, and which answer makes it fall back to the
   2025-11-25 handshake;
2. the `clientInfo` it gives;
3. whether a subagent it starts sees the tools. If it does, its calls arrive on the same pipe and
   are the same session, since there is one bridge for each Claude Code process;
4. that a project's `.mcp.json` in the form of section 5.8 is accepted.

**The answers** (2026-12-23, macOS, Claude Code 2.1.337 in print mode; Linux was not tried):

1. `server/discover` comes first. The error -32601 leads to `initialize` with protocol version
   2025-11-25, then `notifications/initialized` and `tools/list`. No row of section 5.4 changes.
2. `{"name":"claude-code","title":"Claude Code","version":"2.1.337",…}`, with a description and a
   website.
3. A subagent sees the tools. Its call arrives on the same pipe, and nothing in it says that a
   subagent sent it, so it is the same session. This is written into `docs/architecture.md`,
   where it is an open question today.
4. The form is accepted. Print mode started the server with nothing approved, while
   `claude mcp list` called the same server "pending approval". The question an interactive
   session asks was not seen.
5. The server had `PATH`, `USER` and `TMPDIR`. `XDG_RUNTIME_DIR` was not set where Claude Code
   was started; when it was, the server had it too. A core and a Claude Code started from
   different environments can still look in different folders for the socket.

One more thing the log showed: Claude Code ends the server with an interrupt signal (SIGINT), and
the script was gone before it read the end of its input, four times out of four. A bridge that is
killed is the ordinary end of a session, not a rare one.

One measurement is recorded: the time of one `read_node` call through the bridge, from the line
written to the line read.

## 9. Calls made by the author, open to overrule

- A session is named by its number, and what the client says it is decides nothing (4.3).
- MCP is written by hand, and only the 2025-11-25 handshake unless the experiment says more is
  needed (4.2, 5.4).
- `nodes` answers a long list with counts, and the limit is 200 nodes (4.4).
- The type of a session's number lives in `workspace`, beside `Author` (5.3).
- `file_saved` gains an author (5.3).
- Every session gets all five tools. The check is real and tested, but nothing in this step
  gives a session fewer (5.2, 5.5).
- A session may save a named file, and may not save everything, discard or stop (5.5).
- The tool texts are `tool_server`'s own and are not shared with `cli` (5.5).
- Events are not passed to the agent (5.3).
- `stop` is not refused while a session is connected (5.6).
- With no core serving, the bridge fails and does not start one (5.6).
- `.mcp.json` is committed, in a public repository (5.8).
- The socket folder, its checks and the one lock become a port of `platform`, built once by
  `src/main.rs` (5.6). This is a ruling on the layout, so worth a look.
- `src/main.rs` ends the tools listener after `protocol`'s `serve` returns (5.1).
- Both sockets are bound before "serving" is printed, closing issue #3 (5.1).
- A panic in a session's thread ends only that session (5.6).
- `agents` has no port of its own in this step (5.2).

## 10. Left to the builder

- The names and exact shapes of the types, among them the session's number and the grant.
- Where the one reader of a node's short form lives, so that `cli` and `tool_server` share it.
- The JSON schema of each tool's arguments, and each tool's description.
- The name of the tools socket's file, and the limit on a line.
- What the bridge does with a line that arrives half-written when the other side closes, and
  how it ends while it waits on standard input.
- How the send-only path of `src/main.rs` builds `protocol` now that it also takes `agents`.
- Whether `lines` is an array of two numbers, and how `sessions` rounds minutes.
- The first half of issue #9 (a discard's step is recorded as the person's) if it falls out of
  the change to `Author`; otherwise it stays open.
- Bringing `docs/architecture.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `rules.toml` and `scry.toml`
  in step.
- Each gap found in the generators or in `spellbook check` is noted, not worked around.
