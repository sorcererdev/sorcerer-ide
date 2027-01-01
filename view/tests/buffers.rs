//! The two buffers of a window: the code and the notes, and the key that goes from one to the other.

mod support;

use sorcerer_ide_view::buffers::{Buffer, Buffers};
use sorcerer_ide_view::input::Input;
use support::two_buffers::{FIRST_NOTE, NOTES, TwoBuffers};
use support::{A_PATH, Desk, TestCore, VERSION_A, head};

#[test]
fn space_p_shows_the_notes_and_space_p_the_code_at_its_old_place() {
    let mut two = TwoBuffers::over_version_a();
    two.press("1 0 G l l");
    let code = two.buffers.frame();

    two.press("space p");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(two.listed_in_the_notes(), ["0 note: "]);
    assert_eq!(two.core.disk.read(FIRST_NOTE).as_deref(), Some(""));
    two.press("i a enter b escape k");
    let notes = head(two.buffers.view());

    two.press("space p");
    assert_eq!(two.buffers.frame(), code);
    two.press("space p");
    assert_eq!(head(two.buffers.view()), notes);
    assert_eq!(two.mode(), Some("normal"));
}

#[test]
fn no_file_is_made_before_the_notes_are_shown() {
    let two = TwoBuffers::over_version_a();

    assert_eq!(two.core.disk.read(FIRST_NOTE), None);
    assert_eq!(two.notes.requests_seen().len(), 1);
}

#[test]
fn notes_that_are_there_are_shown() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a thought\n");
    let mut two = TwoBuffers::over(core);

    two.press("space p");

    assert_eq!(two.text_of_the_notes(), "a thought\n");
    assert_eq!(two.view(Buffer::Notes).blocks().len(), 1);
}

#[test]
fn the_notes_take_every_typing_key() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i o n e enter t w o escape");
    assert_eq!(two.text_of_the_notes(), "one\ntwo\n");

    two.press("d d");
    assert_eq!(two.text_of_the_notes(), "one\n");
    two.press("u");
    assert_eq!(two.text_of_the_notes(), "one\ntwo\n");
    two.press("u");
    assert_eq!(two.text_of_the_notes(), "");
}

/// What is pressed before the core has answered is for the buffer that is shown then, and none of it is lost.
#[test]
fn keys_pressed_at_once_go_where_they_belong() {
    let mut two = TwoBuffers::over_version_a();

    two.press_at_once("i x escape space p i a b c escape space p i y escape");
    two.settle();

    assert_eq!(two.text_of_the_notes(), "abc");
    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = &two.view(Buffer::Code).blocks()[0].text;
    assert_eq!(*code, format!("yx{VERSION_A}"));
}

#[test]
fn a_push_for_the_view_not_shown_is_taken() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p");

    two.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
    two.take_until(Buffer::Code, |code| {
        code.blocks()[0].text.contains("at_time")
    });

    assert_eq!(two.buffers.shown(), Buffer::Notes);
}

#[test]
fn what_was_copied_in_the_notes_is_pasted_in_the_code() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i a space l i n e escape y y space p p");

    let code = &two.view(Buffer::Code).blocks()[0].text;
    let (first, rest) = VERSION_A.split_once('\n').unwrap();
    assert_eq!(*code, format!("{first}\na line\n{rest}"));
}

#[test]
fn with_no_notes_the_code_stays_and_the_status_says_why() {
    let desk = Desk::on_version_a();
    let mut buffers = Buffers::of(desk.view);

    for key in ["space", "p"] {
        buffers.take(support::keys::key_input(key));
    }

    assert_eq!(buffers.shown(), Buffer::Code);
    assert_eq!(buffers.view().status(), "there are no notes here");
}

#[test]
fn leaving_the_notes_saves_them() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i a escape");
    assert_eq!(two.core.disk.read(FIRST_NOTE).as_deref(), Some(""));

    two.press("space p");

    assert_eq!(two.core.disk.read(FIRST_NOTE).as_deref(), Some("a"));
}

/// With no core the notes cannot be saved, and the code is shown all the same.
#[test]
fn the_notes_are_left_with_no_core_too() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p i a escape");
    for buffer in [Buffer::Code, Buffer::Notes] {
        two.buffers.take_for(buffer, Input::LinkClosed);
    }

    two.press_at_once("space p");

    assert_eq!(two.buffers.shown(), Buffer::Code);
}

#[test]
fn space_x_in_the_notes_takes_one_block_out_and_no_key_takes_all() {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a wish\n- [ ] go\n");
    let mut two = TwoBuffers::over(core);
    two.press("space p space X space z space d");
    assert_eq!(two.view(Buffer::Notes).blocks().len(), 2);

    two.press("space x");
    assert_eq!(two.listed_in_the_notes(), ["0 task open: go"]);
    assert_eq!(two.buffers.shown(), Buffer::Notes);

    two.press("u");
    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: a wish", "0 task open: go"]
    );
}

/// What finds something for the code goes there first, and its list opens there.
#[test]
fn space_a_in_the_notes_finds_a_definition_for_the_code() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space p");

    two.press("space a");

    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert!(two.buffers.frame().choices.is_some());
}

/// A panel is of the code, and goes when the notes come.
#[test]
fn space_p_closes_the_panel() {
    let mut two = TwoBuffers::over_version_a();
    two.press("space r");
    assert_eq!(two.buffers.view().context("panel"), Some("review"));

    two.press("space p");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
    two.press("space p");

    assert_eq!(two.buffers.view().context("panel"), Some("closed"));
}
