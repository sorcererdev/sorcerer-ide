//! The blocks that agents bring, on the wire: who brought each and why, whose change of the list it was, and what goes
//! with an undo. The test itself passes on what the core told, as the thread of the program does.

mod support;

use sorcerer_ide::documents::commands::remove_blocks::RemovedOrNot;
use sorcerer_ide::documents::{AgentNamed, BlockNumber, DocumentsRefusal};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::ask::ask;
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBrought,
};
use support::document_core::first_agent;
use support::task_core::{connects, says, ticket_of};
use support::watched_core::{
    WatchedCore, assert_a_connection_holds_the_block_of_its_cursor, cursor_in, next,
};
use support::{A_PATH, VERSION_A};

const NOTES: &str = "notes.txt";

fn main_document() -> String {
    "main".to_string()
}

fn with_notes() -> WatchedCore {
    let (core, disk) = WatchedCore::in_memory_and_its_disk();
    disk.write(NOTES, "one\n");
    core
}

fn blocks(core: &WatchedCore) -> Vec<WireBlock> {
    let document = main_document();
    match answer(&core.protocol, Request::DocumentText { document }) {
        Reply::Ok(Answer::Document(document)) => document.blocks,
        other => panic!("expected the document, got {other:?}"),
    }
}

fn next_list(message: Message) -> (Vec<u64>, Option<String>) {
    match message {
        Message::Push(Push::BlocksChanged { order, by, .. }) => (order, by),
        other => panic!("expected a list, got {other:?}"),
    }
}

#[test]
fn a_block_on_the_wire_has_who_brought_it_and_why() {
    let core = with_notes();
    core.agent_shows(&first_agent(), A_PATH, "says the time");

    let block = blocks(&core).remove(0);

    let line = serde_json::to_string(&block).unwrap();
    let brought = r#""brought":{"by":"task 1  show the clock","why":"says the time"}}"#;
    assert!(line.ends_with(brought), "{line}");
    assert_eq!(serde_json::from_str::<WireBlock>(&line).unwrap(), block);
}

/// As an older core writes it, and as any core writes the block of a person.
#[test]
fn a_block_that_no_agent_brought_says_nothing_of_it() {
    let core = WatchedCore::in_memory();
    let block = core.while_serving(|| core.add_version_a("main"));

    let line = serde_json::to_string(&block).unwrap();

    assert!(!line.contains("brought"), "{line}");
    let read: WireBlock = serde_json::from_str(&line).unwrap();
    assert_eq!(read.brought, None);
}

#[test]
fn it_names_the_task_of_its_session_and_none_after_the_task_is_forgotten() {
    let core = with_notes();
    core.while_serving(|| {
        let block = core.add_version_a("main");
        let agent = agent_of_a_task_given_at(&core, &block);
        core.agent_shows(&agent, NOTES, "says one");

        let brought = |task| {
            Some(Box::new(WireBrought {
                by: agent.name.clone(),
                task,
                why: "says one".to_string(),
            }))
        };
        assert_eq!(blocks(&core)[1].brought, brought(Some(1)));
        core.programs.ends(0);
        let forgotten = answer(&core.protocol, Request::ForgetTask { task: 1 });
        assert!(matches!(forgotten, Reply::Ok(_)), "{forgotten:?}");
        assert_eq!(blocks(&core)[1].brought, brought(None));
    });
}

/// The agent of task 1, given in `now` of `block`, once its program has connected.
fn agent_of_a_task_given_at(core: &WatchedCore, block: &WireBlock) -> AgentNamed {
    let at = VERSION_A.find("self.time\n").unwrap();
    let give = Request::GiveTask {
        document: main_document(),
        block: block.number,
        version: block.version.clone(),
        last_change: block.last_change,
        finding: block.finding,
        range: (at, at),
        instruction: "show me the notes".to_string(),
    };
    let given = answer(&core.protocol, give);
    assert!(matches!(given, Reply::Ok(_)), "{given:?}");
    let session = connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    core.programs.prints(0, says("Here it is."));
    AgentNamed {
        session,
        name: "task 1  show me the notes".to_string(),
    }
}

