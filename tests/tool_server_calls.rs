//! `tool_server`: the tools, each one call of the workspace, on the example of §2. A call is
//! made as a session, and what it answers is the text an agent reads. `find` and `search` are in
//! `tool_server_search.rs`.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sorcerer_ide::agents::Grant;
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::tool_server::Tool;
use sorcerer_ide::tool_server::commands::call_tool::{CallToolRequest, ToolAnswer, call_tool};
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::workspace::commands::close_workspace::{
    CloseWorkspaceRequest, Unsaved, close_workspace,
};
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::{TestDisk, Workspace};
use sorcerer_ide::workspace::{Author, Event, FilePath, SessionNumber, TextEdit, TimeOfTheVersion};
use support::{
    A_PATH, AGREE_TEST, CLOCK_A, CLOCK_B, CLOCK_D, CLOCK_PATH, MovedClock, NOW_COMMENTED,
    SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, VERSION_A, VERSION_D, definitions_nobody_reads,
};

const NOW_ID: &str = "106@5613ed51.76887934";
/// `now` as version A has it.
const NOW_IN_A: &str = "fn now(&self) -> SystemTime {\n        self.time\n    }";
const NOW_CHANGED_ID: &str = "106@82d8e9cc.89d5d34a";
const ALL_TOOLS: [&str; 12] = [
    "find",
    "search",
    "nodes",
    "read_node",
    "replace_node",
    "insert_node",
    "delete_node",
    "create_file",
    "delete_file",
    "rename_file",
    "save_file",
    "unsaved_files",
];
/// The second test of the clock example, whose id is the place of step 1.
const SECOND_TEST_ID: &str = "113@f5742195.5ba67b5e";

/// A tool server on a workspace whose disk holds version A, and a session opened with all
/// of them.
struct Room {
    server: ToolServer,
    workspace: Arc<Workspace>,
    agents: Arc<Agents>,
    disk: TestDisk,
    session: SessionNumber,
}

fn room() -> Room {
    room_granting(&ALL_TOOLS)
}

fn room_granting(tools: &[&str]) -> Room {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(A_PATH, VERSION_A);
    let workspace = Arc::new(workspace);
    let clock = Arc::new(MovedClock::at_seconds(1_000));
    let agents = Arc::new(Agents::in_memory(clock as Arc<_>));
    let definitions = definitions_nobody_reads(&workspace);
    let documents = Arc::new(Documents::in_memory(Arc::clone(&workspace)));
    let server = ToolServer::in_memory(
        Arc::clone(&workspace),
        Arc::clone(&agents),
        definitions,
        documents,
    );
    let session = open_with(&agents, tools);
    Room {
        server,
        workspace,
        agents,
        disk,
        session,
    }
}

fn open_with(agents: &Agents, tools: &[&str]) -> SessionNumber {
    let may_call = Grant::of(tools.iter().copied());
    open_session(agents, &OpenSessionRequest { may_call })
}

impl Room {
    fn call_as(&self, session: SessionNumber, tool: Tool, arguments: Value) -> ToolAnswer {
        let Value::Object(arguments) = arguments else {
            panic!("a test gives the arguments as an object");
        };
        call_tool(
            &self.server,
            &CallToolRequest {
                session,
                tool,
                arguments,
            },
        )
    }

    fn call(&self, tool: Tool, arguments: Value) -> ToolAnswer {
        self.call_as(self.session, tool, arguments)
    }

    /// The text of a call that is not refused.
    fn text_of(&self, tool: Tool, arguments: Value) -> String {
        let answer = self.call(tool, arguments);
        assert!(!answer.refused, "refused: {}", answer.text);
        answer.text
    }

    /// The text of a call that is refused.
    fn refusal_of(&self, tool: Tool, arguments: Value) -> String {
        let answer = self.call(tool, arguments);
        assert!(answer.refused, "not refused: {}", answer.text);
        answer.text
    }
}

fn replace_now(room: &Room, session: SessionNumber, node: &str) -> ToolAnswer {
    room.call_as(
        session,
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": node, "text": NOW_COMMENTED}),
    )
}

/// The person's notes are for nobody else, however the path is spelled, and whether they are there or not.
#[test]
fn no_tool_is_given_the_notes() {
    let room = room();
    let notes = ".sorcerer-ide/notes.md";
    room.disk.write(notes, "a thought\n");

    for path in [notes, ".Sorcerer-IDE/notes.md", ".sorcerer-ide/a/b.rs"] {
        let calls = [
            (Tool::Nodes, json!({"file": path})),
            (Tool::ReadNode, json!({"file": path, "node": NOW_ID})),
            (
                Tool::ReplaceNode,
                json!({"file": path, "node": NOW_ID, "text": "x"}),
            ),
            (
                Tool::InsertNode,
                json!({"file": path, "after": NOW_ID, "text": "x"}),
            ),
            (Tool::DeleteNode, json!({"file": path, "node": NOW_ID})),
            (Tool::CreateFile, json!({"file": path, "text": "x"})),
            (Tool::DeleteFile, json!({"file": path, "node": NOW_ID})),
            (Tool::RenameFile, json!({"file": path, "to": "a.rs"})),
            (Tool::RenameFile, json!({"file": A_PATH, "to": path})),
            (Tool::SaveFile, json!({"file": path})),
        ];
        for (tool, arguments) in calls {
            assert_eq!(
                room.refusal_of(tool, arguments),
                format!("`{path}` is the editor's own, and no tool reads or changes it."),
                "{tool:?}"
            );
        }
    }
    assert_eq!(room.disk.read(notes).as_deref(), Some("a thought\n"));
}

