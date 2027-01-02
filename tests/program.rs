//! The built program, run as a person or an agent runs it: `serve` in one process, the other
//! commands in more, over real sockets, on a real disk in a temporary folder. These are the
//! session of §2 of the thin-path design, typed, and that of §2 of the agent-way-in design, sent
//! through `sorcerer-ide tools`. A core that has printed that it is serving answers the next
//! command, so nothing sleeps. Every wait has a deadline, so a fault fails a test and never
//! leaves it hanging.
#![cfg(unix)]

mod support;

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::next_message::next_message;
use sorcerer_ide::protocol::commands::watch::watch;
use sorcerer_ide::protocol::main::{Protocol, Watched};
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Message, Push, Reply, Request, WireBlock, WireEdit, WireNode, WirePlace,
    WireTask, WireWhat,
};
use sorcerer_ide::workspace::main::Workspace;
use support::git_folder::begin_a_repository;
use support::kept_record::KeptRecord;
use support::the_program::{a_shell_over_the_program, the_program};
use support::watched_core::{summary, typed_at};
use support::{
    A_PATH, AGREE_TEST, CLOCK_A, CLOCK_D, CLOCK_PATH, NOW_COMMENTED, SYSTEM_CLOCK,
    SYSTEM_CLOCK_PATH, VERSION_A,
};
use tempfile::TempDir;

/// The longest any one wait may take. A passing test comes near it only on a busy disk under macOS, where
/// all the tests of this file together were seen to take 25 seconds.
const LONGEST_WAIT: Duration = Duration::from_secs(60);

/// For a shell that is started with the program and the arguments of a bridge: it runs that bridge.
const A_BRIDGE: &str = "\"$0\" tools \"$@\"";

/// What a shell does next, when its bridge has not ended it.
const GOES_ON: &str = "echo it goes on";

/// Variables that a person may have set for their own `claude`, and that the core does not pass on.
const NOT_PASSED_ON: [&str; 3] = [
    "CLAUDE_CODE_SHELL_PREFIX",
    "CLAUDE_CODE_SIMPLE",
    "CLAUDE_CODE_PLUGIN_DIRS",
];

const THE_PERSON_S_KEY: &str = "ANTHROPIC_API_KEY";

/// A repository in a temporary folder, with version A in it, and a socket folder of its own so
/// that no other test or program shares the socket.
struct Repository {
    folder: TempDir,
    /// What the core writes beside the repository, as it watches that.
    outside: TempDir,
}

impl Repository {
    fn with_version_a() -> Repository {
        let folder = TempDir::new().unwrap();
        begin_a_repository(folder.path());
        let file = folder.path().join(A_PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, VERSION_A).unwrap();
        let runtime = folder.path().join("x");
        std::fs::create_dir(&runtime).unwrap();
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
        let outside = TempDir::new().unwrap();
        Repository { folder, outside }
    }

    /// A repository whose `tests/clock.rs` is the example file of the missing edits' design.
    fn with_clock_a() -> Repository {
        let repository = Repository::with_version_a();
        let file = repository.folder.path().join(CLOCK_PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, CLOCK_A).unwrap();
        repository
    }

    fn read_file(&self, path: &str) -> String {
        std::fs::read_to_string(self.folder.path().join(path)).unwrap()
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = the_program(&self.histories());
        command
            .args(arguments)
            .current_dir(self.folder.path())
            .env("XDG_RUNTIME_DIR", self.folder.path().join("x"));
        command
    }

    /// The folder of the histories, which is not there before a core records one.
    fn histories(&self) -> PathBuf {
        self.outside.path().join("histories")
    }

    fn run(&self, arguments: &[&str]) -> Ended {
        self.run_with_input(arguments, "")
    }

    fn run_with_input(&self, arguments: &[&str], input: &str) -> Ended {
        let mut running = Running::start(&mut self.command(arguments));
        running.write(input);
        running.close_input();
        running.ended()
    }

    /// A core serving this repository, once it has printed its first line.
    fn serve(&self) -> Core {
        Core::started(&mut self.command(&["serve"]))
    }

    /// The bridge an agent starts, with its input open.
    fn tools(&self) -> Running {
        Running::start(&mut self.command(&["tools"]))
    }

    /// A program that starts the bridge with `more` arguments, as an agent does, and says `it goes on` once the bridge has
    /// ended. It is a shell, as a bridge with a ticket would end the test itself.
    fn agent_with_a_bridge(&self, more: &[&str]) -> Running {
        self.agent_that_runs(&format!("{A_BRIDGE}; {GOES_ON}"), more)
    }

    fn agent_that_runs(&self, script: &str, more: &[&str]) -> Running {
        let mut agent = a_shell_over_the_program(script, &self.histories());
        agent
            .args(more)
            .current_dir(self.folder.path())
            .env("XDG_RUNTIME_DIR", self.folder.path().join("x"));
        Running::start(&mut agent)
    }

    /// A connection that watches `main`, as a window opens it, with the reply to its `Watch` read. The
    /// test makes it itself: no command of the program keeps a connection open.
    fn watching_main(&self) -> Watched {
        let root = std::fs::canonicalize(self.folder.path()).unwrap();
        let sockets = self.folder.path().join("x/sorcerer-ide");
        let sockets = UnixCoreSockets::in_folder(&sockets, &root);
        let (workspace, _) = Workspace::real(root);
        let workspace = Arc::new(workspace);
        let documents = Arc::new(Documents::real(Arc::clone(&workspace), self.folder.path()));
        let agents = Arc::new(Agents::real(self.folder.path()));
        let review = support::review_over(&workspace, &agents, &documents);
        let tasks = support::tasks_over(&agents, &documents);
        let definitions = support::definitions_over(&workspace);
        let client = Protocol::real(
            workspace,
            agents,
            documents,
            definitions,
            review,
            tasks,
            Arc::new(sockets),
        );
        let watched = watch(&client, "main").unwrap();
        next(&watched);
        watched
    }

    /// Asks for the sessions until the answer is `expected`: a session is opened and closed a
    /// moment after its bridge starts and ends.
    fn wait_for_sessions(&self, expected: &str) {
        let deadline = Instant::now() + LONGEST_WAIT;
        loop {
            let sessions = self.run(&["sessions"]);
            if sessions.out == expected {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "waited for {expected:?}, and it is {sessions:?}"
            );
            std::thread::yield_now();
        }
    }

    /// The file of the socket for agents, while a core listens on it: the one that ends in `.mcp`.
    fn agents_socket(&self) -> PathBuf {
        std::fs::read_dir(self.folder.path().join("x/sorcerer-ide"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| path.extension().is_some_and(|extension| extension == "mcp"))
            .unwrap()
    }

    fn on_disk(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }

    fn file(&self) -> PathBuf {
        self.folder.path().join(A_PATH)
    }
}

/// A `serve` running in its own process.
struct Core {
    running: Running,
    first_line: String,
}

impl Core {
    /// The core that `serve` starts, once it has printed its first line.
    fn started(serve: &mut Command) -> Core {
        let running = Running::start(serve);
        let first_line = running.output.next_line().unwrap_or_default();
        Core {
            running,
            first_line,
        }
    }

    /// Waits for the core to end by itself, well and without a complaint.
    fn ended_well(self) {
        let ended = self.running.ended();
        assert!(ended.status.success(), "{ended:?}");
        assert_eq!(ended.err, "");
    }
}

/// One run of the program that has not been waited for yet. A test that fails before its end
/// kills it.
struct Running {
    process: Child,
    input: Option<ChildStdin>,
    output: Printed,
    errors: Printed,
}

/// How a run ended, and what it printed that the test had not read before.
#[derive(Debug)]
struct Ended {
    status: ExitStatus,
    out: String,
    err: String,
}

impl Running {
    fn start(command: &mut Command) -> Running {
        let _turn = one_start_at_a_time();
        let mut process = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Running {
            input: process.stdin.take(),
            output: Printed::by(process.stdout.take().unwrap()),
            errors: Printed::by(process.stderr.take().unwrap()),
            process,
        }
    }

    /// Writes `text`, which must be short enough for a pipe to hold: a write has no deadline.
    fn write(&mut self, text: &str) {
        let input = self.input.as_mut().unwrap();
        input.write_all(text.as_bytes()).unwrap();
    }

    fn close_input(&mut self) {
        self.input = None;
    }

    /// Sends one message to a bridge and gives the one line that answers it.
    fn ask(&mut self, message: &Value) -> Value {
        self.write(&format!("{message}\n"));
        let reply = self.output.next_line().expect("the output ended");
        serde_json::from_str(&reply).unwrap()
    }

