//! An agent that was started in the editor changes nothing in the code buffer. What it offers is on the block that asked, and
//! the person has it shown.

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::{Claimed, Grant};
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::main::TestStore;
use sorcerer_ide::documents::{AskingState, BlockNumber, DocumentName, Offered, RoleKind};
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::show_offered_here::show_offered_here;
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::notes::{NotesRefusal, ToMake};
use sorcerer_ide::tool_server::Tool;
use sorcerer_ide::tool_server::commands::call_tool::{CallToolRequest, ToolAnswer, call_tool};
use sorcerer_ide::tool_server::main::ToolServer;
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::blocks_core::{BlocksCore, notes_document};
use support::flat_core::in_short;
use support::task_core::answers;
use support::{A_PATH, VERSION_A, definitions_nobody_reads};

const NOW_ID: &str = "106@5613ed51.76887934";
const IT_IS_OFFERED: &str = "offered: the person sees them when they want to";

/// The task `do it`, block 1, and the text `later`, block 2. The code buffer has two blocks.
fn with_a_task() -> BlocksCore {
    let core = BlocksCore::with_old_notes("- [ ] do it\nlater\n");
    core.opens();
    core
}

/// The agent of `block` is at work, in the session given.
fn gives(core: &BlocksCore, block: u64, program: usize) -> SessionNumber {
    give_block(&core.notes, BlockNumber(block)).unwrap();
    let agents = &core.tasks.agents;
    let may_call = Grant::of(Tool::ALL.map(Tool::name));
    let session = open_session(agents, &OpenSessionRequest { may_call });
    let ticket = core.tasks.ticket_of(program);
    let claimed = claim_session(agents, &ClaimSessionRequest { session, ticket });
    assert_eq!(claimed, Claimed::Yes);
    session
}

fn calls(core: &BlocksCore, session: SessionNumber, tool: Tool, blocks: Value) -> ToolAnswer {
    let server = ToolServer::in_memory(
        Arc::clone(&core.tasks.core.workspace),
        Arc::clone(&core.tasks.agents),
        definitions_nobody_reads(&core.tasks.core.workspace),
        Arc::clone(&core.tasks.core.documents),
    );
    let Value::Object(arguments) = json!({ "blocks": blocks }) else {
        unreachable!("it is an object");
    };
    let request = CallToolRequest {
        session,
        tool,
        arguments,
    };
    call_tool(&server, &request)
}

fn whole(path: &str) -> Value {
    json!({"file": path, "why": "holds it"})
}

fn now() -> Value {
    json!({"file": A_PATH, "node": NOW_ID, "why": "reads the time"})
}

fn ends(core: &BlocksCore, program: usize) {
    core.tasks.programs.ends(program);
    core.follows();
    write_answers(&core.notes);
}

fn says_and_ends(core: &BlocksCore, program: usize) {
    core.tasks.programs.prints(program, answers("I did it."));
    ends(core, program);
}

fn asked(core: &BlocksCore, block: u64) -> (AskingState, Vec<Offered>) {
    let blocks = core.blocks();
    let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
    match &block.role.as_ref().unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => {
            (asking.state.clone(), asking.offered.clone())
        }
        other => panic!("{other:?} asks for nothing"),
    }
}

fn files_offered(core: &BlocksCore, block: u64) -> Vec<String> {
    let offered = asked(core, block).1.into_iter();
    offered.map(|it| it.file.to_string()).collect()
}

#[test]
fn what_an_agent_of_the_editor_adds_is_offered_and_not_shown() {
    let core = with_a_task();
    let before = core.tasks.core.blocks();
    let session = gives(&core, 1, 0);

    let answer = calls(&core, session, Tool::AddBlocks, json!([now()]));

    assert!(!answer.refused);
    assert_eq!(
        answer.text,
        format!("{A_PATH}  lines 35-37: offered\n{IT_IS_OFFERED}")
    );
    assert_eq!(core.tasks.core.blocks(), before);
    assert_eq!(files_offered(&core, 1), [""; 0], "it is at work yet");
    says_and_ends(&core, 0);
    assert_eq!(files_offered(&core, 1), [A_PATH]);
    assert_eq!(core.tasks.core.blocks(), before);
}

/// Each place once, never one that Git ignores, and what is left out is said.
#[test]
fn the_reply_says_what_was_not_offered() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);
    let disk = &core.tasks.core.disk;
    disk.write(".env", "a secret\n");
    disk.ignore(".env");
    for number in 0..20 {
        disk.write(&format!("src/{number}.txt"), "a\n");
    }

    let text = calls(
        &core,
        session,
        Tool::AddBlocks,
        json!([now(), now(), whole(".env"), whole("src/nothing.rs")]),
    )
    .text;
    let many: Vec<Value> = (0..20)
        .map(|number| whole(&format!("src/{number}.txt")))
        .collect();
    let of_many = calls(&core, session, Tool::AddBlocks, json!(many)).text;

    let rows: Vec<&str> = text.lines().collect();
    assert_eq!(rows[0], format!("{A_PATH}  lines 35-37: offered"));
    assert_eq!(rows[1], format!("{A_PATH}  lines 35-37: offered already"));
    assert_eq!(
        rows[2],
        ".env: not offered: Git ignores it, and an agent shows no such file."
    );
    assert!(
        rows[3].starts_with("src/nothing.rs: not offered: no such file"),
        "{text}"
    );
    assert_eq!(rows[4], IT_IS_OFFERED);
    let rows: Vec<&str> = of_many.lines().collect();
    assert_eq!(rows[18], "src/18.txt  lines 1-1: offered");
    assert_eq!(
        rows[19],
        "src/19.txt: not offered: 20 places are offered already, and that is the most."
    );
    says_and_ends(&core, 0);
    assert_eq!(files_offered(&core, 1).len(), 20);
}

