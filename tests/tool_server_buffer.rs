//! `tool_server`: `blocks`, `add_blocks` and `remove_blocks`, by which an agent shows code to the person. Most tests are
//! over version A of `fixed_clock.rs`, and the person's buffer has its `at` as block 1.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sorcerer_ide::agents::Grant;
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, add_block};
use sorcerer_ide::documents::commands::note_cursor::note_cursor;
use sorcerer_ide::documents::commands::open_document::open_document;
use sorcerer_ide::documents::commands::open_window::open_window;
use sorcerer_ide::documents::{BlockNumber, CursorOfAWindow, DocumentName, Place};
use sorcerer_ide::tool_server::Tool;
use sorcerer_ide::tool_server::commands::call_tool::{CallToolRequest, ToolAnswer, call_tool};
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::workspace::SessionNumber;
use support::blocks_core::OLD_NOTES as NOTES;
use support::document_core::{Core, FN_AT, file};
use support::{A_PATH, MovedClock, NOW_COMMENTED, VERSION_A, definitions_nobody_reads};

const NOW_ID: &str = "106@5613ed51.76887934";
const LIST: &str = "times.txt";

struct Room {
    server: ToolServer,
    core: Core,
    session: SessionNumber,
}

/// A session that said no name and may call every tool.
fn room() -> Room {
    room_granting(&Tool::ALL.map(Tool::name))
}

fn room_granting(tools: &[&str]) -> Room {
    let core = Core::over(A_PATH, VERSION_A);
    core.disk.write(LIST, "two\n");
    core.disk.write(NOTES, "a thought\n");
    core.add(A_PATH, FN_AT);
    let agents = Arc::new(Agents::in_memory(Arc::new(MovedClock::at_seconds(1_000))));
    let may_call = Grant::of(tools.iter().copied());
    let session = open_session(&agents, &OpenSessionRequest { may_call });
    let server = ToolServer::in_memory(
        Arc::clone(&core.workspace),
        agents,
        definitions_nobody_reads(&core.workspace),
        Arc::clone(&core.documents),
    );
    Room {
        server,
        core,
        session,
    }
}

impl Room {
    fn call(&self, tool: Tool, arguments: Value) -> ToolAnswer {
        let Value::Object(arguments) = arguments else {
            panic!("a test gives the arguments as an object");
        };
        let session = self.session;
        let request = CallToolRequest {
            session,
            tool,
            arguments,
        };
        call_tool(&self.server, &request)
    }

    fn text_of(&self, tool: Tool, arguments: Value) -> String {
        let answer = self.call(tool, arguments);
        assert!(!answer.refused, "refused: {}", answer.text);
        assert_eq!(answer.events, []);
        answer.text
    }

    fn refusal_of(&self, tool: Tool, arguments: Value) -> String {
        let answer = self.call(tool, arguments);
        assert!(answer.refused, "not refused: {}", answer.text);
        answer.text
    }

    fn shows(&self, blocks: Value) -> String {
        self.text_of(Tool::AddBlocks, json!({"blocks": blocks}))
    }

    /// The person has the whole of their notes in `document`.
    fn has_the_notes_in(&self, document: DocumentName) {
        open_document(&self.core.documents, &document).unwrap();
        let request = AddBlockRequest {
            document,
            file: file(NOTES),
            node: None,
            at: None,
            place: Place::Bottom,
        };
        add_block(&self.core.documents, &request).unwrap();
    }

    /// The buffer has block 2, of which the agent is not to know. Block 1 is all that it is told of.
    fn refuses_block_2_as_one_that_is_not_there(&self) {
        let refused = self.refusal_of(Tool::RemoveBlocks, json!({"blocks": [2]}));
        assert_eq!(
            refused,
            "not taken out: the document has no block 2. List the buffer with `blocks`.\nThe buffer has 1 block."
        );
    }
}

fn now_because(why: &str) -> Value {
    json!({"file": A_PATH, "node": NOW_ID, "why": why})
}

#[test]
fn a_definition_and_a_whole_file_are_shown_below_the_rest() {
    let room = room();

    let text = room.shows(json!([
        now_because("reads the time"),
        {"file": LIST, "node": "", "why": "lists them"},
    ]));

    assert_eq!(
        text,
        format!(
            "block 2  {A_PATH}  lines 35-37: added\nblock 3  {LIST}  lines 1-1: added\nThe buffer has 3 blocks."
        )
    );
    assert_eq!(room.core.order(), [1, 2, 3]);
}

