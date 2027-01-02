//! The blocks that agents bring into the document and take out of it, as a person sees them. Nothing that an agent does to
//! the list moves the cursor or takes a key. But for those with a core, the messages are made by hand, and the blocks are of
//! `src/a.rs`.

mod support;

use sorcerer_ide::documents::BlockNumber;
use sorcerer_ide::protocol::messages::{Answer, WireBlock};
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, brought, list_changed, list_changed_by, refused};
use support::two_buffers::TwoBuffers;
use support::{
    A_PATH, Desk, SYSTEM_CLOCK_PATH, block, document_at, press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// A node of the second file.
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

/// A view of `blocks`, read when no list was told yet.
fn view_of(blocks: Vec<WireBlock>) -> View {
    view_with(BUILT_IN, blocks)
}

/// The same with the mapping `mapping`.
fn view_with(mapping: &str, blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(mapping, Vec::new());
    view.take(document_at(0, blocks));
    view
}

fn undone(went: &[u64]) -> Answer {
    Answer::Undone {
        group: 1,
        changes: Vec::new(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: went.to_vec(),
    }
}

fn redone(went: &[u64]) -> Answer {
    Answer::Redone {
        group: 1,
        changes: Vec::new(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: went.to_vec(),
    }
}

/// The agent of task 1, as the core names it.
const TASK_1: &str = "task 1  show the clock";

/// Block `number` with the line `text`, which the agent of task 1 brought.
fn of_task_1(number: u64, text: &str) -> WireBlock {
    brought(block(number, text), TASK_1, Some(1), "reads the time")
}

/// What each header that is seen says of who brought its block.
fn said_by_the_headers(view: &View) -> Vec<Option<String>> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Header { brought, .. } => Some(brought),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    })
    .collect()
}

/// The two nodes of version A.
const AT: &str = "pub fn at(time: SystemTime) -> Self {";
const NOW: &str = "fn now(&self) -> SystemTime {";

fn texts(desk: &Desk) -> Vec<String> {
    let blocks = desk.view.blocks().iter();
    blocks.map(|block| block.text.clone()).collect()
}

// What a header says

#[test]
fn a_header_says_the_task_that_brought_its_block_and_why() {
    let view = view_of(vec![block(1, "one\n"), of_task_1(2, "two\n")]);

    let said = Some("task 1: reads the time".to_string());
    assert_eq!(said_by_the_headers(&view), [None, said]);
}

/// A name of 24 columns at most stands there, as the why behind it is to be read.
#[test]
fn a_header_says_the_name_of_an_agent_with_no_task() {
    for (name, said) in [
        ("claude-code", "claude-code: reads the time"),
        (
            "a client with a name that is long",
            "a client with a name th…: reads the time",
        ),
    ] {
        let of_the_agent = brought(block(1, "one\n"), name, None, "reads the time");
        let view = view_of(vec![of_the_agent]);
        assert_eq!(said_by_the_headers(&view), [Some(said.to_string())]);
    }
}

/// `src/a.rs  lines 1-1` has 19 columns and two blanks follow it.
#[test]
fn what_a_header_says_ends_at_the_last_column() {
    let mut view = view_of(vec![of_task_1(1, "one\n")]);
    for (columns, said) in [
        (43, Some("task 1: reads the time")),
        (42, Some("task 1: reads the ti…")),
        (33, Some("task 1: rea…")),
        (22, Some("…")),
        (21, None),
        (10, None),
    ] {
        view.take(Input::Width { columns });
        let is = said_by_the_headers(&view);
        assert_eq!(is, [said.map(str::to_string)], "{columns} columns");
    }
}

// What the status row says

#[test]
fn the_status_row_says_who_brought_how_many_blocks_until_the_next_key() {
    let mut view = view_of(vec![block(1, "one\n")]);

    let new = vec![of_task_1(2, "two\n"), of_task_1(3, "three\n")];
    view.take(list_changed_by(TASK_1, 1, &[1, 2, 3], new));

    assert_eq!(view.status(), "task 1 brought 2 blocks");
    press(&mut view, "j");
    assert_eq!(view.status(), "main  3 blocks");
}

#[test]
fn it_says_how_many_were_taken_out_and_the_key_that_brings_them_back() {
    let mut view = view_of(vec![block(1, "one\n"), block(2, "two\n"), block(3, "x\n")]);

    view.take(list_changed_by("claude-code", 1, &[1], Vec::new()));

    let said = "claude-code took out 2 blocks: u brings them back";
    assert_eq!(view.status(), said);
}

/// What an agent brought and took out again was maybe no step at all, and then `u` takes back something else.
#[test]
fn it_names_no_key_for_a_block_that_the_agent_had_brought_itself() {
    let mut view = view_of(vec![block(1, "one\n"), of_task_1(2, "two\n")]);

    view.take(list_changed_by(TASK_1, 1, &[1], Vec::new()));

    assert_eq!(view.status(), "task 1 took out 1 block");
}