    /// Calls a tool through a bridge and gives its text, once the tool has not refused.
    fn call(&mut self, id: u32, tool: &str, arguments: Value) -> String {
        let reply = self.ask(&json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": tool, "arguments": arguments}}));
        assert_eq!(reply["id"], id, "{reply}");
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    }

    fn kill(mut self) {
        self.process.kill().unwrap();
        self.ended();
    }

    /// Waits for the program to end. Its input stays as it is: a test that wants it closed closes
    /// it first.
    fn ended(mut self) -> Ended {
        let out = self.output.the_rest();
        let err = self.errors.the_rest();
        Ended {
            status: self.exit_status(),
            out,
            err,
        }
    }

    /// How the process ended. Its output has ended before, so it is about to be gone.
    fn exit_status(&mut self) -> ExitStatus {
        let deadline = Instant::now() + LONGEST_WAIT;
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(Instant::now() < deadline, "the program did not end");
            std::thread::yield_now();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // Ended already is what a passing test leaves: there is nothing to do then.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Held while a program is started. macOS makes a pipe and marks it as not to be inherited in two steps. A program started
/// by another test between the two would keep this one's input open, so they take turns.
fn one_start_at_a_time() -> MutexGuard<'static, ()> {
    static STARTING: Mutex<()> = Mutex::new(());
    STARTING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a program prints on one of its two outputs, read by a thread of its own so that a wait
/// for it can have a deadline. Each line keeps its line end. Output that cannot be read, such as
/// bytes that are not UTF-8, arrives as the error it gave, so it is not taken for the end.
struct Printed(Receiver<io::Result<String>>);

impl Printed {
    fn by(stream: impl Read + Send + 'static) -> Printed {
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            let mut stream = BufReader::new(stream);
            while let Some(line) = line_of(&mut stream).transpose() {
                let failed = line.is_err();
                // A test that has ended reads no more; the rest is still taken from the program.
                let _ = sender.send(line);
                if failed {
                    return;
                }
            }
        });
        Printed(lines)
    }

    /// The next line, or `None` once the program has closed this output.
    fn next_line(&self) -> Option<String> {
        match self.0.recv_timeout(LONGEST_WAIT) {
            Ok(line) => Some(line.expect("the output can be read")),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => panic!("nothing was printed in {LONGEST_WAIT:?}"),
        }
    }

    fn the_rest(&self) -> String {
        std::iter::from_fn(|| self.next_line()).collect()
    }
}

/// The next line of `stream` with its line end, or `None` at the end.
fn line_of(stream: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut line = String::new();
    let read = stream.read_line(&mut line)?;
    Ok((read > 0).then_some(line))
}

/// What Claude Code 2.1.337 sends to open a session.
fn initialize() -> Value {
    json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25",
        "capabilities": {"roots": {}},
        "clientInfo": {
            "name": "claude-code",
            "title": "Claude Code",
            "version": "2.1.337",
            "description": "Anthropic's agentic coding tool",
            "websiteUrl": "https://claude.com/claude-code"
        }
    }})
}

fn ping(id: u32) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "ping"})
}

fn pong(id: u32) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": {}})
}

/// The arguments that put [`NOW_COMMENTED`] in place of `now`.
fn comment_now() -> Value {
    json!({"file": A_PATH, "node": NOW, "text": NOW_COMMENTED})
}

/// Version A with [`NOW_COMMENTED`] in place of `now`.
fn version_a_commented() -> String {
    VERSION_A.replacen(&VERSION_A[990..1043], NOW_COMMENTED, 1)
}

/// Where the example's last step moves `tests/clock.rs` to.
const FIXED_CLOCK_PATH: &str = "tests/fixed_clock.rs";

const NOW: &str = "106@5613ed51.76887934";

#[test]
#[should_panic(expected = "InvalidData")]
fn output_that_cannot_be_read_is_not_the_end_of_the_output() {
    Printed::by(&b"\xff\n"[..]).the_rest();
}

#[test]
fn the_session_of_section_2() {
    let repository = Repository::with_version_a();
    let core = repository.serve();

    let nodes = repository.run(&["nodes", A_PATH, "--kind", "function_item"]);
    assert!(nodes.status.success());
    assert_eq!(
        nodes.out,
        " 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {\n\
         106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {\n"
    );

    let read = repository.run(&["read", A_PATH, NOW]);
    assert_eq!(
        read.out,
        "fn now(&self) -> SystemTime {\n        self.time\n    }\n"
    );

    let new_text = format!("{NOW_COMMENTED}\n");
    let replaced = repository.run_with_input(&["replace", A_PATH, NOW], &new_text);
    assert!(replaced.status.success());
    assert!(
        replaced
            .out
            .starts_with("changed, not saved. The node is now 106@"),
        "{}",
        replaced.out
    );

    let again = repository.run_with_input(&["replace", A_PATH, NOW], &new_text);
    assert_eq!(again.status.code(), Some(1));
    assert!(again.err.contains("the node changed since you read it"));

    assert_eq!(repository.on_disk(), VERSION_A);
    let saved = repository.run(&["save", A_PATH]);
    assert_eq!(saved.out, format!("saved {A_PATH}\n"));
    assert_eq!(repository.on_disk(), version_a_commented());

    let stopped = repository.run(&["stop"]);
    assert_eq!(stopped.out, "stopped\n");
    core.ended_well();
}

#[test]
fn a_file_made_and_added_to_at_the_command_line() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let new_file = "fn a() {}\n";

    let created = repository.run_with_input(&["create", "src/new.rs"], new_file);
    assert!(
        created
            .out
            .starts_with("created src/new.rs, not saved. The file is 0@")
            && created.out.ends_with(" (1 line)\n"),
        "{}",
        created.out
    );

    let status = repository.run(&["status"]);
    assert_eq!(status.out, "src/new.rs  unsaved\n");

    let function = repository.run(&["nodes", "src/new.rs", "--kind", "function_item"]);
    let id = function.out.split_whitespace().next().unwrap().to_string();
    let inserted =
        repository.run_with_input(&["insert", "src/new.rs", "--after", &id], "fn b() {}\n");
    assert!(
        inserted
            .out
            .starts_with("inserted at lines 2-2, not saved. The new nodes:\n"),
        "{}",
        inserted.out
    );

    let saved = repository.run(&["save", "src/new.rs"]);
    assert_eq!(saved.out, "saved src/new.rs\n");
    let on_disk = std::fs::read_to_string(repository.folder.path().join("src/new.rs")).unwrap();
    assert_eq!(on_disk, "fn a() {}\nfn b() {}\n");

    repository.run(&["stop"]);
    core.ended_well();
}

#[test]
fn a_file_cut_down_renamed_and_deleted_at_the_command_line() {
    let repository = Repository::with_clock_a();
    let core = repository.serve();

    let third = repository.run(&[
        "nodes",
        CLOCK_PATH,
        "--lines",
        "37-42",
        "--kind",
        "function_item",
    ]);
    let id = third.out.split_whitespace().next().unwrap().to_string();
    let deleted = repository.run(&["delete", CLOCK_PATH, &id]);
    assert!(
        deleted
            .out
            .starts_with("deleted lines 37-42, not saved:\n#[test]\nfn the_system_clock_"),
        "{}",
        deleted.out
    );
    assert_eq!(repository.read_file(CLOCK_PATH), CLOCK_A);

    let saved = repository.run(&["save", CLOCK_PATH]);
    assert_eq!(saved.out, format!("saved {CLOCK_PATH}\n"));
    let cut_down = repository.read_file(CLOCK_PATH);
    assert!(!cut_down.contains("the_system_clock_gives"), "{cut_down}");
    assert!(cut_down.contains("a_clock_can_be_shared_between_threads"));

    let renamed = repository.run(&["rename", CLOCK_PATH, "tests/fixed_clock.rs"]);
    assert_eq!(
        renamed.out,
        format!("renamed {CLOCK_PATH} to tests/fixed_clock.rs\n")
    );
    assert!(!repository.folder.path().join(CLOCK_PATH).exists());
    assert_eq!(repository.read_file("tests/fixed_clock.rs"), cut_down);

    let whole = repository.run(&["nodes", "tests/fixed_clock.rs", "--kind", "file"]);
    let id = whole.out.split_whitespace().next().unwrap().to_string();
    let gone = repository.run(&["delete-file", "tests/fixed_clock.rs", &id]);
    assert_eq!(gone.out, "deleted tests/fixed_clock.rs\n");
    assert!(
        !repository
            .folder
            .path()
            .join("tests/fixed_clock.rs")
            .exists()
    );

    repository.run(&["stop"]);
    core.ended_well();
}

#[test]
fn serving_is_printed_once_it_is_true() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    assert_eq!(
        core.first_line,
        "serving this repository; stop with `sorcerer-ide stop`\n"
    );

    let status = repository.run(&["status"]);
    assert!(status.status.success(), "{}", status.err);

    let second = repository.run(&["serve"]);
    assert_eq!(second.status.code(), Some(1));
    assert_eq!(second.out, "");
    assert_eq!(second.err, "a core is already serving this repository\n");

    assert!(repository.run(&["stop"]).status.success());
    core.ended_well();
}