#[test]
fn unsaved_notes_are_named_to_no_agent() {
    let room = room();
    let request = CreateFileRequest {
        file: FilePath::new(".sorcerer-ide/notes.md").unwrap(),
        text: "a thought\n".to_string(),
        author: Author::Person,
    };
    create_file(&room.workspace, &request).unwrap();

    assert_eq!(
        room.text_of(Tool::UnsavedFiles, json!({})),
        "nothing unsaved"
    );
}

#[test]
fn the_calls_of_section_2() {
    let room = room();

    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": A_PATH, "kind": "function_item"}),
    );
    assert_eq!(
        listed,
        " 88@5613ed51.a1c689ce  function_item  lines 29-31  pub fn at(time: SystemTime) -> Self {\n\
         106@5613ed51.76887934  function_item  lines 35-37  fn now(&self) -> SystemTime {"
    );

    let read = room.text_of(Tool::ReadNode, json!({"file": A_PATH, "node": NOW_ID}));
    assert_eq!(
        read,
        format!("{NOW_ID}  lines 35-37\nfn now(&self) -> SystemTime {{\n        self.time\n    }}")
    );

    let replaced = replace_now(&room, room.session, NOW_ID);
    assert!(!replaced.refused);
    assert_eq!(
        replaced.text,
        format!("changed, not saved. The node is now {NOW_CHANGED_ID}")
    );
    let author = Author::Session(SessionNumber::FIRST);
    assert!(matches!(
        replaced.events.as_slice(),
        [Event::FileChanged { author: who, .. }] if *who == author
    ));

    let unsaved = room.text_of(Tool::UnsavedFiles, json!({}));
    assert_eq!(unsaved, format!("{A_PATH}  unsaved"));

    let saved = room.call(Tool::SaveFile, json!({"file": A_PATH}));
    assert!(!saved.refused);
    assert_eq!(saved.text, format!("saved {A_PATH}"));
    assert!(matches!(
        saved.events.as_slice(),
        [Event::FileSaved { author: who, .. }] if *who == author
    ));
    assert!(room.disk.read(A_PATH).unwrap().contains(NOW_COMMENTED));
    assert_eq!(
        room.text_of(Tool::UnsavedFiles, json!({})),
        "nothing unsaved"
    );
    assert_eq!(
        room.text_of(Tool::SaveFile, json!({"file": A_PATH})),
        format!("nothing to save in {A_PATH}")
    );
}

#[test]
fn two_sessions_and_one_node() {
    let room = room();
    let second = open_with(&room.agents, &ALL_TOOLS);
    assert_eq!(second.get(), 2);

    let first_change = replace_now(&room, second, NOW_ID);
    assert!(!first_change.refused);
    let again = replace_now(&room, room.session, NOW_ID);

    assert!(again.refused);
    assert_eq!(
        again.text,
        format!(
            "the node changed since you read it. It is now:\n{NOW_CHANGED_ID}  lines 35-38\n\
             fn now(&self) -> SystemTime {{\n        // the time given\n        self.time\n    }}"
        )
    );
    let author = first_change.events.first();
    assert!(matches!(
        author,
        Some(Event::FileChanged { author: Author::Session(who), .. }) if who.get() == 2
    ));
}

#[test]
fn a_session_with_two_tools_may_not_replace() {
    let room = room_granting(&["nodes", "read_node"]);

    let refused = replace_now(&room, room.session, NOW_ID);

    assert!(refused.refused);
    assert_eq!(refused.text, "this session may not call `replace_node`.");
    assert!(refused.events.is_empty());
    let unsaved = sorcerer_ide::workspace::queries::unsaved_files::unsaved_files(&room.workspace);
    assert_eq!(unsaved.unwrap(), vec![]);
}

/// A Rust file of `count` lines `use a;`, each with one `identifier` node.
fn uses(count: usize) -> String {
    "use a;\n".repeat(count)
}

#[test]
fn a_long_list_is_counted() {
    let room = room();
    let functions: String = (0..60).map(|n| format!("fn f{n}() {{}}\n")).collect();
    room.disk.write("src/many.rs", &functions);

    let counted = room.text_of(Tool::Nodes, json!({"file": "src/many.rs"}));
    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": "src/many.rs", "kind": "function_item"}),
    );
    let by_lines = room.text_of(
        Tool::Nodes,
        json!({"file": "src/many.rs", "lines": [1, 50]}),
    );

    assert_eq!(
        counted,
        "242 nodes. Narrow by kind or by lines. 60 block, 60 function_item, 60 identifier, \
         60 parameters, 1 file, 1 source_file"
    );
    assert_eq!(listed.lines().count(), 60);
    assert_eq!(
        by_lines,
        "202 nodes on lines 1-50. Narrow by kind as well. 50 block, 50 function_item, \
         50 identifier, 50 parameters, 1 file, 1 source_file"
    );
}

