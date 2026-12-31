//! The `cli` query that turns the command line into a request: each line of the spec's §5.7, the
//! paths typed from a subfolder, and the text read from standard input.

use std::path::PathBuf;

use sorcerer_ide::agents::Ticket;
use sorcerer_ide::cli::queries::request_of_arguments::{
    Invocation, Standing, help_text, new_text_of_standard_input, request_of_arguments,
    request_with_input,
};
use sorcerer_ide::protocol::messages::{Request, WireBeside, WireNode, WirePlace};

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
    let text_for = |arguments: &[&str]| {
        let words: Vec<String> = arguments.iter().map(|word| word.to_string()).collect();
        help_text(&words)
    };
    assert!(text_for(&["--help"]).unwrap().contains("nodes"));
    assert!(text_for(&["read", "--help"]).unwrap().contains("read"));
    assert!(
        text_for(&["--version"])
            .unwrap()
            .starts_with("sorcerer-ide ")
    );

    assert_eq!(text_for(&["status"]), None);
    assert_eq!(text_for(&["frobnicate"]), None);
    assert_eq!(text_for(&[]), None);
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
    let ticket = None;
    assert_eq!(invoke(&["tools"], "/r"), Ok(Invocation::Tools { ticket }));
    assert!(invoke(&["tools", "nodes"], "/r").is_err());
}

#[test]
fn tools_with_the_ticket_of_a_task() {
    let digits = "9f0c4e00000000000000000000000001";
    let ticket = Ticket::read(digits);
    assert_eq!(
        invoke(&["tools", "--task", digits], "/r"),
        Ok(Invocation::Tools { ticket })
    );
    assert!(invoke(&["tools", "--task"], "/r").is_err());
    let almost = &digits[1..];
    let refused = invoke(&["tools", "--task", almost], "/r").unwrap_err();
    assert!(!refused.contains(almost), "{refused}");
}

fn needs_input(request: Request) -> Invocation {
    Invocation::Send {
        request,
        stdin_needed: true,
    }
}

#[test]
fn insert_after_a_node() {
    assert_eq!(
        invoke(
            &["insert", "src/a.rs", "--after", "106@5613ed51.76887934"],
            "/r"
        ),
        Ok(needs_input(Request::InsertNode {
            file: "src/a.rs".to_string(),
            beside: WireBeside::After(node_106()),
            text: String::new(),
        }))
    );
}

#[test]
fn insert_before_a_node() {
    assert_eq!(
        invoke(
            &["insert", "src/a.rs", "--before", "106@5613ed51.76887934"],
            "/r"
        ),
        Ok(needs_input(Request::InsertNode {
            file: "src/a.rs".to_string(),
            beside: WireBeside::Before(node_106()),
            text: String::new(),
        }))
    );
}

#[test]
fn insert_needs_one_place() {
    let node = "106@5613ed51.76887934";

    assert!(invoke(&["insert", "src/a.rs"], "/r").is_err());
    assert!(
        invoke(
            &["insert", "src/a.rs", "--before", node, "--after", node],
            "/r"
        )
        .is_err()
    );
}

#[test]
fn create_a_file() {
    assert_eq!(
        invoke(&["create", "new.rs"], "/r/src"),
        Ok(needs_input(Request::CreateFile {
            file: "src/new.rs".to_string(),
            text: String::new(),
        }))
    );
}

#[test]
fn each_request_takes_its_input() {
    let replace = Request::ReplaceNode {
        file: "src/a.rs".to_string(),
        node: node_106(),
        text: String::new(),
    };
    let insert = Request::InsertNode {
        file: "src/a.rs".to_string(),
        beside: WireBeside::After(node_106()),
        text: String::new(),
    };
    let create = Request::CreateFile {
        file: "src/a.rs".to_string(),
        text: String::new(),
    };

    let texts: Vec<String> = [replace, insert, create]
        .into_iter()
        .map(|request| match request_with_input(request, "x\n") {
            Request::ReplaceNode { text, .. }
            | Request::InsertNode { text, .. }
            | Request::CreateFile { text, .. } => text,
            other => panic!("{other:?}"),
        })
        .collect();

    assert_eq!(texts, ["x", "x\n", "x\n"]);
    assert_eq!(
        request_with_input(Request::UnsavedFiles, "x"),
        Request::UnsavedFiles
    );
}

#[test]
fn delete_a_node() {
    assert_eq!(
        invoke(&["delete", "a.rs", "106@5613ed51.76887934"], "/r/src"),
        Ok(sends(Request::DeleteNode {
            file: "src/a.rs".to_string(),
            node: node_106(),
        }))
    );
}

