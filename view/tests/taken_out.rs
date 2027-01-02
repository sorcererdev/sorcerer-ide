//! An agent takes out the block that the cursor is in, as the core had not heard yet that the cursor was there. The window
//! keeps that block on the screen, marked and read-only, until the cursor leaves it, and no key goes into other code because
//! the block went. The core is in memory here: the removal reaches it before the word of the cursor, and then the keys come.
//! What a window does with messages made by hand is in `kept_blocks.rs`.

mod support;

use std::time::Instant;

use sorcerer_ide::documents::commands::remove_blocks::RemovedOrNot;
use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::protocol::messages::{Message, Push, Request};
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::link::core_link::CoreLink;
use support::{A_PATH, Desk, SYSTEM_CLOCK_PATH, press, run};

const AT: &str = "pub fn at(time: SystemTime) -> Self {";
const NOW: &str = "fn now(&self) -> SystemTime {";
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// Blocks 1 and 2 of `fixed_clock.rs` and block 3 of `system_clock.rs`, in which the cursor has gone into block 2 and the
/// core has heard only of block 1.
fn cursor_on_its_way() -> Desk {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    desk.core.add_at_the_bottom(SYSTEM_CLOCK_PATH, START);
    desk.take_pushes_until_blocks(3);
    go_to_block(&mut desk, 2);
    desk
}

/// Moves the cursor down to `block`, and tells nobody.
fn go_to_block(desk: &mut Desk, block: u64) {
    while block_of_the_cursor(desk) != block {
        press(&mut desk.view, "j");
    }
}

/// The same once an agent has taken block 2 out and the window has heard of it.
fn with_the_block_taken_out() -> Desk {
    let mut desk = cursor_on_its_way();
    take_block_2_out(&mut desk);
    desk
}

/// The same with block 2 of `new.txt`, a file with no text.
fn cursor_on_its_way_into_an_empty_file() -> Desk {
    let mut desk = Desk::on_nodes(&[AT]);
    desk.core.disk.write("new.txt", "");
    desk.core.add_the_file_at_the_bottom("new.txt");
    desk.core.add_at_the_bottom(SYSTEM_CLOCK_PATH, START);
    desk.take_pushes_until_blocks(3);
    go_to_block(&mut desk, 2);
    desk
}

fn take_block_2_out(desk: &mut Desk) {
    desk.core.agent_takes_out_the_block(BlockNumber(2));
    hear_of_it(desk);
}

fn hear_of_it(desk: &mut Desk) {
    desk.take_pushes_until(|view| view.blocks().iter().any(|block| block.state == "taken_out"));
}

fn block_of_the_cursor(desk: &Desk) -> u64 {
    desk.view.selections()[0].head().block
}

fn numbers(desk: &Desk) -> Vec<u64> {
    let blocks = desk.view.blocks().iter();
    blocks.map(|block| block.number).collect()
}

fn header_of_block(desk: &Desk, block: u64) -> String {
    let headers = desk.view.frame().rows.into_iter();
    let mut headers = headers.filter_map(|row| match row {
        Row::Header { text, .. } => Some(text),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    });
    let index = numbers(desk).iter().position(|one| *one == block);
    headers.nth(index.expect("the block is shown")).unwrap()
}

/// No file has another text than the disk, so no key was typed into any.
#[track_caller]
fn assert_no_file_is_changed(desk: &Desk, keys: &str) {
    let unsaved = unsaved_files(&desk.core.workspace).unwrap();
    assert!(unsaved.is_empty(), "`{keys}` changed {unsaved:?}");
}

/// Keys that change the text of the block with the cursor, or that go on typing in it, each in one go.
const KEYS_THAT_EDIT: [&str; 16] = [
    "x",
    "3 x",
    "d d",
    "d w",
    "d j",
    "d G",
    "i a b c escape",
    "o j x escape",
    "O j x escape",
    "A j x escape",
    "c w j x j x escape",
    "c c d d x escape",
    "v j d",
    "V j c j x j x escape",
    "y y p",
    "> >",
];

// The race

#[test]
fn it_stays_on_the_screen_and_says_who_took_it_out() {
    let desk = with_the_block_taken_out();

    assert_eq!(numbers(&desk), [1, 2, 3]);
    assert_eq!(block_of_the_cursor(&desk), 2);
    let header = header_of_block(&desk, 2);
    assert!(header.contains("  taken out by claude-code  "), "{header}");
    assert_eq!(
        desk.view.status(),
        "claude-code took out 1 block: u brings it back"
    );
}