#[test]
fn blocks_lists_the_buffer_with_who_and_why() {
    let room = room();
    room.shows(json!([now_because("reads the time")]));
    room.core.type_in(2, 0..0, "// c\n");

    let listed = room.text_of(Tool::Blocks, json!({}));

    let rows: Vec<&str> = listed.lines().collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].starts_with(&format!("block 1  {A_PATH}  lines ")));
    assert!(rows[0].ends_with(&format!("function_item {FN_AT}  unsaved")));
    assert!(
        rows[1].ends_with(
            "function_item fn now(&self) -> SystemTime {  unsaved  session 1: reads the time"
        ),
        "{}",
        rows[1]
    );
}

#[test]
fn an_empty_buffer_is_said_to_be_empty() {
    let room = room();
    room.core.take_out(1);
    assert_eq!(
        room.text_of(Tool::Blocks, json!({})),
        "the buffer is empty."
    );
}

#[test]
fn each_is_answered_for_itself_and_the_call_is_no_error_while_one_was_added() {
    let room = room();
    room.core.disk.write(".env", "a secret\n");
    room.core.disk.ignore(".env");

    let text = room.shows(json!([
        {"file": ".env", "why": "has the settings"},
        {"file": "src/nothing.rs", "why": "is not there"},
        {"file": "../out.rs", "why": "is outside"},
        {"file": A_PATH, "node": "106", "why": "has no whole id"},
        {"file": A_PATH, "node": "106@00000000.00000000", "why": "was never read"},
        {"file": A_PATH, "node": NOW_ID, "why": " \n "},
        now_because("reads the time"),
        now_because("reads it again"),
        {"file": A_PATH, "why": "holds the clock"},
    ]));

    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows.len(), 10, "{text}");
    assert_eq!(
        rows[0],
        ".env: not added: Git ignores it, and an agent shows no such file."
    );
    assert!(rows[1].starts_with("src/nothing.rs: not added: no such file"));
    assert!(rows[2].contains("not a path inside the repository"));
    assert!(rows[3].contains("node 106: not added: that is not a node id. Copy one from"));
    assert!(
        rows[4].ends_with("Read it again with `nodes` or `find`."),
        "{text}"
    );
    assert!(rows[5].ends_with("Say in a few words why the person should read it."));
    assert_eq!(rows[6], format!("block 2  {A_PATH}  lines 35-37: added"));
    assert_eq!(
        rows[7],
        format!("block 2  {A_PATH}  lines 35-37: shown already, nothing was added")
    );
    assert!(
        rows[8].contains("block 1, function_item `pub fn at("),
        "{text}"
    );
    assert!(
        rows[8].ends_with("and it stays. Name the other definitions in them one by one instead.")
    );
    assert_eq!(rows[9], "The buffer has 2 blocks.");
}

