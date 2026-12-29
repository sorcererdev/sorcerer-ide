//! A window that a person comes back to: the view has the core look at the disk, as something may have
//! changed there that nobody told of. Here nobody ever tells: the disk of the core in memory says nothing
//! by itself.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WirePlace,
};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::by_hand::answered;
use support::keys::assert_typed;
use support::recording_link::WAIT;
use support::{A_PATH, Desk, TestCore, VERSION_A, document, press};

/// `j k` is bound where a person types, as the maintainer has it.
const J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

/// The first line of the function `at` of version A.
const FIRST_LINE_OF_AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// Version A with a line put in above everything, and the argument of `at` renamed.
fn changed_above_and_in_at() -> String {
    changed_above().replacen(FIRST_LINE_OF_AT, &renamed_first_line(), 1)
}

/// Version A with a line put in above everything.
fn changed_above() -> String {
    format!("// new\n{VERSION_A}")
}

fn renamed_first_line() -> String {
    FIRST_LINE_OF_AT.replacen("time", "instant", 1)
}

/// Puts `text` in the first block's file on the disk, and tells nobody.
fn change_untold(desk: &Desk, text: &str) {
    let file = desk.view.blocks()[0].file.clone();
    desk.core.disk.write(&file, text);
}

fn looks_asked_for(desk: &Desk) -> usize {
    let seen = desk.link.requests_seen();
    let looks = seen.iter().filter(|seen| **seen == Request::LookAtTheDisk);
    looks.count()
}

/// What the core was asked, without the readings of the document. An edit can give its block a new label, which
/// the core tells of in a moment of its own, and the view then reads the document again. So a reading can
/// stand anywhere after the edit, or be missing.
fn asked_beside_readings(desk: &Desk) -> Vec<Request> {
    let mut asked = desk.link.requests_seen();
    asked.retain(|request| !matches!(request, Request::DocumentText { .. }));
    asked
}

/// Shows the function `at` of version A in `main`, and nothing else of the file.
fn show_the_function_at(core: &TestCore) {
    let functions = Request::Nodes {
        file: A_PATH.to_string(),
        kind: Some("function_item".to_string()),
        lines: None,
    };
    let Reply::Ok(Answer::Nodes(nodes)) = answer(&core.protocol, functions) else {
        panic!("expected the functions");
    };
    let at = nodes
        .iter()
        .find(|node| node.first_line == FIRST_LINE_OF_AT)
        .unwrap();
    let add = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: at.node.clone(),
        place: WirePlace::Bottom,
    };
    let added = answer(&core.protocol, add);
    assert!(matches!(added, Reply::Ok(Answer::BlockAdded { .. })));
}

/// A desk whose window connects to `core` now, and shows what `main` has.
fn desk_connecting_to(core: TestCore) -> Desk {
    let link = core.watching_main();
    let mut view = View::opening(None, Box::new(NoColours), default_mapping());
    settle(&mut view, &link, WAIT).unwrap();
    Desk { view, link, core }
}

/// The first block shows `at` as the disk has it.
fn assert_shows_the_renamed_at(block: &WireBlock) {
    assert_eq!(block.state, "shown");
    assert!(block.text.contains(&renamed_first_line()), "{}", block.text);
}

// --- The window becomes active ---------------------------------------------------------------------

#[test]
fn a_window_made_active_asks_the_core_to_look() {
    let mut desk = Desk::on_text("one\n");

    desk.view.take(Input::BecameActive);

    assert_eq!(desk.view.next_request(), Some(Request::LookAtTheDisk));
    assert!(!desk.view.settled());
    desk.view.take(answered(Answer::Looking));
    assert!(desk.view.settled());
    assert_eq!(desk.view.next_request(), None);
}

#[test]
fn a_change_nobody_told_of_is_shown_once_the_window_is_active() {
    let mut desk = Desk::on_text("one\n");
    change_untold(&desk, "one\ntwo\n");

    desk.become_active();
    desk.take_pushes_up_to(1);

    assert_eq!(desk.text(), "one\ntwo\n");
}

/// The core takes the change in and tells of it, and the window goes through it without reading the
/// document again.
#[test]
fn a_block_of_part_of_a_file_is_in_step_after_the_focus_and_never_behind() {
    let core = TestCore::with_version_a();
    show_the_function_at(&core);
    let mut desk = desk_connecting_to(core);
    change_untold(&desk, &changed_above_and_in_at());

    desk.become_active();
    desk.take_pushes_up_to(1);

    assert_shows_the_renamed_at(&desk.view.blocks()[0]);
    assert!(desk.view.settled(), "nothing is left to read");
    let seen = desk.link.requests_seen();
    let read_again = |request: &Request| matches!(request, Request::DocumentText { .. });
    assert!(!seen.iter().any(read_again), "{seen:?}");
}

