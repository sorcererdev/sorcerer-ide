//! The notes on the wire: opening them, making a block there and giving one to an agent. The test itself passes on what the
//! core told, as the threads of the program do.

mod support;

use serde_json::json;
use sorcerer_ide::documents::AgentNamed;
use sorcerer_ide::documents::commands::offer_blocks::{OfferBlocksRequest, offer_blocks};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::tell_the_ends::tell_the_ends;
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireDirection, WirePlaceShown, WireRefusal,
    WireTask, WireToMake,
};
use support::A_PATH;
use support::document_core::{FN_NOW, block_to_add};
use support::task_core::{answers, connects, ticket_of};
use support::watched_core::{WatchedCore, next};

const NOTES: &str = "notes";

fn ok(core: &WatchedCore, request: Request) -> Answer {
    match answer(&core.protocol, request) {
        Reply::Ok(answer) => answer,
        Reply::Refused(refusal) => panic!("refused: {refusal:?}"),
    }
}

fn refused(core: &WatchedCore, request: Request) -> WireRefusal {
    match answer(&core.protocol, request) {
        Reply::Refused(refusal) => refusal,
        Reply::Ok(answer) => panic!("expected a refusal, got {answer:?}"),
    }
}

/// The notes as a window reads them.
fn blocks(core: &WatchedCore) -> Vec<WireBlock> {
    let document = NOTES.to_string();
    match ok(core, Request::DocumentText { document }) {
        Answer::Document(document) => document.blocks,
        other => panic!("expected the notes, got {other:?}"),
    }
}

/// Each block as its number, its kind and its state, such as `1 question done`.
fn in_short(blocks: &[WireBlock]) -> Vec<String> {
    let in_short = |block: &WireBlock| {
        let role = block.role.as_ref().unwrap();
        let state = role.state.as_deref().unwrap_or_default();
        let text = format!("{} {} {state}", block.number, role.kind);
        text.trim_end().to_string()
    };
    blocks.iter().map(in_short).collect()
}

/// The agent of the first task connects, answers with `words` and is gone.
fn is_answered(core: &WatchedCore, words: &str) {
    connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    core.programs.prints(0, answers(words));
    core.programs.ends(0);
    core.pass_on();
    tell_the_ends(&core.protocol);
}

fn make(core: &WatchedCore, at: Option<u64>, what: WireToMake) -> WireBlock {
    match ok(core, Request::MakeBlockHere { at, what }) {
        Answer::BlockAdded { block, .. } => block,
        other => panic!("expected the block, got {other:?}"),
    }
}

/// Opens the notes and begins the first text, block 1, which is empty.
fn begin_the_notes(core: &WatchedCore) -> WireBlock {
    ok(core, Request::OpenFlatNotes);
    make(core, None, WireToMake::AText)
}

fn types(core: &WatchedCore, block: &WireBlock, text: &str) {
    let edit = json!({"block": block.number, "version": block.version, "last_change": block.last_change,
        "finding": block.finding, "range": [0, 0], "text": text});
    let edits = vec![serde_json::from_value(edit).unwrap()];
    let document = NOTES.to_string();
    let group = None;
    ok(
        core,
        Request::TypeInBlocks {
            document,
            edits,
            group,
        },
    );
    core.pass_on();
}

fn gives(core: &WatchedCore, block: u64) -> WireTask {
    match ok(core, Request::GiveBlock { block }) {
        Answer::TaskGiven { task } => task,
        other => panic!("expected the task, got {other:?}"),
    }
}

/// The next list of blocks that `watched` is told of.
fn list_told(watched: &Watched) -> (Vec<u64>, Vec<WireBlock>) {
    loop {
        if let Message::Push(Push::BlocksChanged { order, blocks, .. }) = next(watched) {
            return (order, blocks);
        }
    }
}