/// The workspace holds each file that it has opened from then on, so the rules of Git are asked first.
#[test]
fn a_file_that_git_ignores_is_never_read() {
    let room = room();
    room.core.disk.write("target/out.rs", "fn made() {}\n");
    room.core.disk.ignore("target");

    let blocks = json!([{"file": "target/out.rs", "why": "was made"}]);
    let text = room.refusal_of(Tool::AddBlocks, json!({"blocks": blocks}));

    assert!(text.contains("Git ignores it"), "{text}");
    assert_eq!(room.core.disk.reads_of("target/out.rs"), 0);
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn a_why_that_is_cut_is_said() {
    let room = room();
    let text = room.shows(json!([now_because("reads the time\nand more")]));
    assert!(
        text.contains("added. Its `why` was cut to the first line and 120 characters"),
        "{text}"
    );
}

#[test]
fn a_call_that_names_none_or_too_many_does_nothing() {
    let room = room();
    let many: Vec<Value> = (0..21).map(|_| now_because("reads the time")).collect();
    let some_with_no_why: Vec<Value> = (0..25)
        .map(|at| now_because(if at < 6 { " " } else { "reads the time" }))
        .collect();
    let numbers: Vec<u64> = (1..=21).collect();
    let too_many = "name 1 to 20 in one call. Nothing was done.";
    let none = "`blocks` is empty: name at least one.";
    for (tool, blocks, said) in [
        (Tool::AddBlocks, json!([]), none),
        (Tool::AddBlocks, json!(many), too_many),
        (Tool::AddBlocks, json!(some_with_no_why), too_many),
        (Tool::RemoveBlocks, json!([]), none),
        (Tool::RemoveBlocks, json!(numbers), too_many),
    ] {
        assert_eq!(room.refusal_of(tool, json!({"blocks": blocks})), said);
    }
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn arguments_of_another_shape_say_the_shape() {
    let room = room();
    for blocks in [
        json!("src/a.rs"),
        json!(["src/a.rs"]),
        json!([{"file": A_PATH}]),
        json!([{"file": A_PATH, "why": 3}]),
        json!([{"file": A_PATH, "why": "x", "place": "top"}]),
    ] {
        let text = room.refusal_of(Tool::AddBlocks, json!({"blocks": blocks}));
        assert!(text.contains("must be a list such as"), "{text}");
    }
    for blocks in [json!(1), json!(["1"]), json!([-1]), json!([1.5])] {
        let text = room.refusal_of(Tool::RemoveBlocks, json!({"blocks": blocks}));
        assert!(text.contains("list of block numbers"), "{text}");
    }
    for tool in [Tool::AddBlocks, Tool::RemoveBlocks] {
        assert_eq!(
            room.refusal_of(tool, json!({})),
            format!("`{}` needs `blocks`.", tool.name())
        );
    }
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn remove_blocks_takes_out_by_number_and_says_of_unsaved_edits() {
    let room = room();
    room.shows(json!([now_because("reads the time"), {"file": LIST, "why": "lists them"}]));
    room.core.type_in(2, 0..0, "// c\n");
    let typed = room.core.text(A_PATH);

    let text = room.text_of(Tool::RemoveBlocks, json!({"blocks": [2, 9, 3, 2]}));

    assert_eq!(
        text,
        format!(
            "block 2  {A_PATH}: taken out. The file has unsaved edits, and they are kept\nnot taken out: the document has \
             no block 9. List the buffer with `blocks`.\nblock 3  {LIST}: taken out\nThe buffer has 1 block."
        )
    );
    assert_eq!(room.core.order(), [1]);
    assert_eq!(room.core.text(A_PATH), typed);
    room.refusal_of(Tool::RemoveBlocks, json!({"blocks": [9]}));
}

#[test]
fn one_undo_shows_again_what_an_agent_took_out() {
    let room = room();
    room.core.add(LIST, "file");
    room.text_of(Tool::RemoveBlocks, json!({"blocks": [1]}));
    room.text_of(Tool::RemoveBlocks, json!({"blocks": [2]}));
    assert!(room.core.order().is_empty());

    room.core.undo();

    assert_eq!(room.core.order(), [1, 2]);
}

/// While a window has not told where its cursor is, it may be in any of the blocks.
#[test]
fn the_block_of_a_person_s_cursor_stays_and_the_agent_goes_on() {
    let room = room();
    room.core.add(LIST, "file");
    let main = DocumentName::main();
    let window = open_window(&room.core.documents, &main);

    let text = room.refusal_of(Tool::RemoveBlocks, json!({"blocks": [1]}));
    assert_eq!(
        text,
        "not taken out: a person's cursor may be in block 1: a window has not told where it is. It stays: go on without \
         that.\nThe buffer has 2 blocks."
    );

    let cursor = CursorOfAWindow::In(BlockNumber(1));
    note_cursor(&room.core.documents, &main, window, cursor).unwrap();
    let text = room.text_of(Tool::RemoveBlocks, json!({"blocks": [1, 2]}));
    assert_eq!(
        text,
        format!(
            "not taken out: a person's cursor is in block 1. It stays: go on without that.\nblock 2  {LIST}: taken out\n\
             The buffer has 1 block."
        )
    );
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn a_session_without_the_tool_may_not_call_it() {
    let room = room_granting(&["blocks"]);
    let blocks = json!([now_because("reads the time")]);
    let text = room.refusal_of(Tool::AddBlocks, json!({"blocks": blocks}));
    assert_eq!(text, "this session may not call `add_blocks`.");
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn an_agent_of_a_question_takes_no_block_out() {
    let room = room_granting(&Tool::READING.map(Tool::name));
    let text = room.refusal_of(Tool::RemoveBlocks, json!({"blocks": [1]}));
    assert_eq!(text, "this session may not call `remove_blocks`.");
    assert_eq!(room.core.order(), [1]);
}

#[test]
fn an_agent_with_these_three_and_the_reading_tools_changes_no_file() {
    let mut tools = Tool::READING.map(Tool::name).to_vec();
    tools.push("remove_blocks");
    let room = room_granting(&tools);
    room.core.announced.take();

    room.shows(json!([now_because("reads the time")]));
    room.text_of(Tool::Blocks, json!({}));
    room.text_of(Tool::RemoveBlocks, json!({"blocks": [1, 2]}));
    let change = json!({"file": A_PATH, "node": NOW_ID, "text": NOW_COMMENTED});
    room.refusal_of(Tool::ReplaceNode, change);

    assert_eq!(room.core.announced.take(), []);
    assert_eq!(room.core.text(A_PATH), VERSION_A);
}

/// The document of the notes is the person's: nothing that an agent calls names it or a block of it.
#[test]
fn the_document_of_the_notes_is_out_of_reach() {
    let room = room();
    let notes = DocumentName::new("notes").unwrap();
    room.has_the_notes_in(notes.clone());

    assert!(!room.text_of(Tool::Blocks, json!({})).contains("notes"));
    room.refusal_of(Tool::Blocks, json!({"document": "notes"}));
    room.refusal_of(
        Tool::RemoveBlocks,
        json!({"document": "notes", "blocks": [1]}),
    );
    room.text_of(Tool::RemoveBlocks, json!({"blocks": [1]}));

    let kept = open_document(&room.core.documents, &notes).unwrap();
    assert_eq!(kept.blocks.len(), 1);
}

/// A person may have their notes among the code too. That block is not the agent's to see either.
#[test]
fn a_block_of_the_notes_in_the_buffer_is_neither_told_nor_taken_out() {
    let room = room();
    room.has_the_notes_in(DocumentName::main());

    let listed = room.text_of(Tool::Blocks, json!({}));
    assert_eq!(listed.lines().count(), 1, "{listed}");
    room.refuses_block_2_as_one_that_is_not_there();
    let text = room.shows(json!([now_because("reads the time")]));
    assert!(text.ends_with("The buffer has 2 blocks."), "{text}");
    let blocks = json!([{"file": NOTES, "why": "has the thought"}]);
    room.refusal_of(Tool::AddBlocks, json!({"blocks": blocks}));
    assert_eq!(room.core.order(), [1, 2, 3]);
}

/// The person may look at such a file, and an agent is given none of it. The rules are those of the path, so a new file
/// that nobody saved counts too.
#[test]
fn a_block_of_a_file_that_git_ignores_is_neither_told_nor_taken_out() {
    let room = room();
    room.core.disk.write(".env", "a secret\n");
    room.core.disk.ignore(".env");
    room.core.add(".env", "file");

    let listed = room.text_of(Tool::Blocks, json!({}));
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(!listed.contains("secret") && !listed.contains(".env"));
    room.refuses_block_2_as_one_that_is_not_there();
    let text = room.shows(json!([now_because("reads the time")]));
    assert!(text.ends_with("The buffer has 2 blocks."), "{text}");
    assert_eq!(room.core.order(), [1, 2, 3]);
}

/// Nor does the answer say so where the person is in that block, or where nobody knows where they are.
#[test]
fn no_refusal_tells_that_the_person_is_in_a_block_that_git_ignores() {
    let room = room();
    room.core.disk.write(".env", "a secret\n");
    room.core.disk.ignore(".env");
    room.core.add(".env", "file");
    let main = DocumentName::main();
    let window = open_window(&room.core.documents, &main);
    room.refuses_block_2_as_one_that_is_not_there();

    let cursor = CursorOfAWindow::In(BlockNumber(2));
    note_cursor(&room.core.documents, &main, window, cursor).unwrap();

    room.refuses_block_2_as_one_that_is_not_there();
}

#[test]
fn where_the_rules_of_git_cannot_be_told_no_block_is_told_or_taken_out() {
    let room = room();
    room.core.disk.lose_the_rules_of_git();
    let listed = room.text_of(Tool::Blocks, json!({}));
    assert_eq!(listed, "the buffer is empty.");
    room.refusal_of(Tool::RemoveBlocks, json!({"blocks": [1]}));
    assert_eq!(room.core.order(), [1]);
}