#[test]
fn no_key_pressed_after_that_changes_any_code() {
    for keys in KEYS_THAT_EDIT {
        let mut desk = with_the_block_taken_out();
        desk.press(keys);
        assert_no_file_is_changed(&desk, keys);
        assert_eq!(block_of_the_cursor(&desk), 2, "{keys}");
    }
}

/// The keys are all pressed before the window hears of it, and nothing of them was sent yet.
#[test]
fn no_key_pressed_before_the_window_hears_of_it_changes_any_code() {
    for keys in KEYS_THAT_EDIT {
        let mut desk = cursor_on_its_way();
        desk.core.agent_takes_out_the_block(BlockNumber(2));
        press(&mut desk.view, keys);
        hear_of_it(&mut desk);
        desk.let_the_reply_come();
        assert_no_file_is_changed(&desk, keys);
    }
}

/// The first edit is refused before the window has heard why.
#[test]
fn no_key_changes_any_code_where_the_refusal_of_the_first_comes_before_the_list() {
    for keys in KEYS_THAT_EDIT {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, keys);
        if desk.view.settled() {
            continue;
        }
        desk.refuse_what_is_asked("no_such_block", "the document has no block 2.");
        while !desk.view.settled() {
            desk.refuse_what_is_asked("no_such_block", "the document has no block 2.");
        }
        take_block_2_out(&mut desk);
        desk.let_the_reply_come();
        assert_no_file_is_changed(&desk, keys);
    }
}

/// `c`, then the list, then `w` and what was to take the place of the word. Nothing of it is a command in other code.
#[test]
fn an_operator_a_count_and_a_sequence_that_have_begun_end_in_the_block() {
    for (begun, rest) in [
        ("c", "w x j x j x escape"),
        ("d", "j"),
        ("d", "d"),
        ("d", "G"),
        ("3", "x"),
        ("2 d", "j"),
        ("i j", "a escape"),
        ("i j", "k x"),
        ("v", "j j j j d"),
        ("\"", "a d d"),
        ("space >", "> escape"),
    ] {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, begun);
        take_block_2_out(&mut desk);
        desk.press(rest);
        assert_no_file_is_changed(&desk, &format!("{begun} | {rest}"));
    }
}

/// `d` in block 1 waits for its `j`, which takes in the first line of block 2. That is no line of block 3 instead.
#[test]
fn an_operator_that_has_begun_above_takes_nothing_from_below_the_block() {
    let mut desk = cursor_on_its_way();
    press(&mut desk.view, "k d");
    assert_eq!(block_of_the_cursor(&desk), 1);
    take_block_2_out(&mut desk);

    desk.press("j");

    assert_no_file_is_changed(&desk, "d j");
    assert_eq!(
        numbers(&desk),
        [1, 3],
        "it goes once the operator has ended"
    );
}

/// The cursor is in block 1, with a key in flight, and the next in line go into block 2 as it goes.
#[test]
fn keys_in_line_that_lead_into_the_block_change_nothing_below_it() {
    let mut desk = cursor_on_its_way();
    press(&mut desk.view, "k");
    desk.press_with_the_reply_held("space w");
    press(&mut desk.view, "j x");
    desk.core.agent_takes_out_the_block(BlockNumber(2));

    desk.take_all_that_is_told();

    assert_no_file_is_changed(&desk, "j x");
    assert_eq!(numbers(&desk), [1, 2, 3]);
    assert_eq!(block_of_the_cursor(&desk), 2);
}

#[test]
fn a_paste_that_waits_for_the_clipboard_changes_nothing() {
    for keys in ["p", "P", "v j p"] {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, keys);
        take_block_2_out(&mut desk);
        desk.view
            .take(Input::Clipboard(Some("pasted\n".to_string())));
        desk.let_the_reply_come();
        assert_no_file_is_changed(&desk, keys);
    }
}

#[test]
fn what_is_composed_goes_nowhere() {
    let mut desk = cursor_on_its_way();
    press(&mut desk.view, "i");
    desk.view.take(Input::Composing("´".to_string()));
    take_block_2_out(&mut desk);

    desk.view.take(Input::Composed("é".to_string()));
    desk.let_the_reply_come();

    assert_no_file_is_changed(&desk, "é");
    assert_eq!(block_of_the_cursor(&desk), 2);
}