#[test]
fn outside_a_repository_it_says_so_and_ends_with_2() {
    let output = outside_a_repository(&["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.err.contains("not inside a Git repository"));
}

/// Someone new asks there first.
#[test]
fn outside_a_repository_it_says_what_it_can_do_and_its_version() {
    for (asked, said) in [
        (&["--help"][..], "Usage: sorcerer-ide"),
        (&["read", "--help"], "Usage: sorcerer-ide read"),
        (
            &["--version"],
            concat!("sorcerer-ide ", env!("CARGO_PKG_VERSION")),
        ),
    ] {
        let output = outside_a_repository(asked);
        assert!(output.status.success(), "{output:?}");
        assert!(output.out.contains(said), "{output:?}");
        assert_eq!(output.err, "");
    }
}

/// The program run with `arguments` in a folder that is in no repository.
fn outside_a_repository(arguments: &[&str]) -> Ended {
    let folder = TempDir::new().unwrap();
    let histories = TempDir::new().unwrap();
    let mut command = the_program(histories.path());
    Running::start(command.args(arguments).current_dir(folder.path())).ended()
}

#[test]
fn a_mistake_in_the_arguments_ends_with_2() {
    let repository = Repository::with_version_a();
    let output = repository.run(&["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!output.err.is_empty());
}

/// On macOS `/tmp` is a link, so a path typed through it names the repository in another way than the disk does. Folders
/// that are not there yet may be in it too.
#[test]
fn a_file_typed_through_a_link_to_the_repository_is_found() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let link = repository.outside.path().join("link");
    std::os::unix::fs::symlink(repository.folder.path(), &link).unwrap();
    let through_the_link = |path: &str| link.join(path).to_str().unwrap().to_string();

    let read = repository.run(&["read", &through_the_link(A_PATH), NOW]);
    assert_eq!(
        read.out, "fn now(&self) -> SystemTime {\n        self.time\n    }\n",
        "{read:?}"
    );
    let made = through_the_link("src/new/a.rs");
    let created = repository.run_with_input(&["create", &made], "fn a() {}\n");
    assert!(created.status.success(), "{created:?}");
    assert_eq!(repository.run(&["status"]).out, "src/new/a.rs  unsaved\n");

    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

#[test]
fn a_save_of_a_file_that_is_not_there_ends_with_1() {
    let repository = Repository::with_version_a();
    let core = repository.serve();

    let slip = repository.run(&["save", "src/mian.rs"]);
    assert_eq!(slip.status.code(), Some(1));
    assert!(slip.out.contains("src/mian.rs") || slip.err.contains("src/mian.rs"));

    repository.run(&["stop"]);
    core.ended_well();
}

#[test]
fn with_no_core_running_it_says_how_to_start_one() {
    let repository = Repository::with_version_a();
    let output = repository.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.err.contains("sorcerer-ide serve"));
}

#[test]
fn an_agent_s_session() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let mut bridge = repository.tools();

    let opened = bridge.ask(&initialize());
    assert_eq!(opened["id"], 0);
    assert_eq!(opened["result"]["protocolVersion"], "2025-11-25");
    bridge.write("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    assert_eq!(
        bridge.call(1, "nodes", json!({"file": A_PATH, "kind": "function_item"})),
        " 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {\n\
         106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {"
    );
    assert_eq!(
        bridge.call(2, "read_node", json!({"file": A_PATH, "node": NOW})),
        "106@5613ed51.76887934  lines 35-37\n\
         fn now(&self) -> SystemTime {\n        self.time\n    }"
    );
    assert_eq!(
        bridge.call(3, "replace_node", comment_now()),
        "changed, not saved. The node is now 106@82d8e9cc.89d5d34a"
    );

    let sessions = repository.run(&["sessions"]);
    assert_eq!(
        sessions.out,
        "1  claude-code 2.1.337  connected for 0 min\n"
    );
    let typed = repository.run_with_input(&["replace", A_PATH, NOW], NOW_COMMENTED);
    assert_eq!(typed.status.code(), Some(1));
    assert!(typed.err.contains("106@82d8e9cc.89d5d34a"), "{typed:?}");

    assert_eq!(repository.on_disk(), VERSION_A);
    assert_eq!(
        bridge.call(4, "save_file", json!({"file": A_PATH})),
        format!("saved {A_PATH}")
    );
    assert_eq!(repository.on_disk(), version_a_commented());

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
}

/// Checks that a bridge whose input is still open ends well because the core closed the
/// connection, and that every line it printed on standard output has been read as a reply.
fn closed_by_the_core(bridge: Running) {
    let ended = bridge.ended();
    assert_eq!(ended.status.code(), Some(0));
    assert_eq!(ended.err, "the core closed the connection\n");
    assert_eq!(ended.out, "");
}

#[test]
fn stop_ends_a_bridge_that_sits_idle() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let bridge = repository.tools();
    repository.wait_for_sessions("1  (not yet named)  connected for 0 min\n");

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
}

#[test]
fn a_program_whose_ticket_is_not_good_is_ended_by_its_bridge() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let made_up = "f".repeat(32);

    let ended = repository
        .agent_with_a_bridge(&["--task", &made_up])
        .ended();

    assert_eq!(ended.status.signal(), Some(15), "{ended:?}");
    assert_eq!(ended.err, "the core closed the connection\n");
    assert_eq!(ended.out, "");
    assert!(repository.run(&["stop"]).status.success());
    core.ended_well();
}

/// The person's own agent goes on without the core.
#[test]
fn a_program_without_a_ticket_is_not_ended_by_its_bridge() {
    let repository = Repository::with_version_a();

    let ended = repository.agent_with_a_bridge(&[]).ended();

    assert_eq!(ended.out, "it goes on\n", "{ended:?}");
    assert!(ended.status.success(), "{ended:?}");
}

/// No core serves here, so each bridge has lost it. But `/dev/null` is no agent's program, and a pipe whose other end is
/// closed has nobody behind it: the parent may be another program by now.
#[test]
fn a_bridge_ends_only_a_program_that_holds_its_input() {
    let repository = Repository::with_version_a();
    let made_up = "f".repeat(32);
    let ticket = ["--task", &made_up];

    let nobody = repository.agent_that_runs(&format!("{A_BRIDGE} </dev/null; {GOES_ON}"), &ticket);
    let mut closed =
        repository.agent_that_runs(&format!("read -r _; {A_BRIDGE}; {GOES_ON}"), &ticket);
    closed.close_input();

    for agent in [nobody, closed] {
        let ended = agent.ended();
        assert_eq!(ended.out, "it goes on\n", "{ended:?}");
    }
    let held_open = repository.agent_with_a_bridge(&ticket).ended();
    assert_eq!(held_open.status.signal(), Some(15), "{held_open:?}");
}

#[test]
fn stop_ends_the_core_when_the_file_of_the_agents_socket_is_gone() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let first_line = core.first_line.clone();
    std::fs::remove_file(repository.agents_socket()).unwrap();

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();

    let next_core = repository.serve();
    assert_eq!(next_core.first_line, first_line);
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    next_core.ended_well();
}

#[test]
fn every_reply_arrives_when_the_input_is_closed_at_once() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let requests: String = (1..=50).map(|id| format!("{}\n", ping(id))).collect();

    let ended = repository.run_with_input(&["tools"], &requests);

    let replies: Vec<Value> = ended
        .out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies, (1..=50).map(pong).collect::<Vec<_>>());
    assert_eq!(ended.status.code(), Some(0));
    assert_eq!(ended.err, "");
    assert!(repository.run(&["stop"]).status.success());
    core.ended_well();
}

#[test]
fn tools_with_no_core() {
    let repository = Repository::with_version_a();

    let ended = repository.tools().ended();

    assert_eq!(ended.status.code(), Some(1));
    assert_eq!(
        ended.err,
        "no core is serving this repository; start one with `sorcerer-ide serve`\n"
    );
    assert_eq!(ended.out, "");
}

/// The core finds nothing in its `PATH`, so nothing can be started, whatever is installed here.
#[test]
fn with_no_program_the_task_is_refused() {
    let repository = Repository::with_version_a();
    let nothing = TempDir::new().unwrap();
    let core = Core::started(repository.command(&["serve"]).env("PATH", nothing.path()));
    let watched = watching_now(&repository);

    ask(&watched, &give_a_task(&watched)).unwrap();
    let Message::Reply(Reply::Refused(refusal)) = next(&watched) else {
        panic!("the task was not refused");
    };
    assert_eq!(refusal.reason, "program_not_found");
    assert_eq!(refusal.text, "the claude program was not found");

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();
}

/// The task is told of without asking, each time that something becomes of it.
#[test]
fn an_agent_gets_its_task_and_works_and_ends() {
    let repository = Repository::with_version_a();
    let (stand_in, core) = StandIn::and_a_core_in(&repository);
    let watched = watching_now(&repository);
    ask(&watched, &give_a_task(&watched)).unwrap();

    let root = std::fs::canonicalize(repository.folder.path()).unwrap();
    assert_eq!(
        stand_in.tells(),
        Some(format!("{}\n", root.to_str().unwrap()))
    );
    let input = stand_in.input();
    assert!(input.contains(&format!("- file: {A_PATH}\n")), "{input}");
    assert!(
        input.ends_with("\nThe task:\nmake now monotonic\n"),
        "{input}"
    );

    stand_in.goes_on_to("connect");
    let working = told_until(&watched, |task| task.tool.is_some());
    assert_eq!(working.tool.as_deref(), Some("nodes"));
    assert_eq!(
        (working.state.as_str(), working.session),
        ("working", Some(1))
    );

    stand_in.goes_on_to("finish");
    let done = told_until(&watched, |task| task.state != "working");
    assert_eq!(
        (done.state.as_str(), done.words.as_str()),
        ("done", "Done.")
    );
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    // What the agent's program says on its error stream is shown nowhere.
    core.ended_well();
}

