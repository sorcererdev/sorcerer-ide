//! The one place that starts the built program, for the tests and the benchmarks.
//!
//! A core that serves keeps the history of its repository for good, in the folder of the person who runs it. A test's core
//! must never write there: so whoever starts the program gives a folder for the histories, and there is no other way.
//! `tests/program_starts.rs` fails when a file starts the program past this one.

use std::path::Path;
use std::process::Command;

/// The person whose commits the program would make here, whatever the configuration of Git on this machine says.
pub const PERSON_OF_THE_PROGRAM: (&str, &str) = ("Ann", "ann@example.com");

const THE_PROGRAM: &str = env!("CARGO_BIN_EXE_sorcerer-ide");

/// The program, which keeps its histories in `histories`: the full path of a temporary folder, outside the repository that
/// it serves, as it watches that one.
pub fn the_program(histories: &Path) -> Command {
    with_histories(Command::new(THE_PROGRAM), histories)
}

/// A shell that runs `script`, in which `"$0"` is the program, with the same histories.
#[allow(dead_code, reason = "only the tests of a bridge start one")]
pub fn a_shell_over_the_program(script: &str, histories: &Path) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", script, THE_PROGRAM]);
    with_histories(shell, histories)
}

fn with_histories(mut command: Command, histories: &Path) -> Command {
    assert!(histories.is_absolute(), "{}", histories.display());
    let (name, email) = PERSON_OF_THE_PROGRAM;
    command
        .env("SORCERER_HISTORIES", histories)
        .env("GIT_AUTHOR_NAME", name)
        .env("GIT_AUTHOR_EMAIL", email);
    command
}
