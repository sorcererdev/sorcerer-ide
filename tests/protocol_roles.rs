//! The roles of blocks on the wire: what a block is in a document for work with agents, and how far a question is. The test
//! itself passes on what the core told, as the thread of the program does.

mod support;

use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sorcerer_ide::agents::ConversationId;
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockNumber, PlaceAsked, Role, RoleKind, Sent,
};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::messages::{Answer, Message, Push, Reply, Request, WireBlock};
use sorcerer_ide::workspace::FilePath;
use support::A_PATH;
use support::flat_core::{asking, offered, role_of};
use support::watched_core::{WatchedCore, next};

/// A question below another block, asked at `now` of version A.
fn a_question(state: AskingState) -> Role {
    let place = PlaceAsked {
        file: FilePath::new(A_PATH).unwrap(),
        lines: (35, 37),
    };
    Role {
        kind: RoleKind::Question(Asking {
            place: Some(place),
            ..asking(state)
        }),
    }
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

/// Done, with a conversation, of which no message may speak.
fn done() -> AskingState {
    AskingState::Done {
        at: Some(at(120)),
        conversation: ConversationId::read("9f0c4e00-0000-4000-8000-000000000001"),
    }
}

/// The one block that the document `main` shows.
fn the_block(core: &WatchedCore) -> WireBlock {
    let document = "main".to_string();
    match answer(&core.protocol, Request::DocumentText { document }) {
        Reply::Ok(Answer::Document(mut document)) => document.blocks.remove(0),
        other => panic!("expected the document, got {other:?}"),
    }
}

#[test]
fn a_role_on_the_wire() {
    let place = json!({"file": A_PATH, "lines": [35, 37]});
    let failed = AskingState::Failed {
        at: Some(at(1_798_571_100)),
        why: "claude ended with no answer".to_string(),
    };
    // What it goes on from is the core's to know.
    let asked_nowhere = Asking {
        begins: Begins::From(BlockNumber(7)),
        ..asking(AskingState::Open)
    };
    let that_changed_2 = Asking {
        changed: 2,
        ..asked_nowhere.clone()
    };
    let that_offered_2 = Asking {
        offered: vec![offered(A_PATH), offered("src/other.rs")],
        ..asked_nowhere.clone()
    };
    let that_was_sent = Asking {
        sent: Some(Sent {
            bytes: 5_120,
            at: at(1_798_571_100),
        }),
        ..asked_nowhere.clone()
    };
    let a_task = |asking| Role {
        kind: RoleKind::Task(asking),
    };
    let roles = [
        (role_of("text"), json!({"kind": "text"})),
        (role_of("answer"), json!({"kind": "answer"})),
        (role_of("answer/9"), json!({"kind": "answer", "of": 9})),
        (role_of("code"), json!({"kind": "code"})),
        (role_of("code/9"), json!({"kind": "code", "of": 9})),
        (
            a_task(asked_nowhere),
            json!({"kind": "task", "state": "open"}),
        ),
        (
            a_task(that_changed_2),
            json!({"kind": "task", "state": "open", "changed": 2}),
        ),
        (
            a_task(that_offered_2),
            json!({"kind": "task", "state": "open", "offered": 2}),
        ),
        (
            a_task(that_was_sent),
            json!({"kind": "task", "state": "open", "sent": {"bytes": 5_120, "at": 1_798_571_100}}),
        ),
        (
            a_question(AskingState::Open),
            json!({"kind": "question", "state": "open", "place": place}),
        ),
        (
            a_question(AskingState::AtWork { since: at(60) }),
            json!({"kind": "question", "state": "at_work", "at": 60, "place": place}),
        ),
        (
            a_question(done()),
            json!({"kind": "question", "state": "done", "at": 120, "place": place}),
        ),
        (
            a_question(failed),
            json!({"kind": "question", "state": "failed", "at": 1_798_571_100,
                "why": "claude ended with no answer", "place": place}),
        ),
    ];
    for (role, expected) in roles {
        let core = WatchedCore::in_memory();
        core.make_version_a(role);

        let block = the_block(&core);

        let line = serde_json::to_string(&block).unwrap();
        let written: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(written["role"], expected);
        assert_eq!(serde_json::from_str::<WireBlock>(&line).unwrap(), block);
    }
}

/// As an older core writes it, and as any core writes a block of the code buffer.
#[test]
fn a_block_with_no_role_says_nothing_of_it() {
    let core = WatchedCore::in_memory();
    let block = core.while_serving(|| core.add_version_a("main"));

    let line = serde_json::to_string(&block).unwrap();

    assert!(!line.contains("role"), "{line}");
    let read: WireBlock = serde_json::from_str(&line).unwrap();
    assert_eq!(read.role, None);
}

#[test]
fn a_window_is_told_of_another_role() {
    let core = WatchedCore::in_memory();
    core.while_serving(|| {
        core.make_version_a(a_question(AskingState::Open));
        pass_told_on(&core.protocol);
        let watched = core.watching("main");

        core.set_role(1, a_question(done()));
        pass_told_on(&core.protocol);

        let Message::Push(Push::BlocksChanged { order, blocks, .. }) = next(&watched) else {
            panic!("expected a list");
        };
        assert_eq!(order, [1]);
        assert_eq!(blocks, [the_block(&core)]);
        let role = blocks[0].role.as_ref().unwrap();
        assert_eq!((role.state.as_deref(), role.at), (Some("done"), Some(120)));
    });
}
