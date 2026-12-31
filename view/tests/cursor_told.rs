//! What a view tells the core of where the cursor is, so that no agent takes that block out: when it is told, before what,
//! and that nobody waits for it.

mod support;

use sorcerer_ide::documents::commands::remove_blocks::RemovedOrNot;
use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::protocol::messages::{Answer, Request, WireBlock};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, change, list_changed, refused_by_an_older_core, typed};
use support::{Desk, block, document, press, run, view_of_blocks_with_mapping};

const VIM: &str = "name = \"test\"\nparent = \"vim\"\n";

/// Blocks 1 and 2 of one line each, by hand. The cursor is in block 1, and nobody was told.
fn view_of_two() -> View {
    view_of_blocks_with_mapping(VIM, two())
}

fn two() -> Vec<WireBlock> {
    let second = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    };
    vec![block(1, "one\n"), second]
}

fn cursor_in(block: Option<u64>) -> Option<Request> {
    Some(Request::CursorIn {
        document: "main".to_string(),
        block,
    })
}

fn noted() -> Input {
    answered(Answer::CursorNoted)
}

fn is_typing(request: &Option<Request>) -> bool {
    matches!(request, Some(Request::TypeInBlocks { .. }))
}

// --- When it is told ---

#[test]
fn it_is_told_as_the_document_opens_and_once_for_each_block_that_it_enters() {
    let mut view = view_of_two();

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(1)));
    assert_eq!(view.next_word_of_the_cursor(), None);
    press(&mut view, "l");
    assert_eq!(view.next_word_of_the_cursor(), None);
    run(&mut view, "move down");
    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(2)));
    run(&mut view, "move line_start");
    assert_eq!(view.next_word_of_the_cursor(), None);
    run(&mut view, "move up");
    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(1)));
}

#[test]
fn a_document_with_no_block_has_the_cursor_in_none() {
    let mut view = view_of_blocks_with_mapping(VIM, vec![]);

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(None));
    view.take(noted());
    view.take(list_changed(1, &[1], vec![block(1, "one\n")]));

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(1)));
}

#[test]
fn it_is_told_where_the_cursor_went_as_its_block_went() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    view.take(noted());

    view.take(list_changed(1, &[2], vec![]));

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(2)));
}

#[test]
fn nothing_is_told_before_the_document_has_come_nor_without_a_core() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    run(&mut view, "move down");

    view.take(Input::LinkClosed);
    assert_eq!(view.next_word_of_the_cursor(), None);
    view.take(Input::LinkOpened);
    assert_eq!(view.next_word_of_the_cursor(), None);
}

/// The answer that never came is not waited for: the first reply on the new connection is the document.
#[test]
fn it_is_told_again_on_another_connection() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();

    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    view.take(document(two()));

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(1)));
}

// --- Its turn, and who waits ---

#[test]
fn it_goes_before_the_edit_that_is_typed_after_the_move() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    view.take(noted());

    press(&mut view, "j x");

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(2)));
    assert!(is_typing(&view.next_request()));
}

/// The replies come in the order of the requests, so the first is to the word and the second to the edit.
#[test]
fn an_edit_is_asked_for_and_answered_with_the_word_unanswered() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    assert!(view.settled(), "nobody waits for the answer");
    press(&mut view, "i a");
    assert!(is_typing(&view.next_request()));

    view.take(noted());
    assert!(!view.settled(), "the edit has no answer yet");
    view.take(typed(vec![change(1, 0, "a")]));

    assert_eq!(view.blocks()[0].text, "aone\n");
    assert!(view.settled());
}

#[test]
fn it_waits_behind_the_answer_to_an_edit() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    view.take(noted());
    press(&mut view, "i a");
    view.next_request();
    press(&mut view, "escape j");

    assert_eq!(view.next_word_of_the_cursor(), None);
    view.take(typed(vec![change(1, 0, "a")]));

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(2)));
}

// --- An older core ---

#[test]
fn an_older_core_refuses_it_once_and_the_person_is_told_nothing() {
    let mut view = view_of_two();
    let status = view.status().to_string();
    view.next_word_of_the_cursor();

    view.take(refused_by_an_older_core("cursor_in"));

    assert_eq!(view.status(), status);
    run(&mut view, "move down");
    assert_eq!(view.next_word_of_the_cursor(), None);
    press(&mut view, "x");
    assert!(is_typing(&view.next_request()), "the window goes on");
}

#[test]
fn the_core_that_comes_after_an_older_one_is_told() {
    let mut view = view_of_two();
    view.next_word_of_the_cursor();
    view.take(refused_by_an_older_core("cursor_in"));

    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    view.take(document(two()));

    assert_eq!(view.next_word_of_the_cursor(), cursor_in(Some(1)));
}

// --- With a real core ---

/// Settling a view tells the core, on each connection.
#[test]
fn a_real_core_lets_no_agent_take_out_the_block_of_the_cursor() {
    let mut desk = Desk::on_text("one\n");
    let block = BlockNumber(1);
    let is_refused = |desk: &Desk| {
        let answers = desk.core.agent_asks_to_take_out(block);
        answers
            == [RemovedOrNot::Refused(DocumentsRefusal::PersonIsIn {
                block,
            })]
    };

    assert!(is_refused(&desk));
    desk.connect_again();
    assert!(is_refused(&desk));
}