/// Each of the letters would be a command in the code, had the prompt closed.
#[test]
fn a_task_about_the_block_is_refused_and_its_line_stays() {
    for keys in ["space t f i x", "space q f i x"] {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, keys);
        take_block_2_out(&mut desk);
        desk.press("d d enter");

        assert_eq!(desk.view.frame().prompt.as_deref(), Some("fixdd"));
        assert!(desk.core.task_agents.programs.started().is_empty());
        assert_no_file_is_changed(&desk, keys);
    }
}

/// A save is on its way as the block goes, and behind it the key that opens the prompt. Every letter after it is for the
/// line, and none is a command in the code.
#[test]
fn a_prompt_that_a_key_in_line_opens_is_open_all_the_same() {
    for opens in ["space q", "space t", ":", "/", "space f", "space s s"] {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, "space w");
        let save = desk.view.next_request().unwrap();
        press(&mut desk.view, &format!("{opens} d d"));
        take_block_2_out(&mut desk);
        desk.link.ask(&save).unwrap();

        desk.press("x");

        let prompt = desk.view.frame().prompt;
        assert_eq!(prompt.as_deref(), Some("ddx"), "{opens}");
        assert_no_file_is_changed(&desk, opens);
    }
}

/// The task was for the block that went while there was no connection, and not for the code that the cursor is at now.
#[test]
fn a_task_in_line_over_another_connection_is_given_for_no_other_code() {
    for keys in ["space t f i x enter", "space q f i x enter"] {
        let mut desk = cursor_on_its_way();
        desk.lose_the_connection();
        desk.core.agent_takes_out_the_block(BlockNumber(2));
        desk.link = desk.core.watching_main();
        desk.view.take(Input::LinkOpened);
        press(&mut desk.view, keys);

        desk.take_all_that_is_told();

        assert_eq!(desk.view.frame().prompt.as_deref(), Some("fix"), "{keys}");
        assert!(desk.core.task_agents.programs.started().is_empty());
        assert_eq!(desk.view.status(), "the code of this task is gone");
    }
}

// A block with no text

/// Keys that put text into an empty block, or that would change the next one.
const KEYS_IN_AN_EMPTY_BLOCK: [&str; 9] = [
    "i a b c escape",
    "o a b escape",
    "O a b escape",
    "x",
    "d d",
    "p",
    "P",
    "i cmd-v escape",
    "i a enter j x escape x",
];

#[test]
fn the_block_of_an_empty_file_stays_and_no_key_goes_into_the_next_file() {
    for keys in KEYS_IN_AN_EMPTY_BLOCK {
        let mut desk = cursor_on_its_way_into_an_empty_file();
        desk.clipboard.text = Some("pasted\n".to_string());
        take_block_2_out(&mut desk);
        desk.press(keys);
        assert_no_file_is_changed(&desk, keys);
        assert_eq!(numbers(&desk), [1, 2, 3], "{keys}");
        assert_eq!(block_of_the_cursor(&desk), 2, "{keys}");
    }
}

#[test]
fn keys_pressed_in_an_empty_block_before_the_window_hears_of_it_change_nothing() {
    for keys in KEYS_IN_AN_EMPTY_BLOCK {
        let mut desk = cursor_on_its_way_into_an_empty_file();
        desk.clipboard.text = Some("pasted\n".to_string());
        desk.core.agent_takes_out_the_block(BlockNumber(2));
        press(&mut desk.view, keys);
        hear_of_it(&mut desk);
        desk.let_the_reply_come();
        assert_no_file_is_changed(&desk, keys);
        assert_eq!(block_of_the_cursor(&desk), 2, "{keys}");
    }
}

/// It is marked as taken out by then, and still is no block that never had a text.
#[test]
fn an_empty_block_stays_through_the_next_list_too() {
    let mut desk = cursor_on_its_way_into_an_empty_file();
    take_block_2_out(&mut desk);
    press(&mut desk.view, "i");

    desk.core.agent_takes_out_the_block(BlockNumber(3));
    desk.take_all_that_is_told();

    assert_eq!(numbers(&desk), [1, 2]);
    assert_eq!(block_of_the_cursor(&desk), 2);
    desk.press("a b c");
    assert_no_file_is_changed(&desk, "i a b c");
}

