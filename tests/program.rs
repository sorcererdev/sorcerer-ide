//! The built program, run as a person runs it: `serve` in one process, the other commands in
//! more, over a real socket, on a real disk in a temporary folder. This is the session of §2 of
//! the thin-path design. It needs no sleeping: a command that finds no core is run again.
#![cfg(unix)]

mod support;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};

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

    fn serve(&self) -> Child {
        self.command(&["serve"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Runs `status` until the core answers. The core may not be listening yet, so "no core is
    /// running" is tried again, up to 100,000 times, and a core that ended is a failure.
    fn wait_until_serving(&self, core: &mut Child) {
        for _ in 0..100_000 {
            if self.run(&["status"]).status.success() {
                return;
            }
            assert!(core.try_wait().unwrap().is_none(), "the core ended early");
            std::thread::yield_now();
        }
        panic!("the core never answered");
    }

    fn file(&self) -> PathBuf {
        self.folder.path().join(A_PATH)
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
    let mut core = repository.serve();
    repository.wait_until_serving(&mut core);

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
    let core_output = core.wait_with_output().unwrap();
    assert!(core_output.status.success());
    assert!(
        out(&core_output).starts_with("serving this repository; stop with `sorcerer-ide stop`")
    );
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