#[test]
fn a_notice_that_is_being_read_stays() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "x");
    assert!(view.next_request().is_some());
    view.take(refused("changed_since"));
    assert_eq!(view.status(), "no.");

    let new = vec![of_task_1(2, "two\n")];
    view.take(list_changed_by(TASK_1, 1, &[1, 2], new));

    assert_eq!(view.status(), "no.");
}

#[test]
fn once_the_core_is_gone_that_is_said() {
    let mut view = view_of(vec![block(1, "one\n")]);
    let new = vec![of_task_1(2, "two\n")];
    view.take(list_changed_by(TASK_1, 1, &[1, 2], new));

    view.take(Input::LinkClosed);

    assert!(!view.status().contains("task 1"), "{}", view.status());
}

// What an agent leaves alone

#[test]
fn a_block_brought_moves_neither_the_cursor_nor_the_window() {
    let lines: String = (1..=40).map(|line| format!("line {line}\n")).collect();
    let mut view = view_of(vec![block(1, &lines)]);
    view.take(Input::Resize { rows: 10 });
    press(&mut view, "3 0 G v");
    let mut before = view.frame();

    let new = vec![of_task_1(2, "two\n")];
    view.take(list_changed_by(TASK_1, 1, &[1, 2], new));

    before.status = "task 1 brought 1 block".to_string();
    assert_eq!(view.frame(), before);
    assert_eq!(view.context("mode"), Some("visual"));
    assert_eq!(view.next_request(), None);
}

/// The rows below what went move up, and the cursor goes with its line. The window moves only where that would be out of
/// sight.
#[test]
fn a_block_taken_out_above_leaves_the_cursor_on_its_line_and_in_sight() {
    let above: String = (1..=30).map(|line| format!("above {line}\n")).collect();
    let mut view = view_of(vec![block(1, &above), block(2, "one\ntwo\n")]);
    view.take(Input::Resize { rows: 10 });
    press(&mut view, "G l");
    let head = view.selections()[0].head();

    view.take(list_changed_by(TASK_1, 1, &[2], Vec::new()));

    assert_eq!(view.selections()[0].head(), head);
    assert_eq!(view.frame().cursor.unwrap().row, 2);
}

#[test]
fn the_first_block_in_an_empty_document_has_the_cursor_and_no_key_typed() {
    let mut view = view_of(Vec::new());

    view.take(list_changed_by(
        TASK_1,
        1,
        &[2],
        vec![of_task_1(2, "two\n")],
    ));

    let start = Position { block: 2, byte: 0 };
    assert_eq!(view.selections()[0].head(), start);
    assert_eq!(view.frame().start_page, None);
    assert_eq!(view.context("mode"), Some("normal"));
}

/// A person who looks for something on the page of an empty document goes on with it.
#[test]
fn a_prompt_that_is_open_stays_open_with_what_was_typed() {
    let mut view = view_of(Vec::new());
    press(&mut view, "space f a b");

    view.take(list_changed_by(
        TASK_1,
        1,
        &[2],
        vec![of_task_1(2, "two\n")],
    ));
    press(&mut view, "c");

    assert_eq!(view.frame().prompt.as_deref(), Some("abc"));
}

// With a core

#[test]
fn letters_typed_while_blocks_come_and_go_all_land_where_the_cursor_is() {
    let mut desk = Desk::on_version_a();
    desk.press("i");
    let mut last = None;
    for letter in ["a", "b", "c", "d"] {
        match last.take() {
            Some(block) => desk.core.agent_takes_out_the_block(block),
            None => {
                last = Some(
                    desk.core
                        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start"),
                )
            }
        }
        desk.press(letter);
    }

    assert!(desk.view.blocks()[0].text.starts_with("abcd"));
    assert_eq!(desk.view.context("mode"), Some("insert"));
}

#[test]
fn u_right_after_takes_out_what_the_agent_brought_and_the_next_one_what_was_typed() {
    let mut desk = Desk::on_version_a();
    desk.press("i a escape");
    desk.core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);

    desk.press("u");
    desk.take_all_that_is_told();
    assert_eq!(desk.view.blocks().len(), 1);
    assert!(desk.view.blocks()[0].text.starts_with('a'));
    assert_eq!(desk.view.status(), "1 block went: ctrl-r brings it back");

    desk.press("u");
    assert!(!desk.view.blocks()[0].text.starts_with('a'));
}

/// The group of what was typed was closed as its block went, so the letters after that are an undo of their own. The cursor
/// had gone to the other block: the core keeps the one that it is in.
#[test]
fn what_was_typed_before_and_after_a_block_was_taken_out_comes_back_in_two_steps() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    let start = texts(&desk);
    desk.press("i a b escape j j j j 0");
    let typed = texts(&desk);
    desk.core.agent_takes_out_the_block(BlockNumber(1));
    desk.take_pushes_until_blocks(1);
    desk.press("i c d escape");
    let typed_on = texts(&desk);
    assert!(typed_on[0].contains("cdfn now"), "{typed_on:?}");

    for before in [&typed[1..], &typed, &start] {
        desk.press("u");
        desk.take_all_that_is_told();
        assert_eq!(texts(&desk), before);
    }
    for after in [&typed[..], &typed[1..], &typed_on] {
        desk.press("ctrl-r");
        desk.take_all_that_is_told();
        assert_eq!(texts(&desk), after);
    }
}

