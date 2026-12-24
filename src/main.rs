//! The Sorcerer IDE program, and its composition root.
//!
//! This is the one place that builds the real adapters and hands them to the features that need
//! them. It reads the command line, finds the repository, and then either serves it (`serve`) or
//! sends one request to the core that serves it and prints the reply. Typed in a repository's
//! folder, `sorcerer-ide read src/a.rs 106@5613ed51.76887934` prints that node's text.
//!
//! The program ends with 0 when all went well, 1 when the core refused the request or could not
//! be reached, and 2 when the command line or the folder is wrong.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::cli::queries::reply_text::{ReplyText, link_error_text, reply_text};
use sorcerer_ide::cli::queries::request_of_arguments::{
    Invocation, Standing, new_text_of_standard_input, request_of_arguments,
};
use sorcerer_ide::platform::adapters::unix_core_sockets::UnixCoreSockets;
use sorcerer_ide::protocol::commands::{listen::listen, send::send, serve::serve};
use sorcerer_ide::protocol::main::Protocol;
use sorcerer_ide::protocol::messages::{LinkError, Request};
use sorcerer_ide::workspace::main::{Workspace, repository_root};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match standing_here() {
        Some(standing) => run(&arguments, &standing),
        None => {
            report("not inside a Git repository");
            ExitCode::from(2)
        }
    }
}

/// Where the person stands: the current folder and the root of the repository holding it, both
/// absolute and canonical, so the socket and the paths agree whichever way the folder was named.
fn standing_here() -> Option<Standing> {
    let here = std::fs::canonicalize(std::env::current_dir().ok()?).ok()?;
    let root = repository_root(&here)?;
    Some(Standing { root, here })
}

fn run(arguments: &[String], standing: &Standing) -> ExitCode {
    match request_of_arguments(arguments, standing) {
        Ok(Invocation::Serve { folder }) => serve_repository(folder.as_deref(), standing),
        Ok(Invocation::Send {
            request,
            stdin_needed,
        }) => send_request(request, stdin_needed, &standing.root),
        Ok(Invocation::Help(text)) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(usage) => {
            report(usage.trim_end());
            ExitCode::from(2)
        }
    }
}

fn serve_repository(folder: Option<&Path>, standing: &Standing) -> ExitCode {
    let Some(root) = root_to_serve(folder, standing) else {
        report("not inside a Git repository");
        return ExitCode::from(2);
    };
    match listen_and_serve(&protocol_of(&root)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&link_error_text(&error));
            ExitCode::from(1)
        }
    }
}

/// Serves until a client stops the core. "Serving" is printed once the socket is bound, so a
/// client started on seeing that line finds the core; a core that cannot serve prints no such line.
fn listen_and_serve(protocol: &Protocol) -> Result<(), LinkError> {
    let listening = listen(protocol)?;
    println!("serving this repository; stop with `sorcerer-ide stop`");
    serve(protocol, listening)
}

/// The protocol feature for the repository at `root`, with the one `Agents` of this run. A client
/// uses only its link, so the workspace and the agents are then the ones that `serve` would
/// build, and unused.
fn protocol_of(root: &Path) -> Protocol {
    Protocol::real(
        Arc::new(Workspace::real(root.to_path_buf())),
        Arc::new(Agents::real()),
        Arc::new(UnixCoreSockets::for_root(root)),
    )
}

/// The root of the repository to serve: the one holding `folder` as typed from here, or the one
/// the person stands in when no folder is given.
fn root_to_serve(folder: Option<&Path>, standing: &Standing) -> Option<PathBuf> {
    match folder {
        None => Some(standing.root.clone()),
        Some(folder) => {
            let named = std::fs::canonicalize(standing.here.join(folder)).ok()?;
            repository_root(&named)
        }
    }
}

fn send_request(request: Request, stdin_needed: bool, root: &Path) -> ExitCode {
    let request = match with_new_text(request, stdin_needed) {
        Ok(request) => request,
        Err(message) => {
            report(&message);
            return ExitCode::from(1);
        }
    };
    match send(&protocol_of(root), &request) {
        Ok(reply) => print_reply(&reply_text(&reply)),
        Err(error) => {
            report(&link_error_text(&error));
            ExitCode::from(1)
        }
    }
}

/// The request with its `text` read from standard input, when it needs one.
fn with_new_text(request: Request, stdin_needed: bool) -> Result<Request, String> {
    if !stdin_needed {
        return Ok(request);
    }
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|error| format!("cannot read the new text from standard input: {error}"))?;
    let text = new_text_of_standard_input(&input);
    Ok(match request {
        Request::ReplaceNode { file, node, .. } => Request::ReplaceNode { file, node, text },
        other => other,
    })
}

fn print_reply(shown: &ReplyText) -> ExitCode {
    if shown.success {
        println!("{}", shown.text);
        ExitCode::SUCCESS
    } else {
        report(&shown.text);
        ExitCode::from(1)
    }
}

fn report(text: &str) {
    eprintln!("{text}");
}