#[test]
fn the_requests_in_json() {
    let what = WireToMake::AQuestion;
    let requests = [
        (Request::OpenFlatNotes, json!({"ask": "open_flat_notes"})),
        (Request::OpenNoteBlocks, json!({"ask": "open_note_blocks"})),
        (Request::SaveNotes, json!({"ask": "save_notes"})),
        (
            Request::MakeBlockHere { at: Some(3), what },
            json!({"ask": "make_block_here", "at": 3, "what": "a_question"}),
        ),
        (
            Request::MakeBlockHere {
                at: None,
                what: WireToMake::AText,
            },
            json!({"ask": "make_block_here", "at": null, "what": "a_text"}),
        ),
        (
            Request::PutCodeHere {
                at: Some(3),
                file: A_PATH.to_string(),
                node: None,
                byte: None,
            },
            json!({"ask": "put_code_here", "at": 3, "file": A_PATH, "node": null, "byte": null}),
        ),
        (
            Request::ShowOffered { block: 4 },
            json!({"ask": "show_offered", "block": 4}),
        ),
        (
            Request::GiveBlock { block: 3 },
            json!({"ask": "give_block", "block": 3}),
        ),
        (
            moves(3, WireDirection::Up),
            json!({"ask": "move_block", "document": "notes", "block": 3, "to": "up"}),
        ),
        (
            closes(3, true),
            json!({"ask": "close_block", "document": "notes", "block": 3, "closed": true}),
        ),
    ];
    for (request, expected) in requests {
        assert_eq!(serde_json::to_value(&request).unwrap(), expected);
        let read: Request = serde_json::from_value(expected).unwrap();
        assert_eq!(read, request);
    }
}

#[test]
fn a_window_that_watches_first_is_told_of_the_first_text() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        let watched = core.watching(NOTES);

        assert_eq!(ok(&core, Request::OpenFlatNotes), Answer::NoteBlocksOpen);
        make(&core, None, WireToMake::AText);

        let (order, told) = list_told(&watched);
        assert_eq!(order, [1]);
        assert_eq!(in_short(&told), ["1 text"]);
    });
}

#[test]
fn a_block_is_made_where_the_cursor_is_and_told_of() {
    let core = with_a_question_between_texts();
    core.while_serving(|| {
        let watched = core.watching(NOTES);

        let made = make(&core, Some(1), WireToMake::AQuestion);

        assert_eq!(made.number, 4);
        assert_eq!(list_told(&watched).0, [1, 4, 2, 3]);
    });
}

#[test]
fn a_question_is_given_and_its_answer_is_there_with_the_news_of_the_task() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        ok(&core, Request::OpenFlatNotes);
        let question = make(&core, Some(1), WireToMake::AQuestion);
        types(&core, &question, "which clock?");

        let task = gives(&core, question.number);

        assert_eq!((task.noted, task.in_block), (true, Some(question.number)));
        assert_eq!(in_short(&blocks(&core)), ["1 question at_work"]);

        is_answered(&core, "the steady one");

        let now = blocks(&core);
        assert_eq!(in_short(&now), ["1 question done", "2 answer"]);
        assert_eq!(now[1].text, "the steady one\n");
        assert_eq!(now[1].role.as_ref().unwrap().of, Some(1));
    });
}

/// The question was away while its agent worked. The undo that shows it does not say that an agent is at work.
#[test]
fn an_undo_that_brings_a_question_back_brings_its_answer() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        let text = begin_the_notes(&core);
        types(&core, &text, "the clock\n");
        let question = make(&core, Some(1), WireToMake::AQuestion);
        types(&core, &question, "which clock?");
        gives(&core, question.number);
        let document = NOTES.to_string();
        let block = question.number;
        ok(&core, Request::RemoveBlock { document, block });
        is_answered(&core, "the steady one");

        let document = NOTES.to_string();
        ok(&core, Request::Undo { document });

        let expected = ["1 text", "2 question done", "3 answer"];
        assert_eq!(in_short(&blocks(&core)), expected);
    });
}

#[test]
fn a_text_is_not_given() {
    let core = WatchedCore::in_memory();
    begin_the_notes(&core);

    let refusal = refused(&core, Request::GiveBlock { block: 1 });

    assert_eq!(refusal.reason, "asks_for_nothing");
}

/// Block 1 is a text, below it are the question 2 and the text 3.
fn with_a_question_between_texts() -> WatchedCore {
    let core = WatchedCore::in_memory();
    let text = begin_the_notes(&core);
    types(&core, &text, "the clock\n");
    let question = make(&core, Some(1), WireToMake::AQuestion);
    types(&core, &question, "which clock?");
    let below = make(&core, None, WireToMake::AText);
    types(&core, &below, "the disk");
    core
}