/// The whole file took the place of the agent's block, so there is nothing to take out of that.
#[test]
fn one_u_takes_back_what_was_typed_where_the_agent_s_block_is_away_already() {
    let mut desk = Desk::on_nodes(&[AT]);
    let start = texts(&desk);
    desk.press("i a escape");
    desk.core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);
    desk.press("G space z");
    desk.take_all_that_is_told();

    desk.press("u");
    desk.take_all_that_is_told();

    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(texts(&desk)[0], start[0]);
}

/// The cursor goes to the block above, as with `space x`, and the keys are those that move.
#[test]
fn u_with_the_cursor_in_the_block_that_goes_leaves_no_typing_mode_in_other_code() {
    let mut desk = Desk::on_version_a();
    let start = texts(&desk);
    let brought = desk
        .core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);
    desk.press("G");
    assert_eq!(desk.view.selections()[0].head().block, brought.0);

    desk.press("u");
    desk.take_all_that_is_told();

    assert_eq!(desk.view.selections()[0].head().block, 1);
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_eq!(desk.view.status(), "1 block went: ctrl-r brings it back");
    assert_eq!(texts(&desk), start);
}

/// They were pressed before the answer to `u` was there, for the block that goes. The `q` goes nowhere and that is said.
/// The `i` is the person's own key: they type on where the cursor is then, in the block above.
#[test]
fn a_letter_typed_right_behind_that_u_lands_in_no_other_code() {
    let mut desk = Desk::on_version_a();
    let start = texts(&desk);
    desk.core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);
    desk.press("G");

    desk.press_with_the_reply_held("u i q");
    desk.take_all_that_is_told();

    assert_eq!(texts(&desk), start);
    assert!(desk.view.status().contains("the block is gone"));
    assert_eq!(desk.view.context("mode"), Some("insert"));
}

/// The first `u` takes back what was typed there, and the cursor stays. The second takes out the block.
#[test]
fn what_was_typed_in_the_block_of_an_agent_goes_before_the_block() {
    let mut desk = Desk::on_version_a();
    desk.core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);
    let brought = texts(&desk);
    desk.press("G i q escape");

    desk.press("u");
    desk.take_all_that_is_told();
    assert_eq!(texts(&desk), brought);
    assert_eq!(desk.view.selections()[0].head().block, 2);

    desk.press("u");
    desk.take_all_that_is_told();
    assert_eq!(texts(&desk), brought[..1]);
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

/// What an agent brings is for the code, whichever of the two a person looks at.
#[test]
fn with_the_notes_open_the_block_goes_into_the_code_and_the_keys_stay_in_the_notes() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i a");
    assert_eq!(two.buffers.shown(), Buffer::Notes);

    two.core.agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    two.take_until(Buffer::Code, |view| view.blocks().len() == 2);
    two.press("b");

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(two.mode(), Some("insert"));
    assert!(two.text_of_the_notes().starts_with("ab"));
    assert_eq!(two.view(Buffer::Notes).blocks().len(), 1);
    assert_eq!(two.view(Buffer::Code).blocks()[0].file, A_PATH);
}

// Taking it back

#[test]
fn an_undo_of_what_an_agent_brought_says_how_many_went_and_what_brings_them_back() {
    let mut view = view_of(vec![block(1, "one\n"), block(2, "two\n"), block(3, "x\n")]);

    press(&mut view, "u");
    assert!(view.next_request().is_some());
    view.take(answered(undone(&[2, 3])));
    view.take(list_changed(1, &[1], Vec::new()));

    assert_eq!(view.status(), "2 blocks went: ctrl-r brings them back");
    press(&mut view, "j");
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn a_redo_of_what_an_agent_took_out_names_the_person_s_own_key_of_the_undo() {
    let own = "parent = \"vim\"\n[[layer]]\nkeys.\"U\" = \"undo\"\nkeys.\"u\" = false\n";
    for (mapping, key) in [(BUILT_IN, "u"), (own, "U")] {
        let mut view = view_with(mapping, vec![block(1, "one\n"), block(2, "two\n")]);

        press(&mut view, "ctrl-r");
        assert!(view.next_request().is_some());
        view.take(answered(redone(&[2])));

        assert_eq!(view.status(), format!("1 block went: {key} brings it back"));
    }
}

#[test]
fn an_undo_of_a_person_s_own_step_says_nothing() {
    let mut view = view_of(vec![block(1, "one\n")]);

    press(&mut view, "u");
    assert!(view.next_request().is_some());
    view.take(answered(undone(&[])));

    assert_eq!(view.status(), "main  1 block");
}