#[test]
fn a_long_list_by_kind_or_by_both() {
    let room = room();
    room.disk.write("src/long.rs", &uses(201));
    room.disk.write("src/edge.rs", &uses(200));

    let by_kind = room.text_of(
        Tool::Nodes,
        json!({"file": "src/long.rs", "kind": "identifier"}),
    );
    let by_both = room.text_of(
        Tool::Nodes,
        json!({"file": "src/long.rs", "kind": "identifier", "lines": [1, 201]}),
    );
    let exactly_200 = room.text_of(
        Tool::Nodes,
        json!({"file": "src/edge.rs", "kind": "identifier"}),
    );

    assert_eq!(by_kind, "201 identifier nodes. Narrow by lines as well.");
    assert_eq!(
        by_both,
        "201 identifier nodes on lines 1-201. Narrow to fewer lines."
    );
    assert_eq!(exactly_200.lines().count(), 200);
    assert!(
        exactly_200
            .lines()
            .all(|line| line.contains("  identifier  "))
    );
}

#[test]
fn a_count_over_a_thousand_has_a_comma() {
    let room = room();
    room.disk.write("src/huge.rs", &uses(1_122));

    let counted = room.text_of(
        Tool::Nodes,
        json!({"file": "src/huge.rs", "kind": "identifier"}),
    );

    assert_eq!(counted, "1,122 identifier nodes. Narrow by lines as well.");
}

#[test]
fn an_absolute_path_is_refused_with_the_way_on() {
    let room = room();

    let refused = room.refusal_of(Tool::Nodes, json!({"file": "/work/ide/src/a.rs"}));

    assert_eq!(
        refused,
        "`/work/ide/src/a.rs` is not a path inside the repository. Give the path from its root, \
         such as `src/main.rs`."
    );
}

#[test]
fn null_is_the_same_as_absent() {
    let room = room();

    let with_nulls = room.text_of(
        Tool::Nodes,
        json!({"file": A_PATH, "kind": null, "lines": null}),
    );
    let without = room.text_of(Tool::Nodes, json!({"file": A_PATH}));

    assert_eq!(with_nulls, without);
    assert!(with_nulls.starts_with("  0@5613ed51."));
}

#[test]
fn an_unknown_argument_is_named() {
    let room = room();

    let nodes = room.refusal_of(Tool::Nodes, json!({"file": A_PATH, "line": 3}));
    let unsaved = room.refusal_of(Tool::UnsavedFiles, json!({"file": A_PATH}));

    assert_eq!(
        nodes,
        "`nodes` takes no `line`. It takes `file`, `kind`, `lines`."
    );
    assert_eq!(
        unsaved,
        "`unsaved_files` takes no `file`. It takes no arguments."
    );
}

#[test]
fn a_missing_argument_is_named() {
    let room = room();

    let node = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH}));
    let file = room.refusal_of(Tool::SaveFile, json!({}));

    assert_eq!(node, "`read_node` needs `node`.");
    assert_eq!(file, "`save_file` needs `file`.");
}

#[test]
fn an_argument_of_the_wrong_type_is_named() {
    let room = room();

    let file = room.refusal_of(Tool::Nodes, json!({"file": 7}));
    let kind = room.refusal_of(Tool::Nodes, json!({"file": A_PATH, "kind": ["a"]}));

    assert_eq!(file, "`file` must be text.");
    assert_eq!(kind, "`kind` must be text.");
}

#[test]
fn lines_of_the_wrong_shape() {
    let room = room();
    let shape = "`lines` must be two whole numbers, the first and last line, such as [35, 37].";

    for lines in [
        json!("1-60"),
        json!([1]),
        json!([1, 2, 3]),
        json!([1.5, 2]),
        json!([-1, 2]),
    ] {
        let refused = room.refusal_of(Tool::Nodes, json!({"file": A_PATH, "lines": lines}));
        assert_eq!(refused, shape, "for {lines}");
    }
}

#[test]
fn no_nodes_says_so() {
    let room = room();
    let empty =
        "no nodes there. Try another kind or other lines, or call `nodes` with the file alone.";

    let backwards = room.text_of(Tool::Nodes, json!({"file": A_PATH, "lines": [60, 1]}));
    let no_such_kind = room.text_of(Tool::Nodes, json!({"file": A_PATH, "kind": "nothing"}));

    assert_eq!(backwards, empty);
    assert_eq!(no_such_kind, empty);
}

#[test]
fn a_bad_node_id_is_refused() {
    let room = room();

    for bad in ["106", "106@5613.7688"] {
        let refused = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH, "node": bad}));
        assert_eq!(
            refused,
            format!(
                "`{bad}` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934."
            )
        );
    }
}

#[test]
fn a_string_is_taken_as_given() {
    let room = room();

    let refused = room.refusal_of(
        Tool::ReadNode,
        json!({"file": A_PATH, "node": " 106@5613ed51.76887934"}),
    );

    assert!(refused.starts_with("` 106@5613ed51.76887934` is not a node id."));
}

