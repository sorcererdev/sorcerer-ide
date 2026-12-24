//! The built program, run as a person runs it: `serve` in one process, the other commands in
//! more, over a real socket, on a real disk in a temporary folder. This is the session of §2 of
//! the thin-path design. It needs no sleeping and no second try: a core that has printed that it
//! is serving answers the next command.
#![cfg(unix)]

mod support;

use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};

use support::{A_PATH, NOW_COMMENTED, VERSION_A};
use tempfile::TempDir;

/// A repository in a temporary folder, with version A in it, and a socket folder of its own so
/// that no other test or program shares the socket.
struct Repository {
    folder: TempDir,
}

impl Repository {
    fn with_version_a() -> Repository {
        let folder = TempDir::new().unwrap();
        std::fs::create_dir(folder.path().join(".git")).unwrap();
        let file = folder.path().join(A_PATH);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, VERSION_A).unwrap();
        let runtime = folder.path().join("x");
        std::fs::create_dir(&runtime).unwrap();
        std::fs::set_permissions(&runtime, std::fs::Permissions::from_mode(0o700)).unwrap();
        Repository { folder }
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sorcerer-ide"));
        command
            .args(arguments)
            .current_dir(self.folder.path())
            .env("XDG_RUNTIME_DIR", self.folder.path().join("x"));
        command
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    fn run_with_input(&self, arguments: &[&str], input: &str) -> Output {
        use std::io::Write;
        let mut child = self
            .command(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    /// A core serving this repository, once it has printed its first line.
    fn serve(&self) -> Core {
        let mut process = self
            .command(&["serve"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(process.stdout.take().unwrap());
        let mut first_line = String::new();
        output.read_line(&mut first_line).unwrap();
        Core {
            process,
            first_line,
            output,
        }
    }

    fn file(&self) -> PathBuf {
        self.folder.path().join(A_PATH)
    }
}

/// A `serve` running in its own process. A test that fails before `stop` ends it all the same.
struct Core {
    process: Child,
    first_line: String,
    output: BufReader<ChildStdout>,
}

impl Core {
    /// Waits for the core to end: how it ended, and all it printed on standard output.
    fn ended(mut self) -> (ExitStatus, String) {
        let mut printed = self.first_line.clone();
        self.output.read_to_string(&mut printed).unwrap();
        (self.process.wait().unwrap(), printed)
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // Ended already is what a passing test leaves: there is nothing to do then.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn out(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn err(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

const NOW: &str = "106@5613ed51.76887934";

#[test]
fn the_session_of_section_2() {
    let repository = Repository::with_version_a();
    let core = repository.serve();

    let nodes = repository.run(&["nodes", A_PATH, "--kind", "function_item"]);
    assert!(nodes.status.success());
    assert_eq!(
        out(&nodes),
        " 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {\n\
         106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {\n"
    );

    let read = repository.run(&["read", A_PATH, NOW]);
    assert_eq!(
        out(&read),
        "fn now(&self) -> SystemTime {\n        self.time\n    }\n"
    );

    let new_text = format!("{NOW_COMMENTED}\n");
    let replaced = repository.run_with_input(&["replace", A_PATH, NOW], &new_text);
    assert!(replaced.status.success());
    assert!(
        out(&replaced).starts_with("changed, not saved. The node is now 106@"),
        "{}",
        out(&replaced)
    );

    let again = repository.run_with_input(&["replace", A_PATH, NOW], &new_text);
    assert_eq!(again.status.code(), Some(1));
    assert!(err(&again).contains("the node changed since you read it"));

    assert_eq!(
        std::fs::read_to_string(repository.file()).unwrap(),
        VERSION_A
    );
    let saved = repository.run(&["save", A_PATH]);
    assert_eq!(out(&saved), format!("saved {A_PATH}\n"));
    let on_disk = std::fs::read_to_string(repository.file()).unwrap();
    assert_eq!(
        on_disk,
        VERSION_A.replacen(&VERSION_A[990..1043], NOW_COMMENTED, 1)
    );

    let stopped = repository.run(&["stop"]);
    assert_eq!(out(&stopped), "stopped\n");
    let (ended, printed) = core.ended();
    assert!(ended.success());
    assert!(printed.starts_with("serving this repository; stop with `sorcerer-ide stop`"));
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
    assert!(status.status.success(), "{}", err(&status));

    let second = repository.run(&["serve"]);
    assert_eq!(second.status.code(), Some(1));
    assert_eq!(out(&second), "");
    assert_eq!(err(&second), "a core is already serving this repository\n");

    assert!(repository.run(&["stop"]).status.success());
    assert!(core.ended().0.success());
}

#[test]
fn outside_a_repository_it_says_so_and_ends_with_2() {
    let folder = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sorcerer-ide"))
        .arg("status")
        .current_dir(folder.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(err(&output).contains("not inside a Git repository"));
}

#[test]
fn a_mistake_in_the_arguments_ends_with_2() {
    let repository = Repository::with_version_a();
    let output = repository.run(&["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(!err(&output).is_empty());
}

#[test]
fn with_no_core_running_it_says_how_to_start_one() {
    let repository = Repository::with_version_a();
    let output = repository.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(err(&output).contains("sorcerer-ide serve"));
}
