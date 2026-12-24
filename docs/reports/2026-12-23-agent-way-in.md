# The agent's way in: report, 2026-12-23

What step 4 built, what trying it with the installed Claude Code showed, and what the build
taught about the generators and the spec. The design is in
[the agent-way-in spec](../superpowers/specs/2026-12-23-agent-way-in-design.md).

## What was built

- **`agents`:** the sessions connected now, behind a lock. Commands `open_session`,
  `name_client`, `close_session`; queries `sessions` and `may_call`. A session is a number, the
  time it connected, what the client says it is (kept to 64 characters each and cleaned), and
  the tools it may call.
- **`tool_server`:** the Model Context Protocol (MCP), by hand, one JSON object per line. One
  connection is one session. Five tools: `nodes`, `read_node`, `replace_node`, `save_file` and
  `unsaved_files`, each one command or query of `workspace`, called with `Author::Session(n)`.
  Its port `SessionLink` has a socket adapter and an in-memory double.
- **`workspace`:** `Author::Session` and `SessionNumber`; `file_saved` now carries its author.
- **`protocol` and `cli`:** the request `sessions`, and the commands `sorcerer-ide sessions` and
  `sorcerer-ide tools` (the bridge: standard input and output to the tools socket).
- **`platform`:** the port `CoreSockets` (the folder, its checks, the one lock and the two
  sockets), with a Unix adapter and a double that refuses. Both ways in use it.
- **`src/main.rs`:** two listeners, both bound before "serving" is printed; a guard that ends the
  agents' listener when `serve` returns, also by a panic.
- **The repository:** `.mcp.json`, and a section of `CLAUDE.md`, `CONTRIBUTING.md`,
  `README.md`, `docs/architecture.md`, `rules.toml` and `scry.toml` brought in step.
- **Issues:** the commits close #3 (both sockets bound before "serving") and #4 (a panic inside a
  command ends one request, not the core) once they reach main. A panic in the adapter around a
  command is not covered: a later `stop` can still turn into a panic. The first half of #9 (a
  discard's step is recorded as the person's) stays open; the second half is closed.

## What the experiment of Task 1 answered

From [the spec, section 8](../superpowers/specs/2026-12-23-agent-way-in-design.md), with Claude
Code 2.1.337 on macOS in print mode:

1. `server/discover` comes first, with a string id. The error -32601 leads to `initialize` with
   protocol version 2025-11-25, about 2 ms later, on the same connection.
2. `clientInfo` is `claude-code`, `Claude Code`, `2.1.337`, with a description and a website.
3. A subagent sees the tools. Its calls arrive on the same pipe with nothing to tell them
   apart, so they are the same session. This is now in `docs/architecture.md` and no longer an
   open question.
4. `.mcp.json` in the form of section 5.8 is accepted. Print mode started the server with nothing
   approved; `claude mcp list` called it "pending approval". The interactive question was not
   seen; CONTRIBUTING.md says only that Claude Code lists the server as waiting for approval until
   a person approves it in an interactive session, and that print mode starts it without asking.
5. The server had `PATH`, `USER` and `TMPDIR`. `XDG_RUNTIME_DIR` was passed through only when
   set where Claude Code started.

Claude Code ends the server with SIGINT, and the server was gone before it read the end of its
input. The bridge treats that as the ordinary end of a session.

## The dry run

Done by the builder, in print mode, in a clone of the repository in a temporary folder, with a
core started there. The program was found on the path from the release build's folder, for that
shell only. Every `CLAUDE_CODE_*` variable and `CLAUDECODE` was unset. The command was
`claude -p` with `--model haiku`, `--no-session-persistence`, `--max-budget-usd 0.50`, and only
the five `mcp__sorcerer__` tools allowed. The clone had this branch's `.mcp.json` and `CLAUDE.md`
copied in (they were not yet committed). The prompt, the same each time, in a person's words:

> In FixedClock, add a comment line "// the time given" to the body of now.

Three attempts were made. The first never reached Claude Code: my script used `timeout`, which
this system does not have. It is not counted as a run and cost nothing. The other two:

| run | what happened | cost |
|---|---|---|
| 1 | `nodes`, then `read_node` with `76887934` (the hash alone): refused, "`76887934` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934." Then `read_node` with the full id, `replace_node` (the node became `106@82d8e9cc.89d5d34a`), `save_file`. 8 turns. | $0.0057 |
| 2 | `nodes`, then Claude Code's own Read of the file, then `replace_node` with the bare hash: refused with the same text. `save_file` ("nothing to save"), then `replace_node` with the full id, `save_file`, and a Bash `sed` to look at the file. 10 turns. | $0.0060 |