#[test]
fn another_window_is_told_when_one_gets_the_focus() {
    let mut desk = Desk::on_text("one\n");
    let other = desk.core.watching_main();
    assert!(matches!(other.next_soon(), Message::Reply(_)));
    change_untold(&desk, "one\ntwo\n");

    desk.become_active();

    match other.next_soon() {
        Message::Push(Push::BlockChanged { change, .. }) => assert_eq!(change.author, "disk"),
        told => panic!("expected a change, got {told:?}"),
    }
}

/// It is no key: the sequence goes on as if nothing had come between.
#[test]
fn a_begun_j_is_kept_when_the_window_becomes_active() {
    let mut desk = Desk::with_mapping(J_K, "one\n");
    desk.press("i j");
    desk.become_active();
    assert_eq!(desk.view.frame().typed_so_far.as_deref(), Some("j"));
    desk.press("k");
    assert_typed(&desk, "one\n", 0, "normal");

    desk.press("i j");
    desk.become_active();
    desk.press("x");
    assert_typed(&desk, "jxone\n", "jx".len(), "insert");
}

#[test]
fn a_key_pressed_while_the_look_is_asked_for_is_typed_in_its_turn() {
    let mut desk = Desk::on_text("one\n");
    desk.view.take(Input::BecameActive);
    let look = desk.view.next_request().unwrap();
    desk.link.ask(&look).unwrap();

    press(&mut desk.view, "x");
    assert_eq!(desk.view.next_request(), None, "one is in flight");
    desk.let_the_reply_come();

    assert_typed(&desk, "ne\n", 0, "normal");
    let asked = asked_beside_readings(&desk);
    assert!(
        matches!(
            asked.as_slice(),
            [Request::LookAtTheDisk, Request::TypeInBlocks { .. }]
        ),
        "{asked:?}"
    );
}

#[test]
fn an_edit_that_is_to_be_sent_goes_before_the_look() {
    let mut desk = Desk::on_text("one\n");
    press(&mut desk.view, "x");
    desk.view.take(Input::BecameActive);

    let edit = desk.view.next_request().unwrap();
    assert!(matches!(edit, Request::TypeInBlocks { .. }), "{edit:?}");
    desk.link.ask(&edit).unwrap();
    desk.let_the_reply_come();

    let asked = asked_beside_readings(&desk);
    assert!(
        matches!(
            asked.as_slice(),
            [Request::TypeInBlocks { .. }, Request::LookAtTheDisk]
        ),
        "{asked:?}"
    );
    assert_typed(&desk, "ne\n", 0, "normal");
}

#[test]
fn becoming_active_twice_asks_once() {
    let mut desk = Desk::on_text("one\n");

    desk.view.take(Input::BecameActive);
    desk.become_active();

    assert_eq!(looks_asked_for(&desk), 1);
}

/// Nor does it while the document of another connection is on its way.
#[test]
fn becoming_active_while_the_core_is_gone_asks_nothing() {
    let mut desk = Desk::on_text("one\n");
    let blocks = desk.view.blocks().to_vec();
    desk.view.take(Input::LinkClosed);

    desk.view.take(Input::BecameActive);
    assert_eq!(desk.view.next_request(), None);

    desk.view.take(Input::LinkOpened);
    desk.view.take(Input::BecameActive);
    assert_eq!(desk.view.next_request(), None);
    desk.view.take(document(blocks));
    assert_eq!(desk.view.next_request(), None);
    assert!(desk.view.settled());
}

// --- A window that connects ------------------------------------------------------------------------

/// A window that connects reads its document, and reading takes nothing in from the disk: it shows the
/// text that the core holds. The look at the disk brings the new one.
#[test]
fn a_window_that_connects_shows_the_old_text_until_a_look() {
    let core = TestCore::with_version_a();
    show_the_function_at(&core);
    core.disk.write(A_PATH, &changed_above_and_in_at());

    let mut desk = desk_connecting_to(core);

    assert_eq!(desk.view.blocks()[0].state, "shown");
    assert!(desk.text().contains(FIRST_LINE_OF_AT));
    assert_eq!(looks_asked_for(&desk), 0);

    desk.become_active();
    desk.take_pushes_up_to(1);

    assert_shows_the_renamed_at(&desk.view.blocks()[0]);
    assert!(!desk.view.wants_a_moment());
}