/// The person's undo is said in its reply to have been of an agent's step. The list that it gives is the person's.
#[test]
fn a_window_is_told_whose_list_it_is_and_what_an_undo_took_away() {
    let core = with_notes();
    core.while_serving(|| {
        let watched = core.watching("main");
        core.agent_shows(&first_agent(), A_PATH, "says the time");
        core.agent_shows(&first_agent(), NOTES, "says one");
        pass_told_on(&core.protocol);
        let by = Some(first_agent().name);
        assert_eq!(next_list(next(&watched)), (vec![1], by.clone()));
        assert_eq!(next_list(next(&watched)), (vec![1, 2], by));

        let undone = answer(
            &core.protocol,
            Request::Undo {
                document: main_document(),
            },
        );
        let Reply::Ok(Answer::Undone { went, shown, .. }) = undone else {
            panic!("expected an undo, got {undone:?}");
        };
        assert_eq!((went, shown), (vec![1, 2], vec![]));
        assert_eq!(next_list(next(&watched)), (vec![], None));

        let redone = answer(
            &core.protocol,
            Request::Redo {
                document: main_document(),
            },
        );
        let Reply::Ok(Answer::Redone { went, shown, .. }) = redone else {
            panic!("expected a redo, got {redone:?}");
        };
        assert_eq!((went, shown), (vec![], vec![1, 2]));
    });
}

#[test]
fn a_person_s_own_step_says_nothing_of_what_went() {
    let core = WatchedCore::in_memory();
    let document = main_document;
    core.while_serving(|| {
        core.add_version_a("main");
        let steps = [
            Request::RemoveBlock {
                document: document(),
                block: 1,
            },
            Request::Undo {
                document: document(),
            },
            Request::Redo {
                document: document(),
            },
        ];

        let [_, _, redone] = steps.map(|step| answer(&core.protocol, step));

        let Reply::Ok(Answer::Redone { went, .. }) = redone else {
            panic!("expected a redo, got {redone:?}");
        };
        assert!(went.is_empty() && blocks(&core).is_empty());
    });
}

/// As an older core writes them: a window reads them as before.
#[test]
fn a_reply_and_a_list_of_an_older_core_are_read() {
    let undone = r#"{"ok":{"undone":{"group":1,"changes":[]}}}"#;
    let list = r#"{"push":"blocks_changed","document":"main","list":1,"order":[],"blocks":[]}"#;

    let Message::Reply(Reply::Ok(Answer::Undone { went, .. })) =
        serde_json::from_str(undone).unwrap()
    else {
        panic!("it is an undo");
    };
    assert!(went.is_empty());
    assert_eq!(
        next_list(serde_json::from_str(list).unwrap()),
        (vec![], None)
    );
}

// Where the cursor of a window is

#[test]
fn a_connection_holds_the_block_of_its_cursor() {
    assert_a_connection_holds_the_block_of_its_cursor(&WatchedCore::in_memory());
}

/// The one that connects again may have its cursor anywhere, until it says where.
#[test]
fn a_closed_connection_holds_nothing_and_a_new_one_has_told_nothing() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        core.add_version_a("main");
        let first = core.watching("main");
        ask(&first, &cursor_in(Some(1))).unwrap();
        next(&first);
        drop(first);

        let second = core.watching("main");

        let block = BlockNumber(1);
        let not_known = RemovedOrNot::Refused(DocumentsRefusal::CursorNotKnown { block });
        assert_eq!(core.agent_takes_out(1), [not_known]);
        ask(&second, &cursor_in(Some(1))).unwrap();
        next(&second);
        let person_is_in = RemovedOrNot::Refused(DocumentsRefusal::PersonIsIn { block });
        assert_eq!(core.agent_takes_out(1), [person_is_in]);
    });
}

#[test]
fn only_a_connection_that_watches_the_document_has_a_cursor_in_it() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        let of_the_notes = core.watching("notes");
        ask(&of_the_notes, &cursor_in(Some(1))).unwrap();

        let refused = [
            next(&of_the_notes),
            Message::Reply(send(&core.protocol, &cursor_in(Some(1))).unwrap()),
        ];

        for reply in refused {
            let Message::Reply(Reply::Refused(refusal)) = reply else {
                panic!("expected a refusal, got {reply:?}");
            };
            assert_eq!(refusal.reason, "not_shown_there");
        }
    });
}

#[test]
fn the_word_of_a_cursor_on_the_wire() {
    let in_a_block = r#"{"ask":"cursor_in","document":"main","block":3}"#;
    let in_none = r#"{"ask":"cursor_in","document":"main","block":null}"#;

    for (line, block) in [(in_a_block, Some(3)), (in_none, None)] {
        assert_eq!(serde_json::to_string(&cursor_in(block)).unwrap(), line);
        let read: Request = serde_json::from_str(line).unwrap();
        assert_eq!(read, cursor_in(block));
    }
}