#[test]
fn delete_a_file() {
    assert_eq!(
        invoke(&["delete-file", "a.rs", "0@5613ed51.76887934"], "/r/src"),
        Ok(sends(Request::DeleteFile {
            file: "src/a.rs".to_string(),
            node: WireNode {
                position: 0,
                ..node_106()
            },
        }))
    );
}

#[test]
fn rename_a_file() {
    assert_eq!(
        invoke(&["rename", "a.rs", "../b.rs"], "/r/src"),
        Ok(sends(Request::RenameFile {
            file: "src/a.rs".to_string(),
            to: "b.rs".to_string(),
        }))
    );
}

#[test]
fn a_missing_argument_of_delete_delete_file_or_rename_is_a_usage_error() {
    for arguments in [
        &["delete"][..],
        &["delete", "a.rs"],
        &["delete-file"],
        &["delete-file", "a.rs"],
        &["rename"],
        &["rename", "a.rs"],
    ] {
        assert!(invoke(arguments, "/r").is_err(), "{arguments:?}");
    }
}

fn file_node_of_version_a() -> WireNode {
    WireNode {
        position: 0,
        version: "5613ed51".to_string(),
        hash: "0123abcd".to_string(),
    }
}

#[test]
fn document_asks_for_main_by_default() {
    assert_eq!(
        invoke(&["document"], "/r"),
        Ok(sends(Request::DocumentText {
            document: "main".to_string()
        }))
    );
}

#[test]
fn document_names_the_one_asked_for() {
    assert_eq!(
        invoke(&["document", "notes"], "/r"),
        Ok(sends(Request::DocumentText {
            document: "notes".to_string()
        }))
    );
}

#[test]
fn review_asks_for_what_is_to_review() {
    assert_eq!(invoke(&["review"], "/r"), Ok(sends(Request::ToReview)));
}

#[test]
fn history_asks_for_the_versions_at_a_line() {
    let asked = Request::HistoryOfLine {
        file: "src/a.rs".to_string(),
        line: 36,
        most: 100,
    };
    assert_eq!(invoke(&["history", "a.rs:36"], "/r/src"), Ok(sends(asked)));
}

#[test]
fn a_place_without_a_line_is_no_place() {
    for place in ["a.rs", "a.rs:", "a.rs:0", "a.rs:x", ":3"] {
        let refused = invoke(&["history", place], "/r").unwrap_err();
        assert!(refused.contains("<file>:<line>"), "{place}: {refused}");
    }
}

/// To accept and to reject are for the window: the command line only lists.
#[test]
fn there_is_no_command_to_accept_or_to_reject() {
    assert!(invoke(&["accept"], "/r").is_err());
    assert!(invoke(&["reject"], "/r").is_err());
    assert!(invoke(&["review", "accept"], "/r").is_err());
}

#[test]
fn add_puts_a_node_at_the_top_of_main() {
    assert_eq!(
        invoke(
            &[
                "add",
                "src/platform/adapters/fixed_clock.rs",
                "0@5613ed51.0123abcd"
            ],
            "/r"
        ),
        Ok(sends(Request::AddBlock {
            document: "main".to_string(),
            file: "src/platform/adapters/fixed_clock.rs".to_string(),
            node: Some(file_node_of_version_a()),
            at: None,
            place: WirePlace::Top,
        }))
    );
}

#[test]
fn add_carries_bottom_and_the_document() {
    assert_eq!(
        invoke(
            &[
                "add",
                "a.rs",
                "0@5613ed51.0123abcd",
                "--bottom",
                "--document",
                "notes"
            ],
            "/r/src"
        ),
        Ok(sends(Request::AddBlock {
            document: "notes".to_string(),
            file: "src/a.rs".to_string(),
            node: Some(file_node_of_version_a()),
            at: None,
            place: WirePlace::Bottom,
        }))
    );
}

#[test]
fn add_without_a_node_is_a_usage_error() {
    assert!(invoke(&["add", "a.rs"], "/r").is_err());
}

#[test]
fn remove_takes_a_block_of_main_or_of_the_document_named() {
    let removes = |document: &str| {
        Ok(sends(Request::RemoveBlock {
            document: document.to_string(),
            block: 2,
        }))
    };

    assert_eq!(invoke(&["remove", "2"], "/r"), removes("main"));
    assert_eq!(
        invoke(&["remove", "2", "--document", "notes"], "/r"),
        removes("notes")
    );
}

#[test]
fn remove_without_a_block_number_is_a_usage_error() {
    assert!(invoke(&["remove"], "/r").is_err());
    assert!(invoke(&["remove", "two"], "/r").is_err());
}