/// An `@path` in what it is told reads no file, and what would change the program is not passed on. The person's key is, as
/// they chose that login.
#[test]
fn an_agent_gets_the_environment_of_the_person_but_for_what_changes_it() {
    let repository = Repository::with_version_a();
    let (stand_in, core) = StandIn::and_a_core_in(&repository);
    let watched = watching_now(&repository);
    ask(&watched, &give_a_task(&watched)).unwrap();
    stand_in.tells().unwrap();

    let no_file_mentions = stand_in.variable("CLAUDE_CODE_DISABLE_FILE_MENTIONS");
    assert_eq!(no_file_mentions.as_deref(), Some("1"));
    assert_eq!(
        NOT_PASSED_ON.map(|name| stand_in.variable(name)),
        [const { None }; 3]
    );
    let key = stand_in.variable(THE_PERSON_S_KEY);
    assert_eq!(key.as_deref(), Some("made up"));

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();
}

/// It never connected, so nothing but the stop can end it.
#[test]
fn a_stop_ends_the_program_of_the_task() {
    let repository = Repository::with_version_a();
    let (stand_in, _core) = StandIn::and_a_core_in(&repository);
    let watched = watching_now(&repository);
    ask(&watched, &give_a_task(&watched)).unwrap();
    assert!(stand_in.tells().is_some(), "it runs");

    ask(&watched, &Request::StopTask { task: 1 }).unwrap();

    assert_eq!(stand_in.tells(), None);
    let stopped = told_until(&watched, |task| task.state == "stopped");
    assert_eq!(stopped.why, None);
}

/// It never connected, so it is the core that ends it, and not its bridge.
#[test]
fn a_core_that_stops_leaves_no_program() {
    let repository = Repository::with_version_a();
    let (stand_in, core) = StandIn::and_a_core_in(&repository);
    let watched = watching_now(&repository);
    ask(&watched, &give_a_task(&watched)).unwrap();
    assert!(stand_in.tells().is_some(), "it runs");

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");

    core.ended_well();
    assert_eq!(stand_in.tells(), None);
}

/// Nothing in the core runs any more, so it is the bridge that ends the program.
#[test]
fn a_core_that_is_killed_leaves_no_program() {
    let repository = Repository::with_version_a();
    let (stand_in, core) = StandIn::and_a_core_in(&repository);
    let watched = watching_now(&repository);
    ask(&watched, &give_a_task(&watched)).unwrap();
    assert!(stand_in.tells().is_some(), "it runs");
    stand_in.goes_on_to("connect");
    assert_eq!(stand_in.tells().as_deref(), Some("connected\n"));

    core.running.kill();

    assert_eq!(stand_in.tells(), None);
}

/// A window on `main`, in which the block of `now` is.
fn watching_now(repository: &Repository) -> Watched {
    now_added(repository);
    repository.watching_main()
}

/// The request for a task at the start of the block of `now`.
fn give_a_task(watched: &Watched) -> Request {
    let block = block_now(watched, A_PATH);
    Request::GiveTask {
        document: "main".to_string(),
        block: block.number,
        version: block.version,
        last_change: block.last_change,
        finding: block.finding,
        range: (0, 0),
        instruction: "make now monotonic".to_string(),
    }
}

/// Reads what the window is told until its only task is as `wanted` says, and gives that task.
fn told_until(watched: &Watched, wanted: impl Fn(&WireTask) -> bool) -> WireTask {
    let deadline = Instant::now() + LONGEST_WAIT;
    while let Ok(Some(message)) = next_message(watched, Some(deadline)) {
        if let Message::Push(Push::Tasks { tasks, .. }) = message
            && let Some(task) = tasks.into_iter().find(&wanted)
        {
            return task;
        }
    }
    panic!("the window was not told of such a task");
}

/// The script that stands in for the `claude` program, in the folder that is the whole PATH of a core. It does what the
/// test says, and ends when the test does.
struct StandIn {
    folder: TempDir,
    tells: Printed,
    goes_on: File,
}

impl StandIn {
    /// A core that serves `repository` and finds this script as its `claude`.
    fn and_a_core_in(repository: &Repository) -> (StandIn, Core) {
        let stand_in = StandIn::new();
        let folder = stand_in.folder.path();
        let mut serve = repository.command(&["serve"]);
        let below_the_root = repository.folder.path().join("src");
        serve.current_dir(below_the_root);
        let the_person_s_own = NOT_PASSED_ON.into_iter().chain([THE_PERSON_S_KEY]);
        serve.envs(the_person_s_own.map(|name| (name, "made up")));
        let core = Core::started(serve.env("PATH", folder).env("STAND_IN", folder));
        (stand_in, core)
    }

    fn new() -> StandIn {
        let folder = TempDir::new().unwrap();
        let in_it = |name: &str| folder.path().join(name);
        // Another test must start nothing meanwhile: it would hold the script open for writing, and Linux runs no such file.
        let turn = one_start_at_a_time();
        std::fs::write(in_it("claude"), include_str!("support/stand_in_claude.sh")).unwrap();
        let may_be_run = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(in_it("claude"), may_be_run).unwrap();
        let pipes = ["tells", "goes_on", "to_the_core", "from_the_core"].map(in_it);
        let made = Command::new("mkfifo").args(&pipes).status().unwrap();
        assert!(made.success());
        drop(turn);
        // Open for both, as the script has not opened its end yet: open for writing alone would wait for that.
        let goes_on = File::options()
            .read(true)
            .write(true)
            .open(in_it("goes_on"));
        StandIn {
            tells: Printed::by(OpenedWhenRead::Closed(in_it("tells"))),
            goes_on: goes_on.unwrap(),
            folder,
        }
    }

    /// The next line that it tells, or `None` once it and its bridge are gone.
    fn tells(&self) -> Option<String> {
        self.tells.next_line()
    }

    fn goes_on_to(&self, next: &str) {
        writeln!(&self.goes_on, "{next}").unwrap();
    }

    /// All of its standard input, once it has told its folder.
    fn input(&self) -> String {
        std::fs::read_to_string(self.folder.path().join("input")).unwrap()
    }

    /// The value of the variable `name` that it was started with, once it has told its folder.
    fn variable(&self, name: &str) -> Option<String> {
        let all = std::fs::read_to_string(self.folder.path().join("environment")).unwrap();
        let mut variables = all.lines().filter_map(|line| line.split_once('='));
        let (_, value) = variables.find(|(each, _)| *each == name)?;
        Some(value.to_string())
    }
}

/// A pipe with a name. To open one waits until the other end is open, so the thread that reads it does that.
enum OpenedWhenRead {
    Closed(PathBuf),
    Open(File),
}

impl Read for OpenedWhenRead {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if let OpenedWhenRead::Closed(path) = self {
            *self = OpenedWhenRead::Open(File::open(path)?);
        }
        match self {
            OpenedWhenRead::Open(pipe) => pipe.read(buffer),
            OpenedWhenRead::Closed(_) => Ok(0),
        }
    }
}

#[test]
fn a_killed_bridge_ends_its_session() {
    let repository = Repository::with_version_a();
    let _core = repository.serve();
    let mut bridge = repository.tools();
    bridge.call(1, "replace_node", comment_now());

    bridge.kill();

    repository.wait_for_sessions("no sessions are connected\n");
    let status = repository.run(&["status"]);
    assert_eq!(status.out, format!("{A_PATH}  unsaved\n"));
}