#[test]
fn each_refusal_names_the_next_call() {
    let room = room();
    let read = json!({"file": A_PATH, "node": NOW_ID});

    // The disk changed under a file with nothing unsaved, after a change and its undoing.
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
    );
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_CHANGED_ID, "text": NOW_IN_A}),
    );
    room.disk.write(A_PATH, &VERSION_D);
    assert_eq!(
        room.refusal_of(Tool::ReadNode, read.clone()),
        "the file changed outside the editor; call `nodes` again for a fresh id."
    );
    room.disk.write(A_PATH, VERSION_A);

    // A parse break and an empty text.
    let breaks = room.refusal_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": "fn now( {"}),
    );
    let empty = room.refusal_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": ""}),
    );
    assert_eq!(
        breaks,
        "the change would leave the file with a parse error. Nothing was changed. If the text has \
         several lines, check that every later line carries the indent it is to have in the file."
    );
    assert_eq!(empty, "the new text is empty. Nothing was changed.");

    // The disk moved under unsaved edits.
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
    );
    room.disk.write(A_PATH, &VERSION_D);
    assert_eq!(
        room.refusal_of(Tool::SaveFile, json!({"file": A_PATH})),
        format!(
            "{A_PATH} changed on disk since it was opened, so nothing was done. Only the person \
             can settle this, with `sorcerer-ide discard {A_PATH}`."
        )
    );

    // The core is stopping.
    close_workspace(
        &room.workspace,
        &CloseWorkspaceRequest {
            unsaved: Unsaved::Discard,
        },
    )
    .unwrap();
    assert_eq!(
        room.refusal_of(Tool::UnsavedFiles, json!({})),
        "the core is stopping. Nothing was done."
    );
}

/// A person has typed `(` after `self.time`, and not yet the `)`.
#[test]
fn a_node_in_a_broken_file_is_refused_with_the_way_to_mend_it() {
    let room = room();
    type_in(&room, "5613ed51", 1037, "(");

    let refusal = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH, "node": NOW_ID}));

    assert_eq!(
        refusal,
        format!(
            "{A_PATH} does not parse as it stands; person changed it last. Somebody may still be \
             typing. Try again shortly; if it stays broken, read the file as one node (ask nodes \
             for the kind file) and replace it whole."
        )
    );
}

/// What `nodes` says above the one line of version B.
fn typed_broken_line() -> String {
    format!(
        "{A_PATH} does not parse as it stands; person changed it last. Somebody may still be \
         typing. Until it parses, the file is one node."
    )
}

/// The person puts `text` at `place` of version A's file, whose version starts with `version`.
fn type_in(room: &Room, version: &str, place: usize, text: &str) {
    let edit = TextEdit {
        file: FilePath::new(A_PATH).unwrap(),
        version: HexStart::parse(version).unwrap(),
        range: place..place,
        time: TimeOfTheVersion::Latest,
        text: text.to_string(),
    };
    let request = EditTextRequest {
        edits: vec![edit],
        author: Author::Person,
    };
    edit_text(&room.workspace, &request).unwrap();
}

#[test]
fn nodes_says_that_a_file_is_typed_broken() {
    let room = room();
    type_in(&room, "5613ed51", 1037, "(");

    let listed = room.text_of(Tool::Nodes, json!({"file": A_PATH}));

    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(lines.len(), 2, "{listed}");
    assert_eq!(lines[0], typed_broken_line());
    assert!(lines[1].starts_with("0@769010e9."), "{listed}");
    assert!(lines[1].contains("  file  lines 1-38  "), "{listed}");
}

#[test]
fn nodes_narrowed_to_nothing_still_says_that_a_file_is_typed_broken() {
    let room = room();
    type_in(&room, "5613ed51", 1037, "(");

    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": A_PATH, "kind": "function_item"}),
    );

    assert_eq!(
        listed,
        format!(
            "{}\nno nodes there. Try another kind or other lines, or call `nodes` with the file \
             alone.",
            typed_broken_line()
        )
    );
}

/// A file that was broken when it was opened was not broken by typing.
#[test]
fn nodes_says_nothing_of_a_file_opened_broken() {
    let room = room();
    let (before, after) = VERSION_A.split_at(1037);
    room.disk.write(A_PATH, &format!("{before}({after}"));

    let listed = room.text_of(Tool::Nodes, json!({"file": A_PATH}));

    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(listed.starts_with("0@769010e9."), "{listed}");
}

#[test]
fn nodes_says_no_more_of_it_once_the_file_parses() {
    let room = room();
    type_in(&room, "5613ed51", 1037, "(");
    type_in(&room, "769010e9", 1038, ")");

    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": A_PATH, "kind": "function_item"}),
    );

    assert!(!listed.contains("does not parse"), "{listed}");
    assert_eq!(listed.lines().count(), 2, "{listed}");
}

#[test]
fn an_id_of_no_node_or_of_another_version_is_refused() {
    let room = room();

    let gone = room.refusal_of(
        Tool::ReadNode,
        json!({"file": A_PATH, "node": "9999@5613ed51.76887934"}),
    );
    let other_version = room.refusal_of(
        Tool::ReadNode,
        json!({"file": A_PATH, "node": "106@aaaaaaaa.76887934"}),
    );

    let mistyped = room.refusal_of(
        Tool::ReadNode,
        json!({"file": A_PATH, "node": "106@5613ed51.00000000"}),
    );

    assert_eq!(gone, "that version has no such node; call `nodes` again.");
    assert_eq!(
        mistyped,
        "that id names no node of the file as it was then; call `nodes` again for a fresh id."
    );
    assert_eq!(
        other_version,
        "that version of the file is no longer kept; call `nodes` again for a fresh id."
    );
}

