//! The desk of the view's tests: the order in which what an agent does and what the view asked reach
//! it, and the ways a test holds that exchange in its hand.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{Answer, Message, Push, Reply, Request};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::view::View;
use support::{A_PATH, Desk, TestCore, VERSION_A, typed_at};

/// A desk whose view has its document and is to ask for the nodes of version A, to add it.
fn about_to_ask() -> Desk {
    let core = TestCore::with_version_a();
    let link = core.watching_main();
    let show = Some(A_PATH.to_string());
    let mut view = View::opening(show, Box::new(NoColors), default_mapping());
    view.take(Input::FromCore(link.next_soon()));
    Desk::of(view, link, core)
}

/// `at` of version A renamed by an agent.
fn agent_renames_at(desk: &Desk) {
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
}

/// Asks for `text` to be typed at the byte 1037 of version A, as a key that edits does, and leaves
/// the reply on the link.
fn ask_to_type(desk: &Desk, text: &str) {
    let typed = typed_at(&desk.view.blocks()[0], 1037, text);
    desk.link.ask(&typed).unwrap();
}

/// What the next `count` messages on the desk's link are, as [`summary`] writes them.
fn next_ones(desk: &Desk, count: usize) -> Vec<String> {
    std::iter::repeat_with(|| desk.link.next_soon())
        // What is to review is told by another command, which a reply may come before or after.
        .filter(|message| !matches!(message, Message::Push(Push::ToReview { .. })))
        .take(count)
        .map(|message| summary(&message))
        .collect()
}

/// The last message that was taken off the desk's link.
fn last_given(desk: &Desk) -> String {
    summary(desk.link.messages_given().last().unwrap())
}

/// `reply to change 1`, `change 2 by session 1` or `saved by person`.
fn summary(message: &Message) -> String {
    match message {
        Message::Reply(Reply::Ok(Answer::Typed { made, .. })) => {
            format!("reply to change {}", made[0].number)
        }
        Message::Push(Push::BlockChanged { change, .. }) => {
            format!("change {} by {}", change.number, change.author)
        }
        Message::Push(Push::FileSaved { author, .. }) => format!("saved by {author}"),
        other => panic!("neither a reply to typing nor a push: {other:?}"),
    }
}

#[test]
fn an_agents_change_is_in_line_before_what_is_asked_after_it() {
    let desk = Desk::on_version_a();

    agent_renames_at(&desk);
    ask_to_type(&desk, "(");

    assert_eq!(
        next_ones(&desk, 3),
        [
            "change 1 by session 1",
            "reply to change 2",
            "change 2 by person"
        ]
    );
}

#[test]
fn an_agents_change_is_in_line_after_a_reply_that_is_held() {
    let desk = Desk::on_version_a();

    ask_to_type(&desk, "s");
    agent_renames_at(&desk);

    assert_eq!(
        next_ones(&desk, 3),
        [
            "reply to change 1",
            "change 1 by person",
            "change 2 by session 1"
        ]
    );
}

#[test]
fn the_push_of_an_agents_change_is_taken_once() {
    let mut desk = Desk::on_version_a();

    agent_renames_at(&desk);
    desk.take_pushes_up_to(1);

    assert_eq!(last_given(&desk), "change 1 by session 1");
    // It has come already, so this waits for nothing.
    let given = desk.link.messages_given();
    desk.take_pushes_up_to(1);
    assert_eq!(desk.link.messages_given(), given);
}

#[test]
fn pushes_are_taken_up_to_a_save() {
    let mut desk = Desk::on_version_a();

    agent_renames_at(&desk);
    let save = Request::SaveFile {
        file: Some(A_PATH.to_string()),
    };
    send(&desk.core.protocol, &save).unwrap();
    desk.take_pushes_up_to_save(1);

    assert_eq!(last_given(&desk), "saved by person");
    // The change came before it, and was taken too.
    assert!(desk.link.has_told_of_change(1, &[1]));
}

#[test]
fn a_reply_is_held_back_until_it_is_let_come() {
    let mut desk = about_to_ask();

    desk.press_with_the_reply_held("j k");

    let seen = desk.link.requests_seen();
    assert!(
        matches!(
            seen.as_slice(),
            [Request::Watch { .. }, Request::Nodes { .. }]
        ),
        "the core saw {seen:?}"
    );
    assert!(!desk.view.settled());

    desk.let_the_reply_come();

    assert!(desk.view.settled());
    assert_eq!(desk.text(), VERSION_A);
}

#[test]
fn a_request_refused_by_hand_never_reaches_the_core() {
    let mut desk = about_to_ask();

    let refused = desk.refuse_what_is_asked("no_such_file", "no.");

    assert!(matches!(refused, Request::Nodes { .. }), "{refused:?}");
    assert!(desk.view.settled());
    assert_eq!(desk.view.status(), "no.");
    let seen = desk.link.requests_seen();
    assert!(
        matches!(seen.as_slice(), [Request::Watch { .. }]),
        "the core saw {seen:?}"
    );
}
