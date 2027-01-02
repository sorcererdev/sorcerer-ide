//! The `cli` query that turns a reply into text: `nodes` as in the spec's §2, and each answer and
//! refusal in plain words.

mod support;

use sorcerer_ide::cli::queries::reply_text::{
    bridge_error_text, core_closed_text, link_error_text, reply_text,
};
use sorcerer_ide::protocol::messages::{
    Answer, LinkError, Reply, WireAgent, WireBlock, WireBrought, WireByteInFile, WireDefinition,
    WireDefinitionInside, WireDocument, WireEntry, WireEvent, WireFileInside, WireFolder,
    WireFound, WireFoundLine, WireHunk, WireMade, WireNode, WireNodeLine, WireNodeNow,
    WirePlaceShown, WireRefusal, WireReviewGroup, WireReviewRow, WireRowIs, WireSavedFile,
    WireSession, WireUnsaved,
};
use sorcerer_ide::tool_server::ToolsLinkError;
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide::workspace::main::Workspace;
use support::lines_of_nodes::{NodesRequest, nodes};
use support::{A_PATH, VERSION_A};

const VERSION_C: &str = "76b554dcaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_107: &str = "89d5d34abbbbbbbbbbbbbbbbbbbbbbbb";

fn node_107() -> WireNode {
    WireNode {
        position: 107,
        version: VERSION_C.to_string(),
        hash: HASH_107.to_string(),
    }
}

fn refusal(reason: &str, text: &str) -> WireRefusal {
    WireRefusal {
        reason: reason.to_string(),
        text: text.to_string(),
        now: None,
        files: vec![],
    }
}

fn event(what: &str, file: &str) -> WireEvent {
    WireEvent {
        what: what.to_string(),
        file: file.to_string(),
        old: None,
        new: Some("0".repeat(32)),
        to: None,
        author: None,
    }
}