#[test]
fn a_call_of_which_nothing_is_offered_is_refused() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);
    let too_many: Vec<Value> = (0..21).map(|_| now()).collect();

    let nothing = calls(
        &core,
        session,
        Tool::AddBlocks,
        json!([whole("src/nothing.rs")]),
    );
    let too_many = calls(&core, session, Tool::AddBlocks, json!(too_many));

    assert!(nothing.refused && !nothing.text.contains(IT_IS_OFFERED));
    assert!(too_many.refused);
    assert_eq!(too_many.text, "name 1 to 20 in one call. Nothing was done.");
}

#[test]
fn an_agent_of_the_editor_takes_no_block_out() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);

    let answer = calls(&core, session, Tool::RemoveBlocks, json!([1]));

    assert!(answer.refused);
    assert_eq!(
        answer.text,
        "only the person takes blocks out of their buffer. It stays: go on without that."
    );
    assert_eq!(core.tasks.core.order(), [1, 2]);
}

#[test]
fn what_a_failed_task_offered_is_there_too() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);
    calls(&core, session, Tool::AddBlocks, json!([now()]));

    ends(&core, 0);

    assert!(matches!(asked(&core, 1).0, AskingState::Failed { .. }));
    assert_eq!(files_offered(&core, 1), [A_PATH]);
}

#[test]
fn a_task_that_is_given_again_has_offered_nothing_yet() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);
    calls(&core, session, Tool::AddBlocks, json!([now()]));
    ends(&core, 0);

    gives(&core, 1, 1);

    assert_eq!(files_offered(&core, 1), [""; 0]);
}

#[test]
fn it_is_shown_from_the_task_and_from_its_answer() {
    let core = with_a_task();
    let session = gives(&core, 1, 0);
    core.tasks.core.take_all_out();
    calls(&core, session, Tool::AddBlocks, json!([now()]));
    says_and_ends(&core, 0);
    let all: Vec<String> = core.blocks().iter().map(in_short).collect();
    assert_eq!(all, ["1 task", "3 answer/1", "2 text"]);

    let of_the_task = show_offered_here(&core.notes, BlockNumber(1)).unwrap();
    let of_the_answer = show_offered_here(&core.notes, BlockNumber(3)).unwrap();

    assert_eq!(
        (of_the_task.first.unwrap().block, of_the_task.gone),
        (BlockNumber(3), 0)
    );
    assert_eq!(of_the_answer, of_the_task);
    assert_eq!(core.tasks.core.order(), [3]);
    let brought = core.tasks.core.block(3).brought.unwrap();
    assert_eq!(brought.name, "task 1  do it");
}

#[test]
fn where_nothing_was_offered_that_is_said() {
    let core = with_a_task();
    for block in [1, 2] {
        let refused = show_offered_here(&core.notes, BlockNumber(block));
        assert_eq!(refused, Err(NotesRefusal::NothingOffered));
    }
}

#[test]
fn the_next_start_has_what_was_offered() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.tasks.core.disk.write(A_PATH, VERSION_A);
    first.opens();
    let what = ToMake::AQuestion;
    make_here(&first.notes, &MakeHereRequest { at: None, what }).unwrap();
    first.types(1, "which clock?");
    let session = gives(&first, 1, 0);
    calls(
        &first,
        session,
        Tool::AddBlocks,
        json!([now(), whole(A_PATH)]),
    );
    says_and_ends(&first, 0);
    save_document(first.documents(), &notes_document(), Author::Person).unwrap();
    first.follows();
    let before = asked(&first, 1).1;

    let next = BlocksCore::not_started(&store);
    for path in [
        A_PATH,
        ".sorcerer-ide/blocks/1.md",
        ".sorcerer-ide/blocks/2.md",
    ] {
        let kept = first.tasks.core.disk.read(path).unwrap();
        next.tasks.core.disk.write(path, &kept);
    }
    next.starts();

    assert_eq!(asked(&next, 1).1, before);
    assert_eq!(before.len(), 2);
    let shown = show_offered_here(&next.notes, BlockNumber(1)).unwrap();
    assert!(shown.first.is_some());
    let main = next.tasks.core.blocks();
    assert_eq!(main.len(), 1, "{}", DocumentName::main());
}