fn moves(block: u64, to: WireDirection) -> Request {
    Request::MoveBlock {
        document: NOTES.to_string(),
        block,
        to,
    }
}

fn closes(block: u64, closed: bool) -> Request {
    Request::CloseBlock {
        document: NOTES.to_string(),
        block,
        closed,
    }
}

/// Each block as its number and whether it is closed.
fn are_closed(blocks: &[WireBlock]) -> Vec<(u64, bool)> {
    let blocks = blocks.iter();
    blocks
        .map(|block| (block.number, block.role.as_ref().unwrap().closed))
        .collect()
}

#[test]
fn a_block_is_moved_and_told_of() {
    let core = with_a_question_between_texts();
    core.while_serving(|| {
        let watched = core.watching(NOTES);

        let moved = ok(&core, moves(1, WireDirection::Down));

        let document = NOTES.to_string();
        assert_eq!(moved, Answer::BlockMoved { document, block: 1 });
        assert_eq!(list_told(&watched), (vec![2, 1, 3], vec![]));
    });
}

#[test]
fn a_block_is_closed_and_told_of_with_its_text() {
    let core = with_a_question_between_texts();
    core.while_serving(|| {
        let watched = core.watching(NOTES);

        let closed = ok(&core, closes(1, true));

        let document = NOTES.to_string();
        let expected = Answer::BlockClosed {
            document,
            block: 1,
            closed: true,
        };
        assert_eq!(closed, expected);
        let (order, in_full) = list_told(&watched);
        assert_eq!(
            (order, are_closed(&in_full)),
            (vec![1, 2, 3], vec![(1, true)])
        );
        assert_eq!(in_full[0].text, "the clock\n");
        assert_eq!(
            are_closed(&blocks(&core)),
            [(1, true), (2, false), (3, false)]
        );
        ok(&core, closes(1, false));
        assert_eq!(are_closed(&list_told(&watched).1), [(1, false)]);
    });
}

#[test]
fn a_block_with_no_place_to_go_to_and_one_that_is_not_there_are_refused() {
    let core = with_a_question_between_texts();

    for (request, reason) in [
        (moves(1, WireDirection::Up), "nowhere_to_move"),
        (moves(3, WireDirection::Down), "nowhere_to_move"),
        (moves(9, WireDirection::Up), "no_such_block"),
        (closes(9, true), "no_such_block"),
    ] {
        assert_eq!(
            refused(&core, request.clone()).reason,
            reason,
            "{request:?}"
        );
    }
}

#[test]
fn a_block_of_the_code_buffer_is_not_closed() {
    let core = WatchedCore::in_memory();
    let block = core.while_serving(|| core.add_version_a("main"));
    let request = Request::CloseBlock {
        document: "main".to_string(),
        block: block.number,
        closed: true,
    };

    assert_eq!(refused(&core, request).reason, "has_no_role");
}

#[test]
fn the_files_of_the_notes_are_not_among_those_to_pick_from() {
    let core = WatchedCore::in_memory();
    ok(&core, Request::OpenFlatNotes);

    let files = ok(&core, Request::Files);

    assert_eq!(files, Answer::Files(vec![support::A_PATH.to_string()]));
}

/// One would put marks into a line of a block, and the other reads a depth in each.
#[test]
fn an_older_window_is_told_to_be_installed_again() {
    let core = WatchedCore::in_memory();

    for request in [Request::OpenNotes, Request::OpenNoteBlocks] {
        let refusal = refused(&core, request);

        assert_eq!(refusal.reason, "older_window");
        assert!(refusal.text.contains("older than the core"));
    }
}

fn names_saved(answer: Answer) -> Vec<String> {
    match answer {
        Answer::DocumentSaved { files } => files.into_iter().map(|saved| saved.file).collect(),
        other => panic!("expected what was saved, got {other:?}"),
    }
}