/// The two `function_item` lines of version A, as the workspace gives them.
fn function_items_of_version_a() -> Vec<WireNodeLine> {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let request = NodesRequest {
        file: FilePath::new(A_PATH).unwrap(),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    nodes(&workspace, &request)
        .unwrap()
        .into_iter()
        .map(|line| WireNodeLine {
            node: WireNode {
                position: line.id.position,
                version: line.id.version.to_string(),
                hash: line.id.hash.to_string(),
            },
            kind: line.kind,
            lines: line.lines,
            first_line: line.first_line,
        })
        .collect()
}

#[test]
fn nodes_text_as_in_section_2() {
    let reply = Reply::Ok(Answer::Nodes(function_items_of_version_a()));

    let shown = reply_text(&reply);

    assert_eq!(
        shown.text,
        " 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {\n\
         106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {"
    );
    assert!(shown.success);
}

#[test]
fn read_text_is_the_node_text() {
    let reply = Reply::Ok(Answer::NodeText(WireNodeNow {
        node: node_107(),
        text: "fn now() {}".to_string(),
        lines: (1, 1),
    }));

    assert_eq!(reply_text(&reply).text, "fn now() {}");
}

#[test]
fn replaced_text() {
    let reply = Reply::Ok(Answer::Replaced {
        node: Some(WireNodeNow {
            node: node_107(),
            text: "x".to_string(),
            lines: (1, 1),
        }),
        events: vec![],
    });

    let shown = reply_text(&reply);

    assert_eq!(
        shown.text,
        "changed, not saved. The node is now 107@76b554dc.89d5d34a"
    );
    assert!(shown.success);
}

#[test]
fn gone_text() {
    let reply = Reply::Ok(Answer::Replaced {
        node: None,
        events: vec![],
    });

    assert_eq!(
        reply_text(&reply).text,
        "changed, not saved. The node is gone: the new text is not one node of the same kind."
    );
}

#[test]
fn save_names_each_file() {
    let reply = Reply::Ok(Answer::Saved {
        events: vec![event("file_saved", "a.rs"), event("file_saved", "b.rs")],
    });

    assert_eq!(reply_text(&reply).text, "saved a.rs\nsaved b.rs");
}

#[test]
fn save_with_nothing_unsaved() {
    let reply = Reply::Ok(Answer::Saved { events: vec![] });

    assert_eq!(reply_text(&reply).text, "nothing to save");
}

#[test]
fn discard_names_the_file() {
    let reply = Reply::Ok(Answer::Discarded {
        events: vec![event("file_changed", "a.rs")],
    });

    assert_eq!(reply_text(&reply).text, "discarded the edits to a.rs");
}

#[test]
fn discard_of_a_new_file_says_it_was_never_saved() {
    let mut deleted = event("file_deleted", "src/new.rs");
    deleted.old = deleted.new.take();
    let reply = Reply::Ok(Answer::Discarded {
        events: vec![deleted],
    });

    assert_eq!(
        reply_text(&reply).text,
        "discarded src/new.rs, which was never saved"
    );
}

#[test]
fn status_with_nothing_unsaved() {
    let reply = Reply::Ok(Answer::Unsaved(vec![]));

    assert_eq!(reply_text(&reply).text, "nothing unsaved");
}

#[test]
fn status_lists_each_file() {
    let reply = Reply::Ok(Answer::Unsaved(vec![
        WireUnsaved {
            file: "a.rs".to_string(),
            disk_moved: false,
        },
        WireUnsaved {
            file: "b.rs".to_string(),
            disk_moved: true,
        },
    ]));

    assert_eq!(
        reply_text(&reply).text,
        "a.rs  unsaved\nb.rs  unsaved, and changed on disk"
    );
}

#[test]
fn stop_text() {
    assert_eq!(reply_text(&Reply::Ok(Answer::Stopped)).text, "stopped");
}

#[test]
fn looking_text() {
    assert_eq!(reply_text(&Reply::Ok(Answer::Looking)).text, "looking");
}

#[test]
fn what_was_offered_and_is_shown() {
    let text = |first: Option<u64>, gone| {
        let first = first.map(|block| WirePlaceShown { block, line: 35 });
        reply_text(&Reply::Ok(Answer::OfferedShown { first, gone })).text
    };
    assert_eq!(text(Some(7), 0), "shown from block 7");
    assert_eq!(text(Some(7), 1), "shown from block 7; 1 of them is gone");
    assert_eq!(text(Some(7), 2), "shown from block 7; 2 of them are gone");
    assert_eq!(text(None, 2), "all of them are gone");
}

#[test]
fn a_refusal_prints_its_text_and_fails() {
    let reply = Reply::Refused(refusal("node_gone", "the node is gone"));

    let shown = reply_text(&reply);

    assert_eq!(shown.text, "the node is gone");
    assert!(!shown.success);
}

#[test]
fn node_changed_shows_the_current_node() {
    let mut changed = refusal("node_changed", "the node changed since you read it");
    changed.now = Some(WireNodeNow {
        node: node_107(),
        text: "fn now() {\n    1\n}".to_string(),
        lines: (35, 37),
    });

    let shown = reply_text(&Reply::Refused(changed));

    assert_eq!(
        shown.text,
        "the node changed since you read it\n107@76b554dc.89d5d34a\nfn now() {\n    1\n}"
    );
    assert!(!shown.success);
}

#[test]
fn no_core_text() {
    assert_eq!(
        link_error_text(&LinkError::NoCore),
        "no core is running for this repository; start one with `sorcerer-ide serve`"
    );
}

#[test]
fn the_other_link_errors() {
    assert_eq!(
        link_error_text(&LinkError::AlreadyServing),
        "a core is already serving this repository"
    );
    assert_eq!(
        link_error_text(&LinkError::NoAnswer),
        "the core did not answer within 30 seconds, and may still do what you asked. Before you ask again, look with \
         `sorcerer-ide status`, or read the node."
    );
    assert_eq!(
        link_error_text(&LinkError::NotOnThisSystem),
        "serving is built for Unix only"
    );
    assert!(link_error_text(&LinkError::Broken("boom".to_string())).contains("boom"));
}

#[test]
fn sessions_text_as_in_section_5_7() {
    let sessions = vec![
        WireSession {
            number: 1,
            client: Some("claude-code 2.1.337".to_string()),
            connected_seconds: 185,
        },
        WireSession {
            number: 2,
            client: None,
            connected_seconds: 20,
        },
    ];

    let shown = reply_text(&Reply::Ok(Answer::Sessions(sessions)));

    assert!(shown.success);
    assert_eq!(
        shown.text,
        "1  claude-code 2.1.337  connected for 3 min\n2  (not yet named)      connected for 0 min"
    );
}

#[test]
fn no_sessions_text() {
    let shown = reply_text(&Reply::Ok(Answer::Sessions(vec![])));

    assert_eq!(shown.text, "no sessions are connected");
    assert!(shown.success);
}

#[test]
fn sessions_text_lines_up_a_client_with_a_non_ascii_letter() {
    let session = |number, client: Option<&str>| WireSession {
        number,
        client: client.map(str::to_string),
        connected_seconds: 0,
    };
    let sessions = vec![session(1, Some("caf\u{e9}")), session(2, None)];

    let shown = reply_text(&Reply::Ok(Answer::Sessions(sessions)));

    assert_eq!(
        shown.text,
        "1  caf\u{e9}             connected for 0 min\n2  (not yet named)  connected for 0 min"
    );
}

#[test]
fn a_bridge_with_no_core_says_how_to_start_one() {
    assert_eq!(
        bridge_error_text(&ToolsLinkError::NoCore),
        "no core is serving this repository; start one with `sorcerer-ide serve`"
    );
}

#[test]
fn each_other_failure_of_the_agents_link_has_its_text() {
    let texts = [
        ToolsLinkError::AlreadyServing,
        ToolsLinkError::NotOnThisSystem,
        ToolsLinkError::Broken("the disk is full".to_string()),
    ]
    .map(|error| bridge_error_text(&error));

    assert_eq!(
        texts,
        [
            "a core is already serving this repository",
            "serving is built for Unix only",
            "the link to the core failed: the disk is full",
        ]
    );
}

#[test]
fn a_bridge_the_core_closed_does_not_say_that_the_core_stopped() {
    assert_eq!(core_closed_text(), "the core closed the connection");
}

fn line_of(position: u32, kind: &str, lines: (usize, usize), first_line: &str) -> WireNodeLine {
    WireNodeLine {
        node: WireNode {
            position,
            version: format!("6710f452{}", "0".repeat(24)),
            hash: "0010e6bb".to_string() + &"0".repeat(24),
        },
        kind: kind.to_string(),
        lines,
        first_line: first_line.to_string(),
    }
}

fn inserted(nodes: Vec<WireNodeLine>) -> Reply {
    Reply::Ok(Answer::Inserted {
        lines: (37, 43),
        text: "#[test]\nfn two() {\n}".to_string(),
        nodes,
        events: vec![],
    })
}

#[test]
fn an_insert_lists_its_new_nodes_and_shows_the_text() {
    let reply = inserted(vec![
        line_of(185, "attribute_item", (37, 37), "#[test]"),
        line_of(188, "function_item", (38, 43), "fn two() {"),
    ]);

    assert_eq!(
        reply_text(&reply).text,
        "inserted at lines 37-43, not saved. The new nodes:\n\
         185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]\n\
         188@6710f452.0010e6bb  function_item  lines 38-43  fn two() {\n\
         as it landed:\n\
         #[test]\nfn two() {\n}"
    );
    assert!(reply_text(&reply).success);
}

#[test]
fn an_insert_with_no_new_nodes_ends_its_first_line_at_not_saved() {
    assert_eq!(
        reply_text(&inserted(vec![])).text,
        "inserted at lines 37-43, not saved.\nas it landed:\n#[test]\nfn two() {\n}"
    );
}

fn created(lines: (usize, usize)) -> Reply {
    let mut file = line_of(0, "file", lines, "use a;");
    file.node.version = format!("6c751d0e{}", "0".repeat(24));
    file.node.hash = format!("4671137c{}", "0".repeat(24));
    Reply::Ok(Answer::Created {
        file,
        events: vec![event("file_created", "tests/system_clock.rs")],
    })
}

#[test]
fn a_create_says_where_and_how_long() {
    assert_eq!(
        reply_text(&created((1, 16))).text,
        "created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)"
    );
}

#[test]
fn a_file_of_one_line_is_one_line() {
    assert_eq!(
        reply_text(&created((1, 1))).text,
        "created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (1 line)"
    );
}

fn event_to(what: &str, file: &str, to: Option<&str>) -> WireEvent {
    WireEvent {
        to: to.map(str::to_string),
        ..event(what, file)
    }
}

#[test]
fn a_delete_says_which_lines_went_and_shows_them() {
    let reply = Reply::Ok(Answer::Deleted {
        lines: (45, 50),
        text: "#[test]\nfn the_system_clock_gives_a_time_after_this_code_was_written() {\n}"
            .to_string(),
        events: vec![],
    });

    let shown = reply_text(&reply);

    assert_eq!(
        shown.text,
        "deleted lines 45-50, not saved:\n\
         #[test]\nfn the_system_clock_gives_a_time_after_this_code_was_written() {\n}"
    );
    assert!(shown.success);
}

#[test]
fn a_delete_of_one_line_says_line() {
    let reply = Reply::Ok(Answer::Deleted {
        lines: (9, 9),
        text: "use a;".to_string(),
        events: vec![],
    });

    assert_eq!(
        reply_text(&reply).text,
        "deleted line 9, not saved:\nuse a;"
    );
}

#[test]
fn a_file_delete_names_the_file_deleted() {
    let reply = Reply::Ok(Answer::FileDeleted {
        events: vec![event_to("file_deleted", "tests/system_clock.rs", None)],
    });

    assert_eq!(reply_text(&reply).text, "deleted tests/system_clock.rs");
}

#[test]
fn a_file_delete_after_a_change_taken_from_the_disk_names_the_file_deleted() {
    let reply = Reply::Ok(Answer::FileDeleted {
        events: vec![
            event_to("file_changed", "tests/other.rs", None),
            event_to("file_deleted", "tests/system_clock.rs", None),
        ],
    });

    assert_eq!(reply_text(&reply).text, "deleted tests/system_clock.rs");
}

#[test]
fn a_rename_names_both_paths() {
    let reply = Reply::Ok(Answer::Renamed {
        events: vec![event_to(
            "file_renamed",
            "tests/clock.rs",
            Some("tests/fixed_clock.rs"),
        )],
    });

    assert_eq!(
        reply_text(&reply).text,
        "renamed tests/clock.rs to tests/fixed_clock.rs"
    );
}

#[test]
fn a_rename_after_a_change_taken_from_the_disk_names_both_paths() {
    let reply = Reply::Ok(Answer::Renamed {
        events: vec![
            event_to("file_changed", "tests/clock.rs", None),
            event_to(
                "file_renamed",
                "tests/clock.rs",
                Some("tests/fixed_clock.rs"),
            ),
        ],
    });

    assert_eq!(
        reply_text(&reply).text,
        "renamed tests/clock.rs to tests/fixed_clock.rs"
    );
}

#[test]
fn a_refusal_for_a_node_beside_shows_its_words() {
    let words = "the change would make a line beside it part of another node, \
                 7@76b554dc.89d5d34a, and change its value. Replace a node around both instead.";
    let reply = Reply::Refused(refusal("changes_a_node_beside", words));

    let shown = reply_text(&reply);

    assert_eq!(shown.text, words);
    assert!(!shown.success);
}

#[test]
fn a_refusal_for_text_that_lands_elsewhere_shows_its_words() {
    let words = "part of the text would land outside the place you gave: in this file the \
                 indent of a line says what it is part of. The first line starts at column 7; give \
                 every later line the indent it is to have in the file. If a line belongs where it \
                 would land, replace a node around the place instead. If the first line itself belongs elsewhere, \
                 put the text beside a node that it is to stand with.";
    let reply = Reply::Refused(refusal("lands_elsewhere", words));

    let shown = reply_text(&reply);

    assert_eq!(shown.text, words);
    assert!(!shown.success);
}

fn block(number: u64, state: &str) -> WireBlock {
    WireBlock {
        number,
        file: A_PATH.to_string(),
        kind: "file".to_string(),
        first_line: "//! The fixed clock".to_string(),
        state: state.to_string(),
        reason: None,
        lines: (1, 38),
        text: if state == "shown" {
            VERSION_A.to_string()
        } else {
            String::new()
        },
        version: "5613ed51aaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    }
}

fn document_of(blocks: Vec<WireBlock>) -> Reply {
    Reply::Ok(Answer::Document(WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks,
    }))
}

#[test]
fn a_document_of_one_whole_file_block_shows_its_line_and_its_text() {
    let shown = reply_text(&document_of(vec![block(1, "shown")]));

    let expected = format!(
        "document main, 1 block\n-- 1  {A_PATH}  lines 1-38  file\n{}",
        VERSION_A.trim_end_matches('\n')
    );
    assert_eq!(shown.text, expected);
    assert!(shown.success);
}

#[test]
fn a_document_with_no_blocks_says_so() {
    let shown = reply_text(&document_of(vec![]));

    assert_eq!(shown.text, "document main, no blocks");
}

#[test]
fn an_unsaved_block_says_so_on_its_line() {
    let unsaved = WireBlock {
        unsaved: true,
        ..block(1, "shown")
    };

    let shown = reply_text(&document_of(vec![unsaved]));

    let line = shown.text.lines().nth(1).unwrap();
    assert_eq!(line, format!("-- 1  {A_PATH}  lines 1-38  file  unsaved"));
}

#[test]
fn the_document_is_printed_with_each_why() {
    let brought = WireBlock {
        brought: Some(Box::new(WireBrought {
            by: "task 1  show the clock".to_string(),
            task: Some(1),
            why: "says the time".to_string(),
        })),
        ..block(1, "lost")
    };

    let shown = reply_text(&document_of(vec![brought, block(2, "lost")]));

    let expected = format!(
        "document main, 2 blocks\n\
         -- 1  {A_PATH}  lines 1-38  file  lost  task 1  show the clock: says the time\n\
         -- 2  {A_PATH}  lines 1-38  file  lost"
    );
    assert_eq!(shown.text, expected);
}

#[test]
fn a_block_that_is_lost_says_so_and_has_no_text() {
    let shown = reply_text(&document_of(vec![block(1, "lost")]));

    let expected = format!("document main, 1 block\n-- 1  {A_PATH}  lines 1-38  file  lost");
    assert_eq!(shown.text, expected);
}

#[test]
fn a_block_that_cannot_be_read_gives_its_reason_and_has_no_text() {
    let unreadable = WireBlock {
        reason: Some("not UTF-8 text: src/a.rs.".to_string()),
        ..block(1, "unreadable")
    };

    let shown = reply_text(&document_of(vec![unreadable]));

    let expected = format!(
        "document main, 1 block\n-- 1  {A_PATH}  lines 1-38  file  unreadable: not UTF-8 text: src/a.rs."
    );
    assert_eq!(shown.text, expected);
}

#[test]
fn an_added_block_says_its_number_and_lines() {
    let text_where_it = |was_there| {
        let answer = Answer::BlockAdded {
            block: block(1, "shown"),
            at: 0,
            was_there,
        };
        reply_text(&Reply::Ok(answer)).text
    };

    assert_eq!(
        text_where_it(false),
        format!("added block 1: {A_PATH} lines 1-38")
    );
    assert_eq!(text_where_it(true), "it is there already, in block 1");
}

#[test]
fn a_removed_block_says_its_number_and_document() {
    let shown = reply_text(&Reply::Ok(Answer::BlockRemoved {
        document: "main".to_string(),
        block: 2,
    }));

    assert_eq!(shown.text, "removed block 2 of main");
}

#[test]
fn all_blocks_removed_name_the_document() {
    let shown = reply_text(&Reply::Ok(Answer::AllBlocksRemoved {
        document: "main".to_string(),
    }));

    assert_eq!(shown.text, "removed every block of main");
}

#[test]
fn a_block_that_was_moved_or_closed_is_named() {
    let document = "notes".to_string();
    let moved = Answer::BlockMoved {
        document: document.clone(),
        block: 2,
    };
    let is_closed = |closed| Answer::BlockClosed {
        document: document.clone(),
        block: 2,
        closed,
    };

    let texts = [moved, is_closed(true), is_closed(false)]
        .map(|answer| reply_text(&Reply::Ok(answer)).text);

    let expected = [
        "moved block 2 of notes",
        "closed block 2 of notes",
        "opened block 2 of notes",
    ];
    assert_eq!(texts, expected);
}

#[test]
fn blocks_shown_again_are_named_with_their_document() {
    let shown = reply_text(&Reply::Ok(Answer::BlockShrunk {
        document: "main".to_string(),
        shown: vec![block(1, "shown"), block(2, "shown")],
    }));

    assert_eq!(shown.text, "shown again in main: block 1, block 2");
}

#[test]
fn a_found_line_says_its_file_its_number_and_its_text() {
    let line = WireFoundLine {
        number: 36,
        at: WireByteInFile {
            version: VERSION_C.to_string(),
            byte: 1_028,
        },
        piece: "self.time".to_string(),
        in_piece: vec![(0, 9)],
    };
    let row = WireFound {
        name: "FixedClock::now".to_string(),
        word: "fn".to_string(),
        file: A_PATH.to_string(),
        node: Some(node_107()),
        in_name: Vec::new(),
        in_file: Vec::new(),
        line: Some(line),
        ignored: false,
    };
    let found = Reply::Ok(Answer::Found {
        rows: vec![row],
        complete: true,
        more: false,
    });

    let expected = "src/platform/adapters/fixed_clock.rs:36  self.time";
    assert_eq!(reply_text(&found).text, expected);
}

#[test]
fn what_is_inside_has_a_line_for_each_thing() {
    let folder = |path: &str, is: &str, entries| WireFolder {
        path: path.to_string(),
        is: is.to_string(),
        entries,
        more: 0,
        reason: None,
    };
    let entry = |name: &str, is: &str| WireEntry {
        name: name.to_string(),
        is: is.to_string(),
        ignored: false,
        leads_to: None,
    };
    let now = WireDefinitionInside {
        node: node_107(),
        word: "fn".to_string(),
        name: "now".to_string(),
        lines: (35, 37),
    };
    let file = |file: &str, is: &str, definitions, reason: Option<&str>| WireFileInside {
        file: file.to_string(),
        is: is.to_string(),
        definitions,
        reason: reason.map(str::to_string),
    };
    let inside = Reply::Ok(Answer::Inside {
        folders: vec![
            folder("", "there", vec![entry("src", "folder")]),
            folder("src", "there", vec![entry("a.rs", "file")]),
            folder("old", "gone", vec![]),
        ],
        files: vec![
            file("src/a.rs", "listed", vec![now], None),
            file("../b.rs", "refused", vec![], Some("it is outside.")),
        ],
    });

    let expected = "src  folder\n\
                    src/a.rs  file\n\
                    old: gone\n\
                    fn now, lines 35-37 of src/a.rs\n\
                    ../b.rs: refused: it is outside.";
    assert_eq!(reply_text(&inside).text, expected);
}

#[test]
fn typing_undo_and_redo_name_their_group() {
    let changes = Vec::new;
    let typed = Reply::Ok(Answer::Typed {
        group: 1,
        made: vec![WireMade {
            block: 1,
            number: 1,
        }],
        changes: changes(),
    });
    let undone = Reply::Ok(Answer::Undone {
        group: 1,
        changes: changes(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: Vec::new(),
    });
    let redone = Reply::Ok(Answer::Redone {
        group: 1,
        changes: changes(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: Vec::new(),
    });

    let texts = [typed, undone, redone].map(|reply| reply_text(&reply).text);

    assert_eq!(
        texts,
        ["typed, in group 1", "undone: group 1", "redone: group 1"]
    );
}

#[test]
fn a_definition_and_its_deletion_say_their_lines() {
    let found = |found| reply_text(&Reply::Ok(Answer::Definition { found })).text;
    let now = WireDefinition {
        file: A_PATH.to_string(),
        node: node_107(),
        name: "now".to_string(),
        word: "fn".to_string(),
        lines: (35, 37),
        lines_hash: None,
    };
    let deleted = Reply::Ok(Answer::DefinitionDeleted {
        group: 2,
        changes: Vec::new(),
        lines: (35, 35),
    });

    assert_eq!(found(Some(now)), format!("fn now, lines 35-37 of {A_PATH}"));
    assert_eq!(found(None), "no definition");
    assert_eq!(reply_text(&deleted).text, "deleted line 35, in group 2");
}

#[test]
fn a_document_saved_has_a_line_for_each_file() {
    let changed_on_disk = refusal("changed_on_disk", "the file changed on disk.");
    let saved = Reply::Ok(Answer::DocumentSaved {
        files: vec![
            WireSavedFile {
                file: A_PATH.to_string(),
                version: Some(VERSION_C.to_string()),
                refusal: None,
            },
            WireSavedFile {
                file: "notes.txt".to_string(),
                version: None,
                refusal: Some(changed_on_disk),
            },
        ],
    });

    let shown = reply_text(&saved);

    assert_eq!(
        shown.text,
        format!("saved {A_PATH}\nnotes.txt: the file changed on disk.")
    );
}

fn agent(session: u64, client: Option<&str>, of_this_run: bool) -> WireAgent {
    WireAgent {
        session,
        client: client.map(str::to_string),
        first_change: 1_000,
        of_this_run,
    }
}

/// A row with one hunk of `came` new lines and `went` old ones.
fn row_to_review(
    file: &str,
    what: WireRowIs,
    lines: (usize, usize),
    (came, went): (usize, usize),
) -> WireReviewRow {
    WireReviewRow {
        file: file.to_string(),
        change: 1,
        what,
        lines,
        hunks: vec![WireHunk {
            number: 1,
            first_line: lines.0,
            new: vec!["a\n".to_string(); came],
            old: vec!["b\n".to_string(); went],
            seen: "0".repeat(32),
        }],
        seen: "0".repeat(32),
    }
}

#[test]
fn what_is_to_review_has_a_line_for_each_group_and_each_row() {
    let now = WireRowIs::Definition {
        word: "fn".to_string(),
        name: "now".to_string(),
    };
    let from = "old.rs".to_string();
    let renamed = WireReviewRow {
        hunks: vec![],
        ..row_to_review("new.rs", WireRowIs::Renamed { from }, (1, 9), (0, 0))
    };
    let groups = vec![
        WireReviewGroup {
            task: Some(1),
            by: vec![agent(1, Some("claude-code 2.1.337"), true)],
            rows: vec![
                row_to_review(A_PATH, now, (35, 38), (2, 1)),
                row_to_review("a.rs", WireRowIs::NewFile, (1, 16), (16, 0)),
                row_to_review("b.rs", WireRowIs::DeletedFile, (1, 9), (0, 9)),
                renamed,
            ],
        },
        WireReviewGroup {
            task: None,
            by: vec![agent(1, None, false), agent(2, Some("cursor 1"), true)],
            rows: vec![row_to_review(
                "Cargo.toml",
                WireRowIs::RestOfFile,
                (12, 12),
                (1, 1),
            )],
        },
    ];

    let shown = reply_text(&Reply::Ok(Answer::ToReview { groups }));

    let expected = "session 1 (claude-code 2.1.337)\n  \
                    src/platform/adapters/fixed_clock.rs  fn now, lines 35-38  +2 -1\n  \
                    a.rs  a new file  +16 -0\n  \
                    b.rs  deleted  +0 -9\n  \
                    new.rs  renamed from old.rs\n\
                    session 1 of an earlier run, session 2 (cursor 1)\n  \
                    Cargo.toml  the rest of the file, line 12  +1 -1";
    assert_eq!(shown.text, expected);
    assert!(shown.success);
}

#[test]
fn nothing_to_review_says_so() {
    let nothing = Reply::Ok(Answer::ToReview { groups: vec![] });

    assert_eq!(reply_text(&nothing).text, "nothing to review");
}

#[test]
fn a_document_saved_with_nothing_unsaved_says_so() {
    let shown = reply_text(&Reply::Ok(Answer::DocumentSaved { files: vec![] }));

    assert_eq!(shown.text, "nothing to save");
}