#[test]
fn u_brings_an_empty_block_back_and_keys_go_into_it_again() {
    let mut desk = cursor_on_its_way_into_an_empty_file();
    take_block_2_out(&mut desk);

    press(&mut desk.view, "u i a b escape");
    desk.take_all_that_is_told();

    assert_eq!(numbers(&desk), [1, 2, 3]);
    assert_eq!(desk.view.blocks()[1].state, "shown");
    assert_eq!(desk.view.blocks()[1].text, "ab");
}

/// The text was typed and undone, or its deletion made again: the core leaves such a block where it is, until the agent
/// takes it out.
#[test]
fn a_block_that_the_person_left_empty_stays_too() {
    for left_empty_by in ["i a escape u", "i a escape x u ctrl-r"] {
        let mut desk = cursor_on_its_way_into_an_empty_file();
        desk.press(left_empty_by);
        assert_eq!(desk.view.blocks()[1].text, "", "{left_empty_by}");
        desk.press("k");
        go_to_block(&mut desk, 2);
        take_block_2_out(&mut desk);

        desk.press("i a b escape x");

        assert_eq!(desk.view.blocks()[1].text, "", "{left_empty_by}");
        assert_eq!(numbers(&desk), [1, 2, 3], "{left_empty_by}");
        let clock = desk.view.blocks()[2].text.clone();
        assert!(clock.contains(START), "{left_empty_by}: {clock}");
    }
}

/// The redo takes the block out again before the `x` has its turn. It has made no block blank.
#[test]
fn a_key_behind_the_redo_of_the_removal_goes_into_no_other_file() {
    for keys in ["u ctrl-r x", "u ctrl-r i a b escape", "u ctrl-r u ctrl-r x"] {
        let mut desk = cursor_on_its_way_into_an_empty_file();
        take_block_2_out(&mut desk);

        press(&mut desk.view, keys);
        desk.take_all_that_is_told();

        assert_no_file_is_changed(&desk, keys);
    }
}

/// The deletion was made again, and the core left the empty block there. The push of its removal is missing, so the window
/// learns of it from the document.
#[test]
fn a_block_left_empty_stays_too_where_the_document_says_that_it_went() {
    for then in ["", " i t e x t escape"] {
        let mut desk = cursor_on_its_way_into_an_empty_file();
        desk.press(&format!("i a escape x u ctrl-r{then} k"));
        go_to_block(&mut desk, 2);
        press(&mut desk.view, "i");

        take_block_2_out_with_no_word_of_it(&mut desk);
        desk.press("Q W");

        let last = desk.view.blocks().last().unwrap();
        assert_eq!(last.file, A_PATH, "the document was read");
        assert_eq!(block_of_the_cursor(&desk), 2, "{then}");
        let clock = &desk.view.blocks()[2].text;
        assert!(!clock.contains('Q') && !clock.contains('W'), "{clock}");
    }
}

/// The list that comes behind the missing one is not the next, so the window reads the document.
fn take_block_2_out_with_no_word_of_it(desk: &mut Desk) {
    desk.core.agent_takes_out_the_block(BlockNumber(2));
    desk.wait_until_the_core_has_answered();
    while let Some(message) = desk.link.next(Some(Instant::now())).unwrap() {
        if !matches!(message, Message::Push(Push::BlocksChanged { .. })) {
            desk.view.take(Input::FromCore(message));
        }
    }
    desk.core.add_at_the_bottom(A_PATH, NOW);
    desk.take_all_that_is_told();
}

/// The question names `fn now`, and the block that showed it has gone since. A `y` deletes what was named or nothing, and
/// never the next definition. Any other key deletes nothing.
#[test]
fn an_answer_to_an_open_question_is_about_no_other_definition() {
    for (answer, is_deleted) in [("y", true), ("n", false), ("d d", false)] {
        let mut desk = cursor_on_its_way();
        let other_file = desk.core.disk.read(SYSTEM_CLOCK_PATH);
        press(&mut desk.view, "space d");
        let look = desk
            .view
            .next_request()
            .expect("the definition is asked for");
        desk.link.ask(&look).unwrap();
        desk.view.take(Input::FromCore(desk.link.next_soon()));
        assert_eq!(desk.view.context("prompt"), Some("question"));
        take_block_2_out(&mut desk);

        desk.press(answer);
        desk.take_all_that_is_told();
        desk.press("space w");

        let text = desk.core.disk.read(A_PATH).unwrap();
        assert_eq!(!text.contains(NOW), is_deleted, "{answer}");
        assert!(text.contains(AT), "{answer}");
        assert_eq!(desk.core.disk.read(SYSTEM_CLOCK_PATH), other_file);
    }
}