#[test]
fn a_replace_that_leaves_no_node_says_so() {
    let room = room();
    let two_functions = "fn now() {}\n    fn then() {}";

    let answer = room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": two_functions}),
    );

    assert_eq!(
        answer,
        "changed, not saved. The new text is not one node of the same kind, so the id leads \
         nowhere: call `nodes` for fresh ids."
    );
}

#[test]
fn tool_server_never_refuses_what_workspace_accepts() {
    let room = room();
    let calls = [
        (Tool::Nodes, json!({"file": A_PATH})),
        (Tool::ReadNode, json!({"file": A_PATH, "node": NOW_ID})),
        (
            Tool::ReplaceNode,
            json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
        ),
        (Tool::UnsavedFiles, json!({})),
        (Tool::SaveFile, json!({"file": A_PATH})),
    ];

    for (tool, arguments) in calls {
        let answer = room.call(tool, arguments);
        assert!(!answer.refused, "{}: {}", tool.name(), answer.text);
    }
}

#[test]
fn the_tools_are_named() {
    for tool in Tool::ALL {
        assert_eq!(Tool::named(tool.name()), Some(tool));
    }
    assert_eq!(Tool::named("replace_nodes"), None);
}

#[test]
fn lines_given_as_whole_numbers_with_no_fraction_are_taken() {
    let room = room();

    let listed = room.text_of(Tool::Nodes, json!({"file": A_PATH, "lines": [35.0, 37.0]}));

    assert!(listed.contains("function_item  lines 35-37"));
}

#[test]
fn the_grant_is_checked_before_the_arguments() {
    let room = room_granting(&["nodes"]);

    let refused = room.refusal_of(Tool::ReplaceNode, json!({"node": 7, "stray": true}));

    assert_eq!(refused, "this session may not call `replace_node`.");
}

#[test]
fn null_for_a_required_argument_is_the_wrong_type() {
    let room = room();

    let refused = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH, "node": null}));

    assert_eq!(refused, "`node` must be text.");
}

#[test]
fn a_file_that_is_not_there_or_not_text_is_refused_in_the_workspaces_words() {
    let room = room();
    room.disk.write_bytes("src/blob.bin", &[0xff, 0xfe]);

    let missing = room.refusal_of(Tool::Nodes, json!({"file": "src/missing.rs"}));
    let inside_git = room.refusal_of(Tool::Nodes, json!({"file": ".git/config"}));
    let not_text = room.refusal_of(Tool::Nodes, json!({"file": "src/blob.bin"}));

    assert_eq!(missing, "no such file: src/missing.rs.");
    assert_eq!(
        inside_git,
        "`.git/config` is inside .git, which is not read."
    );
    assert_eq!(not_text, "src/blob.bin is not UTF-8 text.");
}

#[test]
fn a_node_that_a_replace_removed_is_gone() {
    let room = room();
    let two_functions = "fn now() {}\n    fn then() {}";
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": two_functions}),
    );

    let refused = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH, "node": NOW_ID}));

    assert_eq!(refused, "the node is gone; call `nodes` again.");
}

#[test]
fn an_id_inside_a_replaced_node_must_be_read_again() {
    let room = room();
    let inside_at = room.text_of(
        Tool::Nodes,
        json!({"file": A_PATH, "kind": "type_identifier", "lines": [29, 29]}),
    );
    let inside_at = inside_at.split_whitespace().next().unwrap().to_string();
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": "88@5613ed51.a1c689ce", "text": support::AT_RENAMED}),
    );

    let refused = room.refusal_of(Tool::ReadNode, json!({"file": A_PATH, "node": inside_at}));

    assert_eq!(
        refused,
        "the node was followed through a replace only by a guess; call `nodes` again for a \
         fresh id."
    );
}

// --- insert_node and create_file ---

/// A room whose disk holds the clock example as well.
fn room_with_the_clock() -> Room {
    let room = room();
    room.disk.write(CLOCK_PATH, CLOCK_A);
    room
}

/// The id at the start of the first line `nodes` gives for the file: node 0, the file's own.
fn root_id_of(room: &Room, path: &str) -> String {
    let listed = room.text_of(Tool::Nodes, json!({"file": path, "kind": "file"}));
    listed.split("  ").next().unwrap().trim().to_string()
}