/// A person who leaves the notes has not said that the code is done.
#[test]
fn the_notes_are_saved_without_the_code_that_they_show() {
    let core = WatchedCore::in_memory();
    let text = begin_the_notes(&core);
    types(&core, &text, "a wish");
    ok(&core, puts(&core, None));
    let code = blocks(&core).remove(1);
    types(&core, &code, "// typed\n");

    let saved = names_saved(ok(&core, Request::SaveNotes));
    assert_eq!(saved, [".sorcerer-ide/blocks/1.md"]);
    assert!(names_saved(ok(&core, Request::SaveNotes)).is_empty());

    let document = NOTES.to_string();
    let saved = names_saved(ok(&core, Request::SaveDocument { document }));
    assert_eq!(saved, [A_PATH], "the save key saves all of it");
}

/// Puts the node of `fixed_clock.rs` with this first line into the notes, with the cursor in the text, block 1. With `None` it
/// is the whole file.
fn puts(core: &WatchedCore, first_line: Option<&str>) -> Request {
    let nodes = Request::Nodes {
        file: A_PATH.to_string(),
        kind: None,
        lines: None,
    };
    let Answer::Nodes(nodes) = ok(core, nodes) else {
        panic!("expected the nodes");
    };
    let has_the_line = |wanted: &str| {
        let mut nodes = nodes.iter();
        let found = nodes.find(|node| node.first_line.trim() == wanted);
        found.unwrap().node.clone()
    };
    Request::PutCodeHere {
        at: Some(1),
        file: A_PATH.to_string(),
        node: first_line.map(has_the_line),
        byte: None,
    }
}

#[test]
fn code_is_put_below_the_text_and_told_of() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        let text = begin_the_notes(&core);
        types(&core, &text, "the clock\n");
        let watched = core.watching(NOTES);

        let answer = ok(&core, puts(&core, Some(FN_NOW)));

        let Answer::BlockAdded {
            block, was_there, ..
        } = answer
        else {
            panic!("expected the block, got {answer:?}");
        };
        assert_eq!((block.number, block.lines, was_there), (2, (35, 37), false));
        let role = block.role.unwrap();
        assert_eq!((role.kind.as_str(), role.of), ("code", None));
        let (order, told) = list_told(&watched);
        assert_eq!(
            (order, in_short(&told)),
            (vec![1, 2], vec!["2 code".to_string()])
        );
    });
}

#[test]
fn code_is_refused_where_a_part_of_it_is_there() {
    let core = WatchedCore::in_memory();
    begin_the_notes(&core);
    ok(&core, puts(&core, Some(FN_NOW)));

    let refusal = refused(&core, puts(&core, None));

    assert_eq!(refusal.reason, "a_part_is_shown");
    let why = format!("a part of it is in the notes already: `{FN_NOW}`");
    assert_eq!(refusal.text, why);
    assert_eq!(in_short(&blocks(&core)), ["1 text", "2 code"]);
}

/// Block 2, the answer, says what was offered as its question does: the number is on the question alone.
#[test]
fn what_was_offered_is_shown_in_the_code_and_told_of() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        ok(&core, Request::OpenFlatNotes);
        let question = make(&core, None, WireToMake::AQuestion);
        types(&core, &question, "which clock?\n");
        gives(&core, 1);
        let request = OfferBlocksRequest {
            agent: AgentNamed {
                session: connects(&core.agents, ticket_of(&core.programs, 0)).unwrap(),
                name: "task 1  which clock?".to_string(),
            },
            blocks: vec![block_to_add(A_PATH, None, "reads the time")],
        };
        offer_blocks(&core.documents, &request).unwrap();
        core.programs.prints(0, answers("This one."));
        core.programs.ends(0);
        core.pass_on();
        tell_the_ends(&core.protocol);
        let role = blocks(&core)[0].role.clone().unwrap();
        assert_eq!(role.offered, 1);
        let watched = core.watching("main");

        let shown = ok(&core, Request::ShowOffered { block: 2 });

        let first = Some(WirePlaceShown { block: 1, line: 1 });
        assert_eq!(shown, Answer::OfferedShown { first, gone: 0 });
        let (order, told) = list_told(&watched);
        assert_eq!((order, told[0].lines), (vec![1], (1, 38)));
    });
}

#[test]
fn a_block_for_which_nothing_was_offered_is_refused() {
    let core = WatchedCore::in_memory();
    begin_the_notes(&core);

    for (block, reason) in [(1, "nothing_offered"), (9, "no_such_block")] {
        let refusal = refused(&core, Request::ShowOffered { block });
        assert_eq!(refusal.reason, reason);
    }
}
