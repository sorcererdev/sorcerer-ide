//! The roles of blocks on the wire: what a block is in a document for work with agents, and how far a question is. The test
//! itself passes on what the core told, as the thread of the program does.

mod support;

use std::time::{Duration, SystemTime};

use serde_json::{Value, json};
use sorcerer_ide::agents::ConversationId;
use sorcerer_ide::documents::{Asking, AskingState, Begins, PlaceAsked, Role, RoleKind, Sent};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::messages::{Answer, Message, Push, Reply, Request, WireBlock};
use sorcerer_ide::workspace::FilePath;
use support::A_PATH;
use support::watched_core::{WatchedCore, next};

fn a_role(kind: RoleKind) -> Role {
    Role { kind, depth: 0 }
}

/// A question below another block, asked at `now` of version A.
fn a_question(state: AskingState) -> Role {
    let place = PlaceAsked {
        file: FilePath::new(A_PATH).unwrap(),
        lines: (35, 37),
    };
    Role {
        kind: RoleKind::Question(Asking {
            state,
            place: Some(place),
            begins: Begins::Anew,
            changed: 0,
            sent: None,
        }),
        depth: 1,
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
    let asked_nowhere = Asking {
        state: AskingState::Open,
        place: None,
        begins: Begins::FromAbove,
        changed: 0,
        sent: None,
    };
    let that_changed_2 = Asking {
        changed: 2,
        ..asked_nowhere.clone()
    };
    let that_was_sent = Asking {
        sent: Some(Sent {
            bytes: 5_120,
            at: at(1_798_571_100),
        }),
        ..asked_nowhere.clone()
    };
    let roles = [
        (a_role(RoleKind::Note), json!({"kind": "note", "depth": 0})),
        (
            a_role(RoleKind::Answer),
            json!({"kind": "answer", "depth": 0}),
        ),
        (a_role(RoleKind::Code), json!({"kind": "code", "depth": 0})),
        (
            a_role(RoleKind::Task(asked_nowhere)),
            json!({"kind": "task", "depth": 0, "state": "open"}),
        ),
        (
            a_role(RoleKind::Task(that_changed_2)),
            json!({"kind": "task", "depth": 0, "state": "open", "changed": 2}),
        ),
        (
            a_role(RoleKind::Task(that_was_sent)),
            json!({"kind": "task", "depth": 0, "state": "open", "sent": {"bytes": 5_120, "at": 1_798_571_100}}),
        ),
        (
            a_question(AskingState::Open),
            json!({"kind": "question", "depth": 1, "state": "open", "place": place}),
        ),
        (
            a_question(AskingState::AtWork { since: at(60) }),
            json!({"kind": "question", "depth": 1, "state": "at_work", "at": 60, "place": place}),
        ),
        (
            a_question(done()),
            json!({"kind": "question", "depth": 1, "state": "done", "at": 120, "place": place}),
        ),
        (
            a_question(failed),
            json!({"kind": "question", "depth": 1, "state": "failed", "at": 1_798_571_100,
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