#[test]
fn steps_1_and_2_through_the_tools() {
    let room = room_with_the_clock();
    let author = Author::Session(SessionNumber::FIRST);

    let inserted = room.call(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "after": SECOND_TEST_ID, "text": AGREE_TEST}),
    );
    let created = room.call(
        Tool::CreateFile,
        json!({"file": SYSTEM_CLOCK_PATH, "text": SYSTEM_CLOCK}),
    );

    assert!(!inserted.refused, "{}", inserted.text);
    assert_eq!(
        inserted.text,
        format!(
            "inserted at lines 37-43, not saved. The new nodes:\n\
             185@6710f452.0010e6bb  attribute_item  lines 37-37  #[test]\n\
             188@6710f452.27c6dc82  function_item  lines 38-43  \
             fn two_fixed_clocks_set_to_one_time_agree() {{\n\
             as it landed:\n{AGREE_TEST}"
        )
    );
    assert!(matches!(
        inserted.events.as_slice(),
        [Event::FileChanged { author: who, .. }] if *who == author
    ));
    assert!(!created.refused, "{}", created.text);
    assert_eq!(
        created.text,
        "created tests/system_clock.rs, not saved. The file is 0@6c751d0e.4671137c (16 lines)"
    );
    assert!(matches!(
        created.events.as_slice(),
        [Event::FileCreated { author: who, .. }] if *who == author
    ));

    room.text_of(Tool::SaveFile, json!({"file": CLOCK_PATH}));
    room.text_of(Tool::SaveFile, json!({"file": SYSTEM_CLOCK_PATH}));
    assert_eq!(room.disk.read(CLOCK_PATH).unwrap(), CLOCK_B);
    assert_eq!(room.disk.read(SYSTEM_CLOCK_PATH).unwrap(), SYSTEM_CLOCK);
}

#[test]
fn one_place_is_needed() {
    let room = room_with_the_clock();
    let one_place = "`insert_node` needs one place: give either `before` or `after`.";

    let neither = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "text": "fn a() {}"}),
    );
    let both = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": SECOND_TEST_ID, "after": SECOND_TEST_ID, "text": "fn a() {}"}),
    );

    assert_eq!(neither, one_place);
    assert_eq!(both, one_place);
}

#[test]
fn null_beside_a_real_place_is_absent() {
    let room = room_with_the_clock();

    let after = room.text_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": null, "after": SECOND_TEST_ID, "text": "fn a() {}"}),
    );
    let before = room.text_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": SECOND_TEST_ID, "after": null, "text": "fn b() {}"}),
    );
    let neither = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": null, "after": null, "text": "fn c() {}"}),
    );

    assert!(after.starts_with("inserted at lines "), "{after}");
    assert!(before.starts_with("inserted at lines "), "{before}");
    assert_eq!(
        neither,
        "`insert_node` needs one place: give either `before` or `after`."
    );
}

#[test]
fn an_empty_text_beside_a_real_place_is_absent() {
    let room = room_with_the_clock();

    let after = room.text_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": "", "after": SECOND_TEST_ID, "text": "fn a() {}"}),
    );
    let before = room.text_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": SECOND_TEST_ID, "after": "", "text": "fn b() {}"}),
    );
    let neither = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": "", "after": "", "text": "fn c() {}"}),
    );

    assert!(after.starts_with("inserted at lines "), "{after}");
    assert!(before.starts_with("inserted at lines "), "{before}");
    assert_eq!(
        neither,
        "`insert_node` needs one place: give either `before` or `after`."
    );
}

#[test]
fn a_place_that_is_not_an_id() {
    let room = room_with_the_clock();

    let refused = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "after": "the second test", "text": "fn a() {}"}),
    );

    assert_eq!(
        refused,
        "`the second test` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934."
    );
}

#[test]
fn the_new_refusals_in_words() {
    let room = room_with_the_clock();

    let there = room.refusal_of(Tool::CreateFile, json!({"file": CLOCK_PATH, "text": ""}));
    let root = root_id_of(&room, CLOCK_PATH);
    let beside_the_root = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "before": root, "text": "fn a() {}"}),
    );
    let shared = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "after": "61@f5742195.491509c1", "text": "fn x() {}"}),
    );

    assert_eq!(there, "there is already a file at tests/clock.rs.");
    assert_eq!(
        beside_the_root,
        "nothing can be put beside a file's root, or deleted in its place. Give a node inside it; \
         to change the whole file, replace the file's own node; to delete the file, use \
         `delete_file`."
    );
    assert_eq!(
        shared,
        "the node shares its line with other code. Replace the node around it, \
         59@f5742195.64daec3f, instead."
    );
}

#[test]
fn an_empty_text_is_refused_for_an_insert_and_made_for_a_file() {
    let room = room_with_the_clock();

    let insert = room.refusal_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "after": SECOND_TEST_ID, "text": ""}),
    );
    let create = room.text_of(
        Tool::CreateFile,
        json!({"file": "src/empty.rs", "text": ""}),
    );

    assert_eq!(insert, "the new text is empty. Nothing was changed.");
    assert!(
        create.starts_with("created src/empty.rs, not saved. The file is 0@"),
        "{create}"
    );
}

// --- delete_node, delete_file and rename_file ---

const THIRD_TEST_ID: &str = "188@f5742195.88cb94e6";
const SYSTEM_CLOCK_USE_ID: &str = "36@f5742195.92a6b6e9";
const SYSTEM_CLOCK_FILE_ID: &str = "0@6c751d0e.4671137c";

fn by_session_1(events: &[Event]) -> bool {
    let author = Author::Session(SessionNumber::FIRST);
    !events.is_empty()
        && events.iter().all(|event| match event {
            Event::FileChanged { author: who, .. }
            | Event::FileDeleted { author: who, .. }
            | Event::FileRenamed { author: who, .. } => *who == author,
            _ => false,
        })
}