In both runs:

- After Claude Code ended, `sorcerer-ide sessions` said `no sessions are connected`. In run 1 it
  was asked only once, 25 seconds in, after the run had ended. In run 2 it was polled twice a
  second from a third process and listed `1  claude-code 2.1.337  connected for 0 min` from
  within two seconds of the start until the end.
- The file on the disk changed by one line, `// the time given`, in the body of `now`, and
  `sorcerer-ide status` said `nothing unsaved`.
- Claude Code used the core's tools for the change and not its own Edit. It used Bash (a
  read-only `grep` or `sed`, which print mode allows) and, once, Read, for looking. The ids
  matched section 2: `now` is `106@5613ed51.76887934`, and after the change
  `106@82d8e9cc.89d5d34a`.
- It followed `CLAUDE.md`: it saved the file, and did not use Edit.

**Where the agent stumbled over a tool's text.** In both runs the model first gave `node` as the
hash alone. The `node` argument has no description in the tool's schema (it is `{"type":
"string"}`), and the description of `read_node` and `replace_node` does not say what a node id
looks like. The refusal named the right form and the agent recovered at once, so it cost one
call. A line on the argument would probably avoid it. This was done in the final fix wave: every
argument of every tool now has a short description in the tool's schema, and `node` says "The
whole id of the node, as `nodes` gives it, such as 106@5613ed51.76887934." (the schema goes past
the plan's on purpose). The next section says whether it was tried again.

**After the fix wave**, the same set-up and prompt were tried again in folders of two kinds:

| where the clone was | runs | what Claude Code did |
|---|---|---|
| an ordinary temporary folder | 4, haiku | used the core's tools for the change every time, and gave the whole node id at the first try every time |
| a folder Claude Code keeps for a session's scratch files | 14: 11 haiku, 3 sonnet | never called a tool; tried its own Edit, which print mode refused without permission |

The difference was `CLAUDE.md`. Asked, Claude Code quoted the section "Changing code through the
core" in the first folder and said that it had no such file in the second. So the description of
`node` does what it was added for, and what leads an agent to the tools is `CLAUDE.md`: with the
tools connected but that file not read, it uses its own Edit. In the second folder, a prompt that
began with "Use the sorcerer tools" was enough: three runs of three made the change through them
(one gave the bare hash first and was put right by the refusal). Two attempts made before these also
used no tool; where their clone lay was not written down.
In a repository with no such section in its `CLAUDE.md`, a person has to ask for the tools.

One more thing: the dry run did not show an interactive Claude Code, which asks to approve the
server, and it did not show the server being shown as gone when the core stops.

## Other things tried, by script and without Claude Code

On a clone, with a core started there:

- **Two sessions.** Two `sorcerer-ide tools` processes: `sessions` listed two. Both read `now`
  as `106@5613ed51.76887934`. Session 1 replaced it (`106@82d8e9cc.89d5d34a`); session 2's
  replace was refused with "the node changed since you read it. It is now:" and the new text, as
  section 5.5 says.
- **`stop` with sessions connected.** `stop` was refused for the unsaved edit (exit 1), as
  `stop` is. `stop --discard` answered `stopped` at once; both bridges ended with status 0 and
  said `the core closed the connection` on standard error; `serve` ended with status 0.
- **The commands of the checkpoint, as written.** `serve`, `sessions`, `stop --discard`, then
  `git checkout -- src/platform/adapters/fixed_clock.rs` and `git status` clean: all work as
  written. (After `stop --discard` the disk was not changed, so the checkout had nothing to
  restore.)

## The measurement

One `read_node` call through the bridge took 0.10 ms at p50, 0.14 ms at p90 and 0.31 ms at p99
over 200 calls (see [the measurement](../measurements/2026-12-23-agent-way-in.md)).

## The hand run

To come, by the maintainer, with `cargo install --path .` first:

1. `sorcerer-ide serve` in one terminal; `claude` in another, approving the server, and ask for
   the change of section 2; `sorcerer-ide sessions` in a third.
2. A second `claude`: `sessions` lists two; both read `now`; one changes it and the other's
   change is refused.
3. `sorcerer-ide stop --discard`: Claude Code shows the server as gone.
4. `git checkout -- src/platform/adapters/fixed_clock.rs`, then `git status` is clean.

What was seen: _(not yet run)_

## Decisions the build changed or settled

For the maintainer to confirm or overrule.

1. **`agents`' domain names `workspace::SessionNumber`** (spec 5.1 and 5.3). So the rule "a domain
   uses the kernel and std only" gets the written exception "and the vocabulary a lower feature
   re-exports", in `CLAUDE.md`, `docs/architecture.md`, `scry.toml` and the message and comment
   of `rules.toml`, worded the same way. `spellbook check` does not see the exception; it finds
   no path through `adapters`, `commands`, `queries`, `main`, `platform` or `ports`, and a
   re-exported type is none of these. The alternative is to move the type into the kernel.
2. **The bridge says `the core closed the connection`**, not that the core stopped (plan
   decision 11): a line over 16 MiB or a panic also ends one session while the core goes on.
3. **`Client` has private fields and accessors** (`name()`, `version()`); only `Client::cleaned`
   makes one, so the cleaned text is a guarantee.
4. **`arguments` that is not an object is the MCP error -32602**, and a line with `result` and no
   `method` is "invalid request" (-32600), since the server sends no requests and no reply is due.
5. **U+2028 and U+2029 are escaped in every reply**, since some line readers end a line there.
6. **`[35.0, 37.0]` is accepted for `lines`**, as JSON Schema's `integer` includes it (plan
   decision 9).
7. **A drop guard in `src/main.rs` ends the agents' listener** also when `serve` panics, so the
   core does not hang holding the lock.
8. **`accept` runs on a thread of its own**, so `stop` needs neither the socket's file nor a free
   file handle. Before, with the tools socket's file deleted, `stop` said "stopped" and the core
   stayed, holding the lock (plan decision 1 changed).
9. **A request whose client has already closed is served on macOS too**, not dropped (Task 3).

## Open points

- A panic in the middle of saving several files leaves the earlier ones written but listed as
  unsaved. The next save is refused ("changed on disk"); `discard` settles it.
- `nodes` lists the root twice: `file` (node 0) and `source_file`.
- An agent that does not read its replies can hold `stop` up for 30 seconds, the limit of each
  system write; one that reads a little every 29 seconds can hold it for longer.
- An agent that also has a shell can run `sorcerer-ide replace|save|discard|stop` and is recorded
  as `person`, so in this step `person` means whoever typed at the command line.
- `replace_node` on the one `file` node of a file that is not Rust overwrites the file whole.
- `save_file` of a file that is not open says "nothing to save" (issue #5).
- `read_node` has no limit on the size of its answer, as `nodes` has.
- Subagents share their parent's session; nothing in a call tells them apart.
- The queue of accepted connections has no limit of its own. With the limit on open files at 64
  and over 100 clients, some connections were dropped; at 256 none were.
- CI on main was red on Windows since step 3 (dead code in the old socket adapter, and
  `tests/workspace_real_disk.rs` using Unix-only code without a guard). Both are changed on this
  branch, but Windows is proved only when CI runs. The macOS job has had no runner. Each CI job now
  has `timeout-minutes: 30`.
- Not run: Linux, Windows, an interactive Claude Code.

## Where the generators and `spellbook check` did not fit

Each line is one to file against spellbook.

- No generator for a port of `platform`: `spellbook new port` needs a feature with a `main.rs`.
  `CoreSockets` was written by hand.
- `feature`: `real()` and `in_memory()` take no arguments, but `agents` needs the clock, and
  `tool_server` is built on two other features. The generated `main.rs` was rewritten twice.
- `port` refuses a feature whose `main.rs` lacks its three marker comments; they were put back by
  hand, with a stub `real()`.
- `port`: adapters are unit structs and the trait has one method with no arguments; a port with
  state and several methods is written by hand.
- `command` and `query`: always a request struct with one `todo_field` and a `()` hole. Several
  commands and queries here take no request (`listen`, `sessions`, `may_call` has a borrowed
  field), and the structs were removed or rewritten. A pure-text query has no use for the
  feature argument.
- `command`, `query`, `feature` and `port`: the purpose goes on one doc line without wrapping.
- No generator for a public file beside `main.rs` such as `messages.rs`, nor for its `pub use`
  lines.
- `spellbook check` rule `queries-call-no-command` matches the word `commands` in any path, so a
  query cannot name another feature's command types (`workspace::commands::replace_node::Replaced`);
  two fields were copied.
- `spellbook check` does not see the exception of decision 1, nor which feature a file is in, nor
  calls that go sideways or upward.