#[test]
fn stop_is_refused_for_a_session_s_unsaved_edits() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.call(1, "replace_node", comment_now());

    let refused = repository.run(&["stop"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.err.contains(A_PATH), "{refused:?}");
    assert_eq!(bridge.ask(&ping(2)), pong(2));

    assert_eq!(repository.run(&["stop", "--discard"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
    assert_eq!(repository.on_disk(), VERSION_A);
}

/// The whole example of §2 of the missing-edits design, sent through the tools by an agent: a
/// test put after the second one, a new file, the third test and a `use` line taken out, two
/// saves, and a rename. The ids are the ones the agent read in version A.
#[test]
fn an_agent_does_the_whole_example() {
    let repository = Repository::with_clock_a();
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    bridge.write("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");

    let inserted = bridge.call(
        1,
        "insert_node",
        json!({"file": CLOCK_PATH, "after": "113@f5742195.5ba67b5e", "text": AGREE_TEST}),
    );
    assert!(
        inserted.starts_with("inserted at lines 37-43, not saved. The new nodes:\n"),
        "{inserted}"
    );
    let created = bridge.call(
        2,
        "create_file",
        json!({"file": SYSTEM_CLOCK_PATH, "text": SYSTEM_CLOCK}),
    );
    assert_eq!(
        created,
        "created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)"
    );
    assert_eq!(repository.read_file(CLOCK_PATH), CLOCK_A);

    let third_test_deleted = bridge.call(
        3,
        "delete_node",
        json!({"file": CLOCK_PATH, "node": "188@f5742195.88cb94e6"}),
    );
    assert!(
        third_test_deleted.starts_with("deleted lines 45-50, not saved:\n#[test]\nfn the_system_"),
        "{third_test_deleted}"
    );
    assert_eq!(
        bridge.call(
            4,
            "delete_node",
            json!({"file": CLOCK_PATH, "node": "36@f5742195.92a6b6e9"}),
        ),
        "deleted line 9, not saved:\n\
         use sorcerer_ide::platform::adapters::system_clock::SystemClock;"
    );

    assert_eq!(
        bridge.call(5, "save_file", json!({"file": CLOCK_PATH})),
        format!("saved {CLOCK_PATH}")
    );
    assert_eq!(
        bridge.call(6, "save_file", json!({"file": SYSTEM_CLOCK_PATH})),
        format!("saved {SYSTEM_CLOCK_PATH}")
    );
    assert_eq!(repository.read_file(CLOCK_PATH), CLOCK_D);
    assert_eq!(
        bridge.call(
            7,
            "rename_file",
            json!({"file": CLOCK_PATH, "to": FIXED_CLOCK_PATH}),
        ),
        format!("renamed {CLOCK_PATH} to {FIXED_CLOCK_PATH}")
    );

    assert_eq!(repository.read_file(FIXED_CLOCK_PATH), CLOCK_D);
    assert_eq!(repository.read_file(SYSTEM_CLOCK_PATH), SYSTEM_CLOCK);
    assert!(!repository.folder.path().join(CLOCK_PATH).exists());
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
}

/// The core holds the file, as the agent has made it. Another program then writes it again and again, and each search finds
/// the new text at once, whether the system has told the core of the write by then or not.
#[test]
fn an_agent_finds_what_another_program_has_just_written() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    bridge.write("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    let file = "notes.txt";
    bridge.call(
        1,
        "create_file",
        json!({"file": file, "text": "made here\n"}),
    );
    bridge.call(2, "save_file", json!({"file": file}));

    for number in 3..23 {
        let text = format!("written by number {number}.");
        std::fs::write(repository.folder.path().join(file), format!("{text}\n")).unwrap();

        let found = bridge.call(number, "search", json!({"text": text}));

        assert!(
            found.starts_with(&format!("{file}\n  1: {text}\n")),
            "{found}"
        );
    }
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
}

const A_README: &str = "# Notes\n\n| name | n |\n|---|---|\n| a | 1 |\n| b | 2 |\n\nThe end.\n";
const A_MANIFEST: &str =
    "[package]\nname = \"x\"\n\n[dependencies]\nserde = \"1\"\nserde_json = \"1\"\n";

/// The id on the line of a `nodes` reply that ends with `first_line`.
fn id_of_the_line_ending(nodes_reply: &str, first_line: &str) -> String {
    let line = nodes_reply
        .lines()
        .find(|line| line.ends_with(first_line))
        .unwrap_or_else(|| panic!("no line ends with {first_line:?} in {nodes_reply}"));
    line.split_whitespace().next().unwrap().to_string()
}

/// A row after the last row of a table in a Markdown file, and a dependency after a pair of a
/// manifest, each found by `nodes` and saved: the whole text of both files on the disk.
#[test]
fn an_agent_changes_a_table_and_a_manifest() {
    let repository = Repository::with_version_a();
    for (path, text) in [("README.md", A_README), ("Cargo.toml", A_MANIFEST)] {
        std::fs::write(repository.folder.path().join(path), text).unwrap();
    }
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    bridge.write("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");

    let rows = bridge.call(
        1,
        "nodes",
        json!({"file": "README.md", "kind": "pipe_table_row"}),
    );
    let last_row = id_of_the_line_ending(&rows, "| b | 2 |");
    let pairs = bridge.call(2, "nodes", json!({"file": "Cargo.toml", "kind": "pair"}));
    let last_pair = id_of_the_line_ending(&pairs, "serde_json = \"1\"");
    let row = bridge.call(
        3,
        "insert_node",
        json!({"file": "README.md", "after": last_row, "text": "| c | 3 |"}),
    );
    assert!(
        row.starts_with("inserted at lines 7-7, not saved."),
        "{row}"
    );
    let dependency = bridge.call(
        4,
        "insert_node",
        json!({"file": "Cargo.toml", "after": last_pair, "text": "tempfile = \"3\""}),
    );
    assert!(
        dependency.starts_with("inserted at lines 7-7, not saved."),
        "{dependency}"
    );
    assert_eq!(repository.read_file("README.md"), A_README);
    assert_eq!(repository.read_file("Cargo.toml"), A_MANIFEST);

    bridge.call(5, "save_file", json!({"file": "README.md"}));
    bridge.call(6, "save_file", json!({"file": "Cargo.toml"}));

    assert_eq!(
        repository.read_file("README.md"),
        "# Notes\n\n| name | n |\n|---|---|\n| a | 1 |\n| b | 2 |\n| c | 3 |\n\nThe end.\n"
    );
    assert_eq!(
        repository.read_file("Cargo.toml"),
        "[package]\nname = \"x\"\n\n[dependencies]\nserde = \"1\"\nserde_json = \"1\"\ntempfile = \"3\"\n"
    );
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
}

/// What the core answers to `request` on the connection. The pushes that come before the reply are
/// dropped.
fn answer_to(watched: &Watched, request: &Request) -> Answer {
    ask(watched, request).unwrap();
    loop {
        match next(watched) {
            Message::Push(_) => {}
            Message::Reply(Reply::Ok(answer)) => return answer,
            Message::Reply(Reply::Refused(refusal)) => panic!("refused: {refusal:?}"),
        }
    }
}

/// Reads the connection until the message whose summary is `expected`, such as `pushed 2`.
fn read_until(watched: &Watched, expected: &str) {
    while summary(&next(watched)) != expected {}
}

/// Version A as a block of `main`, added on the connection.
fn version_a_added(watched: &Watched) -> WireBlock {
    file_added(watched, A_PATH)
}

/// The whole of `file` as a block of `main`, added on the connection.
fn file_added(watched: &Watched, file: &str) -> WireBlock {
    let add = Request::AddBlock {
        document: "main".to_string(),
        file: file.to_string(),
        node: Some(whole_file(watched, file)),
        at: None,
        place: WirePlace::Top,
    };
    let Answer::BlockAdded { block, .. } = answer_to(watched, &add) else {
        panic!("expected the block");
    };
    // The connection is told of its own block too, right after the reply.
    let told = next(watched);
    assert!(
        matches!(told, Message::Push(Push::BlocksChanged { .. })),
        "{told:?}"
    );
    block
}

/// The id of the file's own node.
fn whole_file(watched: &Watched, file: &str) -> WireNode {
    let whole_file = Request::Nodes {
        file: file.to_string(),
        kind: Some("file".to_string()),
        lines: None,
    };
    let Answer::Nodes(files) = answer_to(watched, &whole_file) else {
        panic!("expected the nodes");
    };
    files[0].node.clone()
}

/// Types `(` and then `)` after `self.time`, which makes version C of version A, and reads until the
/// push of the second.
fn type_the_brackets(watched: &Watched, block: WireBlock) {
    let block_in_b = typed(watched, &block, 1037, "(");
    typed(watched, &block_in_b, 1038, ")");
    read_until(watched, "pushed 2");
}

/// Types `text` at the byte `at` of `block`, and gives the block as the next edit is to name it.
fn typed(watched: &Watched, block: &WireBlock, at: usize, text: &str) -> WireBlock {
    let Answer::Typed { changes, .. } = answer_to(watched, &typed_at(block, at, text)) else {
        panic!("expected the edit to be made");
    };
    WireBlock {
        version: changes[0].new.clone(),
        last_change: changes[0].number,
        ..block.clone()
    }
}

/// `text` with each of `edits` made in it, one after another.
fn with_edits(text: &str, edits: &[WireEdit]) -> String {
    edits.iter().fold(text.to_string(), |mut text, edit| {
        text.replace_range(edit.range.0..edit.range.1, &edit.text);
        text
    })
}

#[test]
fn an_agents_replace_appears_on_a_watching_connection() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let block = version_a_added(&watched);

    let replaced = repository.run_with_input(&["replace", A_PATH, NOW], NOW_COMMENTED);

    assert!(replaced.status.success(), "{replaced:?}");
    let Message::Push(Push::BlockChanged { change, .. }) = next(&watched) else {
        panic!("expected the push of a change");
    };
    assert_eq!((change.block, change.number), (block.number, 1));
    assert_eq!(
        with_edits(&block.text, &change.edits),
        version_a_commented()
    );
    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

/// No window's connection asks for what an agent shows, so the program's own thread tells of it.
#[test]
fn an_agents_block_appears_on_a_watching_connection() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());

    let why = json!([{"file": A_PATH, "node": NOW, "why": "reads the time"}]);
    let said = bridge.call(1, "add_blocks", json!({"blocks": why}));

    assert!(said.contains("lines 35-37: added"), "{said}");
    let Message::Push(Push::BlocksChanged { blocks, by, .. }) = next(&watched) else {
        panic!("expected the push of a list");
    };
    let brought = blocks[0].brought.as_ref().unwrap();
    assert_eq!(brought.why, "reads the time");
    assert_eq!(by.as_ref(), Some(&brought.by));
    drop(bridge);
    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

/// The one test that runs the program's own look at the disk. The new text is renamed into its place, as
/// many editors save, so that the file is never seen half written. While the disk is busy, or was just
/// before the core started, macOS may never tell of a change, so the change is
/// made again until it is told.
#[test]
fn a_file_another_program_changes_appears_on_a_watching_connection() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let block = version_a_added(&watched);

    let told = told_while_repeating(&watched, || {
        let written_beside = repository.folder.path().join("written_beside");
        std::fs::write(&written_beside, version_a_commented()).unwrap();
        std::fs::rename(&written_beside, repository.file()).unwrap();
    });

    let Message::Push(Push::BlockChanged { change, .. }) = told else {
        panic!("expected the push of a change, got {told:?}");
    };
    assert_eq!((change.block, change.number), (block.number, 1));
    assert_eq!(change.author, "disk");
    assert_eq!(
        with_edits(&block.text, &change.edits),
        version_a_commented()
    );
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();
}

/// The first message on `watched` while `change` is made, and made again each time nothing has come for a
/// tenth of a second. No outcome rests on that time: a longer one only makes the test slower.
fn told_while_repeating(watched: &Watched, change: impl Fn()) -> Message {
    let latest = Instant::now() + LONGEST_WAIT;
    while Instant::now() < latest {
        change();
        let soon = Instant::now() + Duration::from_millis(100);
        if let Some(message) = next_but_a_reading(watched, soon).unwrap() {
            return message;
        }
    }
    panic!("nothing was told in {LONGEST_WAIT:?}");
}

/// One hint has every held file looked at, though the program looks at one in each turn. The file that
/// changed is the last in path order, and is under `target/`, where a change is no hint: so the one hint is
/// the look that is asked for.
#[test]
fn one_hint_has_each_held_file_looked_at() {
    let repository = Repository::with_version_a();
    let last = repository.folder.path().join("target/last.rs");
    std::fs::create_dir(last.parent().unwrap()).unwrap();
    std::fs::write(&last, "fn a() {}\n").unwrap();
    let core = repository.serve();
    let watched = repository.watching_main();
    version_a_added(&watched);
    let block = file_added(&watched, "target/last.rs");

    std::fs::write(&last, "fn b() {}\n").unwrap();
    ask(&watched, &Request::LookAtTheDisk).unwrap();

    // The push can come before the reply.
    let change = loop {
        if let Message::Push(Push::BlockChanged { change, .. }) = next(&watched) {
            break change;
        }
    };
    assert_eq!((change.block, change.number), (block.number, 1));
    assert_eq!(change.author, "disk");
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();
}

/// Puts 300 files on the disk, `src/many/100.rs` to `399.rs`, each with a function of its number.
fn put_300_files(repository: &Repository) {
    let folder = repository.folder.path().join("src/many");
    std::fs::create_dir_all(&folder).unwrap();
    for number in 100..400 {
        let text = format!("fn number_{number}() {{}}\n");
        std::fs::write(folder.join(format!("{number}.rs")), text).unwrap();
    }
}

fn find_definitions(typed: &str) -> Request {
    Request::Find {
        what: WireWhat::Definitions,
        typed: typed.to_string(),
    }
}

/// The names of what is found once the core has read the repository: it asks, and asks again each time that the core tells
/// of a reading.
fn found_once_it_is_read(watched: &Watched, typed: &str) -> Vec<String> {
    let deadline = Instant::now() + LONGEST_WAIT;
    loop {
        ask(watched, &find_definitions(typed)).unwrap();
        match next(watched) {
            Message::Reply(Reply::Ok(Answer::Found { rows, complete, .. })) if complete => {
                return rows.into_iter().map(|row| row.name).collect();
            }
            Message::Reply(Reply::Ok(Answer::Found { .. })) => {}
            other => panic!("expected what was found, got {other:?}"),
        }
        let told = next_message(watched, Some(deadline)).unwrap();
        assert!(is_a_reading(&told), "{told:?}");
    }
}

#[test]
fn a_window_finds_every_definition_of_the_repository() {
    let repository = Repository::with_version_a();
    put_300_files(&repository);
    let core = repository.serve();
    let watched = repository.watching_main();

    assert_eq!(
        found_once_it_is_read(&watched, "number_399"),
        ["number_399"]
    );

    repository.run(&["stop"]);
    core.ended_well();
}

#[test]
fn a_look_has_new_files_found() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let deadline = Instant::now() + LONGEST_WAIT;
    found_once_it_is_read(&watched, "");
    let made = repository.folder.path().join("src/made.rs");
    std::fs::write(made, "fn made_by_another() {}\n").unwrap();

    answer_to(&watched, &Request::LookAtTheDisk);
    // The end of the first reading may be told of before this one.
    while found_once_it_is_read(&watched, "made_by") != ["made_by_another"] {
        while !is_a_reading(&next_message(&watched, Some(deadline)).unwrap()) {}
    }

    repository.run(&["stop"]);
    core.ended_well();
}