#[test]
fn the_whole_example_through_the_tools() {
    let room = room_with_the_clock();
    room.text_of(
        Tool::InsertNode,
        json!({"file": CLOCK_PATH, "after": SECOND_TEST_ID, "text": AGREE_TEST}),
    );
    room.text_of(
        Tool::CreateFile,
        json!({"file": SYSTEM_CLOCK_PATH, "text": SYSTEM_CLOCK}),
    );

    let third = room.call(
        Tool::DeleteNode,
        json!({"file": CLOCK_PATH, "node": THIRD_TEST_ID}),
    );
    let use_line = room.call(
        Tool::DeleteNode,
        json!({"file": CLOCK_PATH, "node": SYSTEM_CLOCK_USE_ID}),
    );

    assert!(!third.refused, "{}", third.text);
    assert_eq!(
        third.text,
        "deleted lines 45-50, not saved:\n\
         #[test]\n\
         fn the_system_clock_gives_a_time_after_this_code_was_written() {\n    \
             let clock: &dyn Clock = &SystemClock;\n\n    \
             assert!(clock.now() > SystemTime::UNIX_EPOCH + Duration::from_secs(START_OF_2026));\n\
         }"
    );
    assert!(by_session_1(&third.events), "{:?}", third.events);
    assert!(!use_line.refused, "{}", use_line.text);
    assert_eq!(
        use_line.text,
        "deleted line 9, not saved:\n\
         use sorcerer_ide::platform::adapters::system_clock::SystemClock;"
    );
    assert!(by_session_1(&use_line.events), "{:?}", use_line.events);

    room.text_of(Tool::SaveFile, json!({"file": CLOCK_PATH}));
    room.text_of(Tool::SaveFile, json!({"file": SYSTEM_CLOCK_PATH}));
    assert_eq!(room.disk.read(CLOCK_PATH).unwrap(), CLOCK_D);

    let renamed = room.call(
        Tool::RenameFile,
        json!({"file": CLOCK_PATH, "to": "tests/fixed_clock.rs"}),
    );

    assert!(!renamed.refused, "{}", renamed.text);
    assert_eq!(
        renamed.text,
        "renamed tests/clock.rs to tests/fixed_clock.rs"
    );
    assert!(by_session_1(&renamed.events), "{:?}", renamed.events);
    assert_eq!(room.disk.read(CLOCK_PATH), None);
    assert_eq!(room.disk.read("tests/fixed_clock.rs").unwrap(), CLOCK_D);
    let kept = room.text_of(
        Tool::ReadNode,
        json!({"file": "tests/fixed_clock.rs", "node": "103@9b0ae4ec.5ba67b5e"}),
    );
    assert!(
        kept.starts_with("103@9b0ae4ec.5ba67b5e  lines 24-34\nfn a_clock_can_be_shared"),
        "{kept}"
    );
}

#[test]
fn the_file_made_by_mistake_is_deleted() {
    let room = room_with_the_clock();
    room.text_of(
        Tool::CreateFile,
        json!({"file": SYSTEM_CLOCK_PATH, "text": SYSTEM_CLOCK}),
    );

    let deleted = room.call(
        Tool::DeleteFile,
        json!({"file": SYSTEM_CLOCK_PATH, "node": SYSTEM_CLOCK_FILE_ID}),
    );

    assert!(!deleted.refused, "{}", deleted.text);
    assert_eq!(deleted.text, "deleted tests/system_clock.rs");
    assert!(by_session_1(&deleted.events), "{:?}", deleted.events);
    assert_eq!(room.disk.read(SYSTEM_CLOCK_PATH), None);
    assert_eq!(
        room.refusal_of(Tool::Nodes, json!({"file": SYSTEM_CLOCK_PATH})),
        "no such file: tests/system_clock.rs."
    );
}

#[test]
fn deletes_and_renames_refused_in_words() {
    let room = room_with_the_clock();
    let root = root_id_of(&room, CLOCK_PATH);

    let inside = room.refusal_of(
        Tool::DeleteFile,
        json!({"file": CLOCK_PATH, "node": SECOND_TEST_ID}),
    );
    let beside_the_root =
        room.refusal_of(Tool::DeleteNode, json!({"file": CLOCK_PATH, "node": root}));
    let shared = room.refusal_of(
        Tool::DeleteNode,
        json!({"file": CLOCK_PATH, "node": "61@f5742195.491509c1"}),
    );
    let there = room.refusal_of(Tool::RenameFile, json!({"file": CLOCK_PATH, "to": A_PATH}));
    let missing = room.refusal_of(
        Tool::RenameFile,
        json!({"file": "src/missing.rs", "to": "src/other.rs"}),
    );
    let not_an_id = room.refusal_of(
        Tool::DeleteFile,
        json!({"file": CLOCK_PATH, "node": "the file"}),
    );
    let no_node = room.refusal_of(Tool::DeleteNode, json!({"file": CLOCK_PATH}));
    let no_target = room.refusal_of(Tool::RenameFile, json!({"file": CLOCK_PATH}));

    assert_eq!(
        inside,
        "that node is inside tests/clock.rs. To delete the node, use `delete_node`; to delete \
         the file, give its own node: call `nodes` with kind `file`."
    );
    assert_eq!(
        beside_the_root,
        "nothing can be put beside a file's root, or deleted in its place. Give a node inside it; \
         to change the whole file, replace the file's own node; to delete the file, use \
         `delete_file`."
    );
    assert_eq!(
        shared,
        "the node shares its line with other code. Replace the node around it, \
         59@f5742195.64daec3f, instead."
    );
    assert_eq!(
        there,
        "there is already a file at src/platform/adapters/fixed_clock.rs."
    );
    assert_eq!(missing, "no such file: src/missing.rs.");
    assert_eq!(
        not_an_id,
        "`the file` is not a node id. Copy one from `nodes`, such as 106@5613ed51.76887934."
    );
    assert_eq!(no_node, "`delete_node` needs `node`.");
    assert_eq!(no_target, "`rename_file` needs `to`.");
}