// Bringing it back

#[test]
fn u_brings_it_back_with_the_cursor_where_it_was_and_keys_go_into_it_again() {
    let mut desk = cursor_on_its_way();
    press(&mut desk.view, "l l");
    let head = desk.view.selections()[0].head();
    take_block_2_out(&mut desk);

    desk.press("u");
    desk.take_all_that_is_told();

    assert_eq!(numbers(&desk), [1, 2, 3]);
    assert_eq!(desk.view.blocks()[1].state, "shown");
    assert_eq!(desk.view.selections()[0].head(), head);
    let before = desk.view.blocks()[1].text.clone();
    desk.press("x");
    assert_eq!(desk.view.blocks()[1].text.len(), before.len() - 1);
}

#[test]
fn keys_in_line_behind_that_u_go_into_the_block() {
    let mut desk = with_the_block_taken_out();
    let before = desk.view.blocks()[1].text.clone();

    press(&mut desk.view, "u i a b escape");
    desk.take_all_that_is_told();

    let typed = before.replacen("fn now", "abfn now", 1);
    assert_eq!(desk.view.blocks()[1].text, typed);
}

#[test]
fn what_was_typed_before_is_taken_back_by_the_next_u() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    let start = desk.text();
    desk.press("i a escape");
    go_to_block(&mut desk, 2);
    take_block_2_out(&mut desk);

    desk.press("u");
    desk.take_all_that_is_told();
    assert_ne!(desk.text(), start);
    desk.press("u");
    desk.take_all_that_is_told();

    assert_eq!(desk.text(), start);
    assert_no_file_is_changed(&desk, "u u");
}

// What the core is told

/// While the cursor is in the kept block it is in none of the document, and the core cannot say which it goes to next. So it
/// lets no agent take any other out.
#[test]
fn the_core_hears_that_the_cursor_is_in_no_block_and_lets_no_other_go() {
    let mut desk = with_the_block_taken_out();

    let nowhere = Request::CursorIn {
        document: "main".to_string(),
        block: None,
    };
    assert_eq!(desk.view.next_word_of_the_cursor(), Some(nowhere.clone()));
    desk.link.ask(&nowhere).unwrap();
    desk.wait_until_the_core_has_answered();

    for block in [1, 3].map(BlockNumber) {
        let answers = desk.core.agent_asks_to_take_out(block);
        let refusal = DocumentsRefusal::CursorNotKnown { block };
        assert_eq!(answers, [RemovedOrNot::Refused(refusal)]);
    }
    desk.let_the_reply_come();
    go_to_block(&mut desk, 3);
    desk.let_the_reply_come();
    let block = BlockNumber(3);
    let answers = desk.core.agent_asks_to_take_out(block);
    let refusal = DocumentsRefusal::PersonIsIn { block };
    assert_eq!(answers, [RemovedOrNot::Refused(refusal)]);
}

// Saving, reading again, connecting again

#[test]
fn a_save_and_another_connection_leave_it_there() {
    let mut desk = with_the_block_taken_out();

    desk.press("space w");
    assert_eq!(numbers(&desk), [1, 2, 3]);
    desk.lose_the_connection();
    assert_eq!(numbers(&desk), [1, 2, 3]);
    desk.connect_again();

    assert_eq!(numbers(&desk), [1, 2, 3]);
    assert_eq!(block_of_the_cursor(&desk), 2);
    desk.press("i a escape x");
    assert_no_file_is_changed(&desk, "i a escape x");
    desk.press("u");
    desk.take_all_that_is_told();
    assert_eq!(desk.view.blocks()[1].state, "shown");
    assert_eq!(block_of_the_cursor(&desk), 2);
}