#[test]
fn a_core_that_reads_the_repository_can_be_stopped() {
    let repository = Repository::with_version_a();
    put_300_files(&repository);
    let core = repository.serve();

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");

    core.ended_well();
}

/// The next message on `watched` until `latest`, as [`next_message`] gives it, but for what tells of a reading: the core
/// tells of the first one at any time after it has started.
fn next_but_a_reading(watched: &Watched, latest: Instant) -> Result<Option<Message>, LinkError> {
    loop {
        let message = next_message(watched, Some(latest))?;
        if !is_a_reading(&message) {
            return Ok(message);
        }
    }
}

/// The next message, but for what tells of a reading.
fn next(watched: &Watched) -> Message {
    match next_but_a_reading(watched, Instant::now() + LONGEST_WAIT) {
        Ok(Some(message)) => message,
        other => panic!("expected a message, got {other:?}"),
    }
}

fn is_a_reading(message: &Option<Message>) -> bool {
    matches!(message, Some(Message::Push(Push::ListRead { .. })))
}

#[test]
fn a_file_is_settled_after_it_is_typed_in() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let block = version_a_added(&watched);

    type_the_brackets(&watched, block);

    let main = Request::DocumentText {
        document: "main".to_string(),
    };
    let Answer::Document(document) = answer_to(&watched, &main) else {
        panic!("expected the document");
    };
    assert!(document.blocks[0].version.starts_with("f7dc094e"));
    assert_eq!(document.blocks[0].text.len(), 1_048);
    let nodes = repository.run(&["nodes", A_PATH]);
    assert_eq!(nodes.out.lines().count(), 118, "{nodes:?}");
    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

/// The core pushes a save only after it has settled the file of the push before. So once the save is
/// told, version C is one that ids are followed from; had nobody settled the file, C would have been
/// passed over, and its id refused.
#[test]
fn an_id_read_after_typing_is_followed_over_the_next_edit() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let block = version_a_added(&watched);
    type_the_brackets(&watched, block.clone());
    let save = Request::SaveDocument {
        document: "main".to_string(),
    };
    answer_to(&watched, &save);
    read_until(&watched, "saved");

    let Answer::Typed { .. } = answer_to(&watched, &typed_at(&block, 0, "\n")) else {
        panic!("expected the edit to be made");
    };

    let read = repository.run(&["read", A_PATH, "106@f7dc094e.a425fcd3"]);
    assert_eq!(
        read.out, "fn now(&self) -> SystemTime {\n        self.time()\n    }\n",
        "{read:?}"
    );
    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

/// The core is busy settling a long file while version A is typed in and renamed, so it hears of both
/// at once. The file must be settled under its new path: an id read of what was typed is then still
/// followed after the next edit there. The block at the new path was made before, of a file since
/// deleted, as a block added after the rename would itself settle the file.
#[test]
fn a_file_typed_in_and_renamed_at_once_is_settled_under_its_new_path() {
    let repository = Repository::with_version_a();
    let folder = repository.folder.path();
    // Git ignores the long file, so its text is not in the history, which would take a slow machine too long.
    std::fs::write(folder.join(".gitignore"), "long.rs\n").unwrap();
    std::fs::write(folder.join("long.rs"), "fn f() {}\n".repeat(20_000)).unwrap();
    std::fs::write(folder.join("new.rs"), "fn old() {}\n").unwrap();
    let core = repository.serve();
    let watched = repository.watching_main();
    let long = file_added(&watched, "long.rs");
    let block = version_a_added(&watched);
    file_added(&watched, "new.rs");
    let delete = Request::DeleteFile {
        file: "new.rs".to_string(),
        node: whole_file(&watched, "new.rs"),
    };
    answer_to(&watched, &delete);

    let long = typed(&watched, &long, 0, "\n");
    let block = typed(&watched, &block, 1037, "(");
    typed(&watched, &block, 1038, ")");
    let rename = Request::RenameFile {
        file: A_PATH.to_string(),
        to: "new.rs".to_string(),
    };
    answer_to(&watched, &rename);
    // The second save is told only once the files changed before the first are settled.
    save_and_read_until_told(&watched, 2);
    typed(&watched, &long, 0, "\n");
    save_and_read_until_told(&watched, 1);

    typed(&watched, &block_now(&watched, "new.rs"), 0, "\n");
    let read = repository.run(&["read", "new.rs", "106@f7dc094e.a425fcd3"]);
    assert_eq!(
        read.out, "fn now(&self) -> SystemTime {\n        self.time()\n    }\n",
        "{read:?}"
    );
    repository.run(&["stop", "--discard"]);
    core.ended_well();
}

/// Saves the files of `main`, `files` of them unsaved, and reads until each save is told.
fn save_and_read_until_told(watched: &Watched, files: usize) {
    let save = Request::SaveDocument {
        document: "main".to_string(),
    };
    answer_to(watched, &save);
    (0..files).for_each(|_| read_until_a_save(watched));
}

/// Reads until the push of a save. What is told of the blocks meanwhile, as of the renamed file's, is
/// passed over.
fn read_until_a_save(watched: &Watched) {
    while !matches!(next(watched), Message::Push(Push::FileSaved { .. })) {}
}