#[test]
fn a_changed_node_and_a_disk_that_moved_are_refused_in_words() {
    let room = room();
    room.text_of(
        Tool::ReplaceNode,
        json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED}),
    );
    let root = root_id_of(&room, A_PATH);

    let changed = room.refusal_of(Tool::DeleteNode, json!({"file": A_PATH, "node": NOW_ID}));
    room.disk.write(A_PATH, &VERSION_D);
    let moved_delete = room.refusal_of(Tool::DeleteFile, json!({"file": A_PATH, "node": root}));
    let moved_rename = room.refusal_of(
        Tool::RenameFile,
        json!({"file": A_PATH, "to": "src/other.rs"}),
    );

    assert_eq!(
        changed,
        format!(
            "the node changed since you read it. It is now:\n\
             106@82d8e9cc.89d5d34a  lines 35-38\n{NOW_COMMENTED}"
        )
    );
    let moved = format!(
        "{A_PATH} changed on disk since it was opened, so nothing was done. Only the person \
         can settle this, with `sorcerer-ide discard {A_PATH}`."
    );
    assert_eq!(moved_delete, moved);
    assert_eq!(moved_rename, moved);
}

#[test]
fn a_delete_that_breaks_the_parse_is_refused() {
    let room = room();
    room.disk
        .write("src/sum.rs", "fn a() -> u8 {\n    1 +\n        2\n}\n");
    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": "src/sum.rs", "kind": "integer_literal"}),
    );
    let second = listed
        .lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();

    let refused = room.refusal_of(
        Tool::DeleteNode,
        json!({"file": "src/sum.rs", "node": second}),
    );

    assert_eq!(
        refused,
        "the change would leave the file with a parse error. Nothing was changed. If the text has \
         several lines, check that every later line carries the indent it is to have in the file."
    );
}

#[test]
fn a_yaml_edit_that_changes_a_node_beside_it_says_so_and_names_the_way_out() {
    let room = room();
    room.disk.write(
        "a.yaml",
        "a:\n  run: |\n    echo a\n# off\n    # X: 1\nb: 1\n",
    );
    let listed = room.text_of(Tool::Nodes, json!({"file": "a.yaml", "kind": "comment"}));
    let off = listed
        .lines()
        .find(|line| line.ends_with("# off"))
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();

    let refused = room.refusal_of(Tool::DeleteNode, json!({"file": "a.yaml", "node": off}));

    assert!(
        refused.starts_with("the change would make a line beside it part of another node, "),
        "{refused}"
    );
    assert!(
        refused.ends_with(", and change its value. Replace a node around both instead."),
        "{refused}"
    );
}

#[test]
fn yaml_that_would_land_elsewhere_says_where_its_lines_go() {
    let room = room();
    let before = "jobs:\n  build:\n    steps:\n      - name: b\n  test: 1\n";
    room.disk.write("ci.yml", before);
    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": "ci.yml", "kind": "block_sequence_item"}),
    );
    let item = listed.lines().next().unwrap();
    let item = item.split_whitespace().next().unwrap();
    let insert = |text: &str| json!({"file": "ci.yml", "after": item, "text": text});

    let refused = room.refusal_of(Tool::InsertNode, insert("- name: c\n  run: z"));

    assert_eq!(
        refused,
        "part of the text would land outside the place you gave: in this file the indent of a line \
         says what it is part of. The first line starts at column 7; give every later line the \
         indent it is to have in the file. If a line belongs where it would land, replace a \
         node around the place instead. If the first line itself belongs elsewhere, \
         put the text beside a node that it is to stand with."
    );
    room.text_of(Tool::InsertNode, insert("- name: c\n        run: z"));
}

#[test]
fn one_line_of_yaml_that_would_land_elsewhere_is_told_of_that_line() {
    let room = room();
    room.disk.write("ci.yml", "- name: b\n  env:\n");
    let listed = room.text_of(
        Tool::Nodes,
        json!({"file": "ci.yml", "kind": "block_mapping_pair", "lines": [2, 2]}),
    );
    let env = listed.lines().next().unwrap();
    let env = env.split_whitespace().next().unwrap();

    let refused = room.refusal_of(
        Tool::InsertNode,
        json!({"file": "ci.yml", "after": env, "text": "- name: c"}),
    );

    assert_eq!(
        refused,
        "the text would land outside the place you gave: in this file the indent of a line says \
         what it is part of, and at column 3 this line would be part of another node, or take in \
         the lines below it. Put it beside a node that it is to stand with, or replace a node \
         around the place."
    );
}
