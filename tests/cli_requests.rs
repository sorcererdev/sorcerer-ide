//! The `cli` query that turns the command line into a request: each line of the spec's §5.7, the
//! paths typed from a subfolder, and the text read from standard input.

use std::path::PathBuf;

use sorcerer_ide::cli::queries::request_of_arguments::{
    Invocation, Standing, new_text_of_standard_input, request_of_arguments,
};
use sorcerer_ide::protocol::messages::{Request, WireNode};

fn standing_at(here: &str) -> Standing {
    Standing {
        root: PathBuf::from("/r"),
        here: PathBuf::from(here),
    }
}

fn invoke(arguments: &[&str], here: &str) -> Result<Invocation, String> {
    let words: Vec<String> = arguments.iter().map(|word| word.to_string()).collect();
    request_of_arguments(&words, &standing_at(here))
}

fn sends(request: Request) -> Invocation {
    Invocation::Send {
        request,
        stdin_needed: false,
    }
}

fn node_106() -> WireNode {
    WireNode {
        position: 106,
        version: "5613ed51".to_string(),
        hash: "76887934".to_string(),
    }
}

#[test]
fn serve_without_a_folder() {
    assert_eq!(
        invoke(&["serve"], "/r"),
        Ok(Invocation::Serve { folder: None })
    );
}

#[test]
fn serve_with_a_folder() {
    assert_eq!(
        invoke(&["serve", "/elsewhere"], "/r"),
        Ok(Invocation::Serve {
            folder: Some(PathBuf::from("/elsewhere"))
        })
    );
}

#[test]
fn stop_keeps_unsaved_edits_by_default() {
    assert_eq!(
        invoke(&["stop"], "/r"),
        Ok(sends(Request::Stop { discard: false }))
    );
}

#[test]
fn stop_with_discard() {
    assert_eq!(
        invoke(&["stop", "--discard"], "/r"),
        Ok(sends(Request::Stop { discard: true }))
    );
}

#[test]
fn status_asks_for_the_unsaved_files() {
    assert_eq!(invoke(&["status"], "/r"), Ok(sends(Request::UnsavedFiles)));
}

#[test]
fn nodes_of_a_file() {
    assert_eq!(
        invoke(&["nodes", "src/a.rs"], "/r"),
        Ok(sends(Request::Nodes {
            file: "src/a.rs".to_string(),
            kind: None,
            lines: None
        }))
    );
}

#[test]
fn nodes_of_a_kind_within_lines() {
    assert_eq!(
        invoke(
            &[
                "nodes",
                "src/a.rs",
                "--kind",
                "function_item",
                "--lines",
                "30-40"
            ],
            "/r"
        ),
        Ok(sends(Request::Nodes {
            file: "src/a.rs".to_string(),
            kind: Some("function_item".to_string()),
            lines: Some((30, 40))
        }))
    );
}

#[test]
fn bad_lines_are_a_usage_error() {
    assert!(invoke(&["nodes", "src/a.rs", "--lines", "30"], "/r").is_err());
}

#[test]
fn read_a_node() {
    assert_eq!(
        invoke(&["read", "src/a.rs", "106@5613ed51.76887934"], "/r"),
        Ok(sends(Request::ReadNode {
            file: "src/a.rs".to_string(),
            node: node_106()
        }))
    );
}

#[test]
fn replace_needs_standard_input() {
    assert_eq!(
        invoke(&["replace", "src/a.rs", "106@5613ed51.76887934"], "/r"),
        Ok(Invocation::Send {
            request: Request::ReplaceNode {
                file: "src/a.rs".to_string(),
                node: node_106(),
                text: String::new()
            },
            stdin_needed: true
        })
    );
}

#[test]
fn save_one_file() {
    assert_eq!(
        invoke(&["save", "src/a.rs"], "/r"),
        Ok(sends(Request::SaveFile {
            file: Some("src/a.rs".to_string())
        }))
    );
}

#[test]
fn save_every_unsaved_file() {
    assert_eq!(
        invoke(&["save"], "/r"),
        Ok(sends(Request::SaveFile { file: None }))
    );
}

#[test]
fn discard_a_file() {
    assert_eq!(
        invoke(&["discard", "src/a.rs"], "/r"),
        Ok(sends(Request::DiscardEdits {
            file: "src/a.rs".to_string()
        }))
    );
}

#[test]
fn a_file_from_a_subfolder() {
    let invocation = invoke(
        &["read", "../kernel/text.rs", "106@5613ed51.76887934"],
        "/r/src/platform",
    );

    assert_eq!(
        invocation,
        Ok(sends(Request::ReadNode {
            file: "src/kernel/text.rs".to_string(),
            node: node_106()
        }))
    );
}

#[test]
fn a_file_above_the_root_keeps_its_climb() {
    assert_eq!(
        invoke(&["nodes", "../../x"], "/r/src"),
        Ok(sends(Request::Nodes {
            file: "../x".to_string(),
            kind: None,
            lines: None
        }))
    );
}

#[test]
fn an_absolute_file_inside_the_root() {
    assert_eq!(
        invoke(&["save", "/r/src/a.rs"], "/r/src/platform"),
        Ok(sends(Request::SaveFile {
            file: Some("src/a.rs".to_string())
        }))
    );
}

#[test]
fn a_dot_in_the_path_is_dropped() {
    assert_eq!(
        invoke(&["discard", "./a.rs"], "/r/src"),
        Ok(sends(Request::DiscardEdits {
            file: "src/a.rs".to_string()
        }))
    );
}

#[test]
fn a_bad_node_is_a_usage_error() {
    assert!(invoke(&["read", "src/a.rs", "106-5613"], "/r").is_err());
}

#[test]
fn help_is_help() {
    match invoke(&["--help"], "/r") {
        Ok(Invocation::Help(text)) => assert!(text.contains("nodes")),
        other => panic!("expected help, got {other:?}"),
    }
}

#[test]
fn an_unknown_command_is_a_usage_error() {
    assert!(invoke(&["frobnicate"], "/r").is_err());
}

#[test]
fn a_final_newline_is_dropped_from_the_new_text() {
    assert_eq!(new_text_of_standard_input("x\n"), "x");
    assert_eq!(new_text_of_standard_input("x\n\n"), "x\n");
    assert_eq!(new_text_of_standard_input("x"), "x");
}

#[test]
fn a_final_crlf_is_dropped_from_the_new_text() {
    assert_eq!(new_text_of_standard_input("x\r\n"), "x");
}

#[test]
fn sessions_asks_for_the_sessions() {
    assert_eq!(invoke(&["sessions"], "/r"), Ok(sends(Request::Sessions)));
}

#[test]
fn tools_is_not_a_request() {
    assert_eq!(invoke(&["tools"], "/r"), Ok(Invocation::Tools));
    assert!(invoke(&["tools", "nodes"], "/r").is_err());
}