/// The block of `file` in `main`, as it is now.
fn block_now(watched: &Watched, file: &str) -> WireBlock {
    let main = Request::DocumentText {
        document: "main".to_string(),
    };
    let Answer::Document(document) = answer_to(watched, &main) else {
        panic!("expected the document");
    };
    let mut blocks = document.blocks.into_iter();
    blocks.find(|block| block.file == file).unwrap()
}

#[test]
fn stop_ends_the_core_with_a_watcher_connected() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    version_a_added(&watched);

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");

    core.ended_well();
    let soon = Instant::now() + LONGEST_WAIT;
    assert_eq!(next_but_a_reading(&watched, soon), Err(LinkError::NoCore));
}

// The documents are kept

/// Adds `now` of version A to `main` at the command line, as block 1.
fn now_added(repository: &Repository) {
    let added = repository.run(&["add", A_PATH, NOW]);
    assert!(added.status.success(), "{added:?}");
}

#[test]
fn the_document_is_there_after_a_restart() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_added(&repository);
    let shown = repository.run(&["document"]);
    assert!(shown.out.contains("self.time"), "{shown:?}");
    repository.run(&["stop"]);
    first.ended_well();

    let second = repository.serve();

    assert_eq!(repository.run(&["document"]).out, shown.out);
    repository.run(&["stop"]);
    second.ended_well();
}

/// Another program writes the very text that the core holds unsaved. So the file is saved, which no event
/// says, and the hash of `now` as it was typed has to be written all the same. The text is written again
/// until the store is another, as macOS may never tell of a change.
#[test]
fn what_another_program_saves_as_it_was_typed_is_kept() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    now_added(&repository);
    let watched = repository.watching_main();
    let now = block_now(&watched, A_PATH);
    typed(&watched, &now, 51, "x");
    let as_typed = block_now(&watched, A_PATH).text;
    let held = VERSION_A.replacen(&now.text, &as_typed, 1);
    let folder = repository.folder.path();
    let store = folder.join(".git/sorcerer-ide/documents.json");
    let before = std::fs::read(&store).unwrap();

    let latest = Instant::now() + LONGEST_WAIT;
    while std::fs::read(&store).unwrap() == before {
        assert!(Instant::now() < latest, "the store is as it was");
        std::fs::write(folder.join("written_beside"), &held).unwrap();
        std::fs::rename(folder.join("written_beside"), repository.file()).unwrap();
        let soon = Instant::now() + Duration::from_millis(100);
        next_message(&watched, Some(soon)).unwrap();
    }

    let nodes = repository.run(&["nodes", A_PATH]);
    let id = id_of_the_line_ending(&nodes.out, "fn now(&self) -> SystemTime {");
    let hash = id.rsplit('.').next().unwrap();
    assert!(std::fs::read_to_string(&store).unwrap().contains(hash));
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();
}

/// A file taken away while no core runs, and put back while one does.
#[test]
fn a_block_whose_file_went_while_no_core_ran_is_still_in_the_document() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_added(&repository);
    let shown = repository.run(&["document"]);
    repository.run(&["stop"]);
    first.ended_well();
    std::fs::remove_file(repository.file()).unwrap();

    let second = repository.serve();
    let lost = repository.run(&["document"]);
    assert!(lost.out.contains(A_PATH), "{lost:?}");
    assert!(!lost.out.contains("self.time"), "{lost:?}");
    repository.run(&["stop"]);
    second.ended_well();
    std::fs::write(repository.file(), VERSION_A).unwrap();

    let third = repository.serve();
    assert_eq!(repository.run(&["document"]).out, shown.out);
    repository.run(&["stop"]);
    third.ended_well();
}

#[test]
fn a_second_serve_and_a_client_leave_the_store_alone() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    now_added(&repository);
    let store = repository
        .folder
        .path()
        .join(".git/sorcerer-ide/documents.json");
    // Bytes that no core can read: whoever reads them sets them aside, and whoever writes puts others.
    std::fs::write(&store, "not a store").unwrap();
    let state = || {
        let changed_at = std::fs::metadata(&store).unwrap().modified().unwrap();
        (std::fs::read(&store).unwrap(), changed_at)
    };
    let before = state();

    let second = repository.run(&["serve"]);
    assert_eq!(second.err, "a core is already serving this repository\n");
    assert!(repository.run(&["document"]).status.success());
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    drop(bridge);

    assert_eq!(state(), before);
    repository.run(&["stop"]);
    core.ended_well();
    assert_eq!(state(), before, "a core that stops writes nothing more");
}

#[test]
fn a_store_that_cannot_be_read_is_said_once() {
    let (said, folder, _repository) = said_beside_a_store_of("{\"format\":0,\"documents\":[]}");

    let set_aside = folder.join("documents.json.unreadable");
    assert_eq!(
        said,
        format!(
            "the kept documents could not be read and were set aside as {}: it has the format 0, and \
             this core reads the format 9. The documents start empty.\n",
            set_aside.display()
        )
    );
    assert!(set_aside.exists());
}

#[test]
fn a_store_of_a_newer_core_is_said_once_and_left_where_it_is() {
    let of_a_newer_core = "{\"format\":10,\"documents\":[]}";
    let (said, folder, _repository) = said_beside_a_store_of(of_a_newer_core);

    let store = folder.join("documents.json");
    assert_eq!(
        said,
        format!(
            "the kept documents in {} are of a newer core: they have the format 10, and this core reads \
             the format 9. They are left as they are. The documents start empty, and this core does not \
             keep them.\n",
            store.display()
        )
    );
    assert_eq!(std::fs::read_to_string(store).unwrap(), of_a_newer_core);
}

/// What a core says on standard error that starts beside a store of `text`, has a block added and is stopped.
/// The folder of the store comes with it, and the repository that has it.
fn said_beside_a_store_of(text: &str) -> (String, PathBuf, Repository) {
    let repository = Repository::with_version_a();
    let folder = std::fs::canonicalize(repository.folder.path()).unwrap();
    let folder = folder.join(".git/sorcerer-ide");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("documents.json"), text).unwrap();

    let core = repository.serve();
    now_added(&repository);
    repository.run(&["stop"]);
    (core.running.ended().err, folder, repository)
}

#[test]
fn a_store_that_cannot_be_written_is_said_once() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let store = repository
        .folder
        .path()
        .join(".git/sorcerer-ide/documents.json");
    // No file can be renamed over a folder with something in it.
    std::fs::create_dir_all(store.join("full")).unwrap();
    now_added(&repository);
    let removed = repository.run(&["remove", "1"]);
    assert!(removed.status.success(), "{removed:?}");
    repository.run(&["stop"]);

    let ended = core.running.ended();
    assert!(ended.status.success());
    let said = "the documents could not be kept: ";
    assert_eq!(ended.err.lines().count(), 1, "{ended:?}");
    assert!(ended.err.starts_with(said), "{ended:?}");
}