/// The block went while there was no connection. A prompt was open then, and the first key in line closes it. The others
/// were typed for the block, which the document that comes does not have.
#[test]
fn keys_behind_a_prompt_or_a_panel_that_was_open_over_another_connection_change_nothing() {
    for (opened, keys) in [
        ("/ e n d", "escape x"),
        ("/ e n d", "enter x"),
        // The match is in block 3, and the search came from block 2.
        ("/ S T A R T", "escape x"),
        ("space s s S T A R T", "escape x"),
        ("space s s", "escape d d"),
        ("space f", "escape i a b escape"),
        ("space t f i x", "escape x"),
        ("space r", "escape x"),
        ("space e", "escape x"),
        (":", "escape i j x escape"),
        ("l", "x"),
    ] {
        let mut desk = cursor_on_its_way();
        press(&mut desk.view, opened);
        desk.lose_the_connection();
        desk.core.agent_takes_out_the_block(BlockNumber(2));
        desk.link = desk.core.watching_main();
        desk.view.take(Input::LinkOpened);
        press(&mut desk.view, keys);

        desk.take_all_that_is_told();

        assert_no_file_is_changed(&desk, &format!("{opened} | {keys}"));
        assert_eq!(numbers(&desk), [1, 3], "{opened} | {keys}");
    }
}

/// What is typed for the line of the prompt goes into it all the same, with a `j` that a sequence begins with.
#[test]
fn letters_for_an_open_prompt_are_kept_over_another_connection() {
    let mut desk = cursor_on_its_way();
    press(&mut desk.view, "/ e");
    desk.lose_the_connection();
    desk.core.agent_takes_out_the_block(BlockNumber(2));
    desk.link = desk.core.watching_main();
    desk.view.take(Input::LinkOpened);
    press(&mut desk.view, "n j d");

    desk.take_all_that_is_told();

    assert_eq!(desk.view.frame().prompt.as_deref(), Some("enjd"));
}

/// The agent shows the same code again, as another block. The cursor is on that line of it, and one block shows it.
#[test]
fn the_same_code_shown_again_takes_the_cursor_along() {
    let mut desk = with_the_block_taken_out();
    let line = |desk: &Desk| desk.view.frame().cursor.unwrap().column;
    let column = line(&desk);

    let again = desk.core.agent_brings(A_PATH, NOW, "the clock").0;
    desk.take_all_that_is_told();

    assert_eq!(numbers(&desk), [1, 3, again]);
    assert_eq!(block_of_the_cursor(&desk), again);
    assert_eq!(line(&desk), column);
}

// Leaving

#[test]
fn it_goes_as_the_cursor_leaves_it() {
    for keys in ["k", "g g", "G"] {
        let mut desk = with_the_block_taken_out();
        desk.press(keys);
        assert_eq!(numbers(&desk), [1, 3], "{keys}");
        assert_ne!(block_of_the_cursor(&desk), 2, "{keys}");
    }
}

#[test]
fn it_goes_with_a_click_elsewhere_and_not_with_one_in_it() {
    let mut desk = with_the_block_taken_out();
    let row = desk.view.frame().cursor.unwrap().row;
    for (row, left) in [(row, vec![1, 2, 3]), (1, vec![1, 3])] {
        desk.view.take(Input::Click(Pointer { row, column: 2 }));
        desk.let_the_reply_come();
        assert_eq!(numbers(&desk), left);
    }
}

/// Block 1 is not the cursor's and goes at once, as before.
#[test]
fn a_block_that_nobody_is_in_goes_at_once() {
    let mut desk = cursor_on_its_way();
    desk.let_the_reply_come();

    desk.core.agent_takes_out_the_block(BlockNumber(1));
    desk.take_pushes_until_blocks(2);

    assert_eq!(numbers(&desk), [2, 3]);
}

#[test]
fn the_person_s_own_removal_takes_it_out_at_once() {
    let mut desk = cursor_on_its_way();
    desk.press("space x");
    desk.take_all_that_is_told();
    assert_eq!(numbers(&desk), [1, 3]);

    let mut desk = with_the_block_taken_out();
    desk.press("space x");
    assert_eq!(numbers(&desk), [1, 3], "a kept one just goes");
    run(&mut desk.view, "remove_all_from_document");
    desk.take_all_that_is_told();
    assert_eq!(numbers(&desk), [0; 0]);
}

/// The core cannot put a block below one that it does not have. The new one goes below the nearest above that it has.
#[test]
fn a_new_file_is_shown_where_the_block_was() {
    let mut desk = with_the_block_taken_out();
    desk.press("space n");
    while desk
        .view
        .frame()
        .prompt
        .is_some_and(|line| !line.is_empty())
    {
        desk.press("backspace");
    }
    desk.press("n e w . t x t enter");
    desk.take_all_that_is_told();

    let files: Vec<&str> = desk
        .view
        .blocks()
        .iter()
        .map(|block| block.file.as_str())
        .collect();
    assert_eq!(files, [A_PATH, "new.txt", SYSTEM_CLOCK_PATH]);
}