/// An agent puts the test in and saves, and the core is stopped at once.
#[test]
fn what_an_agent_changed_is_still_to_review_after_a_restart() {
    let repository = Repository::with_clock_a();
    let core = repository.serve();
    let watched = repository.watching_main();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    bridge.write("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
    let inserted =
        json!({"file": CLOCK_PATH, "after": "113@f5742195.5ba67b5e", "text": AGREE_TEST});
    bridge.call(1, "insert_node", inserted);
    // The document has no block of that file, and its window is told all the same.
    let told = next(&watched);
    let Message::Push(Push::ToReview { file, lines, .. }) = &told else {
        panic!("expected what is to review, got {told:?}");
    };
    assert_eq!((file.as_str(), lines.len()), (CLOCK_PATH, 1));
    bridge.call(2, "save_file", json!({"file": CLOCK_PATH}));
    let listed = repository.run(&["review"]).out;
    assert!(
        listed.starts_with("session 1 (claude-code 2.1.337)\n  tests/clock.rs  "),
        "{listed}"
    );
    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();
    let of_run_1 = kept_review(&repository);
    assert_eq!(of_run_1["run"], 1);
    assert_eq!(of_run_1["files"][0]["file"], CLOCK_PATH);

    let next = repository.serve();
    let listed_again = repository.run(&["review"]).out;
    repository.run(&["stop"]);
    next.ended_well();

    assert_eq!(
        listed_again,
        listed.replacen("session 1", "session 1 of an earlier run", 1)
    );
    let of_run_2 = kept_review(&repository);
    assert_eq!(of_run_2["run"], 2);
    assert_eq!(of_run_2["agents"], of_run_1["agents"]);
    assert_eq!(of_run_2["files"], of_run_1["files"]);
}

fn kept_review(repository: &Repository) -> Value {
    let folder = repository.folder.path().join(".git/sorcerer-ide");
    let bytes = std::fs::read(folder.join("review.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// The sockets of a core are in the runtime folder, so a program that has another one does not find it and
/// can start a second core.
#[test]
fn a_core_beside_another_says_that_it_does_not_keep_its_documents() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_added(&repository);
    let shown = repository.run(&["document"]);
    let runtime = repository.folder.path().join("y");
    std::fs::create_dir(&runtime).unwrap();
    std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
    let elsewhere = |arguments: &[&str]| {
        let mut command = repository.command(arguments);
        Running::start(command.env("XDG_RUNTIME_DIR", &runtime))
    };

    let second = elsewhere(&["serve"]);
    assert!(second.output.next_line().unwrap().starts_with("serving"));
    let added = elsewhere(&["add", A_PATH, NOW]).ended();
    assert!(added.status.success(), "{added:?}");
    elsewhere(&["stop"]).ended();

    assert_eq!(
        second.ended().err,
        "the documents are kept by another core that serves this repository, so this one does not keep \
         its own.\n\
         the changes to review are kept by another core that serves this repository, so this one does not \
         keep its own.\n"
    );
    repository.run(&["stop"]);
    first.ended_well();
    let third = repository.serve();
    assert_eq!(repository.run(&["document"]).out, shown.out);
    repository.run(&["stop"]);
    third.ended_well();
}

#[test]
fn a_git_file_that_leads_nowhere_is_said_once() {
    let repository = Repository::with_version_a();
    let dot_git = std::fs::canonicalize(repository.folder.path())
        .unwrap()
        .join(".git");
    std::fs::remove_dir_all(&dot_git).unwrap();
    std::fs::write(&dot_git, "gitdir: gone\n").unwrap();

    let core = repository.serve();
    now_added(&repository);
    repository.run(&["stop"]);

    let ended = core.running.ended();
    assert!(ended.status.success(), "{ended:?}");
    assert_eq!(
        ended.err,
        format!(
            "the documents are not kept: {git} leads to no Git folder: `gone` is not a folder.\n\
             the changes to review are not kept: {git} leads to no Git folder: `gone` is not a folder.\n",
            git = dot_git.display()
        )
    );
}

// The history is kept

/// Stands for another program that has the folder of the histories in use, until it is dropped.
struct HistoriesInUse {
    _locked: File,
}

impl HistoriesInUse {
    fn of(repository: &Repository) -> HistoriesInUse {
        let folder = repository.histories();
        std::fs::create_dir_all(&folder).unwrap();
        let lock = File::create(folder.join("lock")).unwrap();
        lock.try_lock().unwrap();
        HistoriesInUse { _locked: lock }
    }
}

/// The person has `text` stand in place of `now` in version A, and saves it.
fn now_saved_as(repository: &Repository, text: &str) {
    let functions = repository.run(&["nodes", A_PATH, "--kind", "function_item"]);
    let mut functions = functions.out.lines();
    let now = functions.find(|line| line.contains("fn now(")).unwrap();
    let id = now.split_whitespace().next().unwrap();
    let replaced = repository.run_with_input(&["replace", A_PATH, id], text);
    assert!(replaced.status.success(), "{replaced:?}");
    let saved = repository.run(&["save", A_PATH]);
    assert_eq!(saved.out, format!("saved {A_PATH}\n"));
}

fn versions_of_a(repository: &Repository) -> Vec<String> {
    KeptRecord::of(&repository.histories(), repository.folder.path()).versions(A_PATH)
}

fn version_of_a(who_and_how: &str, text: &str) -> String {
    format!("{A_PATH}: {who_and_how} {text:?}")
}

/// The save comes just before the end: the core records it after its reply to `stop`.
#[test]
fn a_save_is_in_the_record_after_the_core_ends() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    now_saved_as(&repository, NOW_COMMENTED);

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    core.ended_well();

    let expected = [
        version_of_a("nobody first seen", VERSION_A),
        version_of_a("Ann saved", &version_a_commented()),
    ];
    assert_eq!(versions_of_a(&repository), expected);
}

#[test]
fn an_agent_s_change_is_in_the_record_though_nobody_saved_it() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    bridge.call(1, "replace_node", comment_now());

    assert_eq!(repository.run(&["stop", "--discard"]).out, "stopped\n");
    closed_by_the_core(bridge);
    core.ended_well();

    let expected = [
        version_of_a("nobody first seen", VERSION_A),
        version_of_a("claude-code for Ann changed", &version_a_commented()),
    ];
    assert_eq!(versions_of_a(&repository), expected);
    let record = KeptRecord::of(&repository.histories(), repository.folder.path());
    let sessions = record.sessions(A_PATH);
    let is_hex = |name: &String| name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit());
    assert!(
        sessions.len() == 1 && sessions.iter().all(is_hex),
        "{sessions:?}"
    );
}

/// The core is killed while the save is still in line, as another program has the histories in use. The text is on the disk
/// and is found at the next start. Nobody knows any more who saved it.
#[test]
fn what_was_saved_just_before_a_kill_is_nobodys_after_the_next_start() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_added(&repository);
    now_saved_as(&repository, NOW_COMMENTED);
    repository.run(&["stop"]);
    first.ended_well();
    let in_use = HistoriesInUse::of(&repository);
    let killed = repository.serve();
    now_saved_as(&repository, "fn now() {}");
    killed.running.kill();
    drop(in_use);

    let next = repository.serve();
    repository.run(&["stop"]);
    next.ended_well();

    let expected = [
        version_of_a("nobody first seen", VERSION_A),
        version_of_a("Ann saved", &version_a_commented()),
        version_of_a("nobody on the disk", &repository.on_disk()),
    ];
    assert!(repository.on_disk().contains("fn now() {}"));
    assert_eq!(versions_of_a(&repository), expected);
}

/// It waits its 5 seconds, says what was lost and ends well.
#[test]
fn a_core_that_cannot_write_its_record_ends_all_the_same() {
    let repository = Repository::with_version_a();
    let _in_use = HistoriesInUse::of(&repository);
    let core = repository.serve();
    now_saved_as(&repository, NOW_COMMENTED);

    assert_eq!(repository.run(&["stop"]).out, "stopped\n");
    let stopped = Instant::now();
    let ended = core.running.ended();

    assert!(ended.status.success(), "{ended:?}");
    assert!(
        stopped.elapsed() < Duration::from_secs(15),
        "{:?}",
        stopped.elapsed()
    );
    assert!(
        ended.err.contains("the history of this project"),
        "{ended:?}"
    );
    assert_eq!(repository.on_disk(), version_a_commented());
}

/// Only the core that serves keeps a history, and only once there is something to keep.
#[test]
fn a_client_opens_no_record_and_neither_does_a_core_in_which_nothing_changed() {
    let repository = Repository::with_version_a();
    let core = repository.serve();
    let mut bridge = repository.tools();
    bridge.ask(&initialize());
    now_added(&repository);
    repository.run(&["read", A_PATH, NOW]);

    repository.run(&["stop"]);
    closed_by_the_core(bridge);
    core.ended_well();

    assert!(!repository.histories().exists());
}

/// Whoever set the variable did not want the person's own folder.
#[test]
fn a_folder_of_histories_that_is_none_is_said_and_nothing_is_kept() {
    let repository = Repository::with_version_a();
    let mut serve = repository.command(&["serve"]);
    let core = Core::started(serve.env("SORCERER_HISTORIES", "not/a/full/path"));
    now_saved_as(&repository, NOW_COMMENTED);

    repository.run(&["stop"]);

    assert_eq!(
        core.running.ended().err,
        "the history of this project is not kept: SORCERER_HISTORIES is set and is not the full path of a \
         folder. No edit is lost.\n"
    );
}

/// The first core has written all when it has ended, so the next one has two versions to tell.
#[test]
fn a_person_asks_for_the_versions_of_the_definition_on_a_line() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_added(&repository);
    now_saved_as(&repository, NOW_COMMENTED);
    repository.run(&["stop"]);
    first.ended_well();
    let next = repository.serve();
    let on_disk = repository.on_disk();
    let line = 1 + on_disk
        .lines()
        .position(|line| line.contains("fn now("))
        .unwrap();

    // On a busy machine the opening of the record can take over 100 ms, and then a person asks again.
    let mut tries = (0..50).map(|_| repository.run(&["history", &format!("{A_PATH}:{line}")]));
    let told = tries
        .find(|told| !told.out.contains("in use just now"))
        .unwrap();

    let rows: Vec<&str> = told.out.lines().collect();
    assert_eq!(rows.len(), 3, "{told:?}");
    assert!(rows[0].ends_with(&format!("now of {A_PATH}")), "{rows:?}");
    assert!(
        rows[1].contains("Ann") && rows[1].contains("saved"),
        "{rows:?}"
    );
    assert!(rows[1].contains("+1 -0"), "{rows:?}");
    assert!(rows[2].contains("there when the history began"), "{rows:?}");
    repository.run(&["stop"]);
    next.ended_well();
}

/// To open the record would wait 5 seconds for the other program, and neither the person nor the end of the core does. The
/// second core holds no file, so nothing of its own waits to be recorded.
#[test]
fn a_question_while_another_program_has_the_histories_holds_up_nobody() {
    let repository = Repository::with_version_a();
    let first = repository.serve();
    now_saved_as(&repository, NOW_COMMENTED);
    repository.run(&["stop"]);
    first.ended_well();
    let next = repository.serve();
    let _in_use = HistoriesInUse::of(&repository);
    let begun = Instant::now();

    let told = repository.run(&["history", &format!("{A_PATH}:1")]);
    repository.run(&["stop"]);
    next.ended_well();

    assert!(
        begun.elapsed() < Duration::from_secs(4),
        "{:?}",
        begun.elapsed()
    );
    assert!(
        told.out
            .contains("it is in use just now. Ask again in a moment"),
        "{told:?}"
    );
}
