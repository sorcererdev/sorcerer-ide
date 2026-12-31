//! The code and the notes side by side: which pane has the keys, and what each shows.

mod support;

use sorcerer_ide_view::buffers::{Buffer, Panes};
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::two_buffers::{NOTES, TwoBuffers};
use support::{A_PATH, TestCore, head};

/// The columns of a window as it opens.
const COLUMNS: usize = 121;

const LONG_LINE: &str = "one two three four five six seven eight nine ten eleven twelve thirteen\n";

/// The code and the notes, which have `text`, in a window of 121 columns.
fn two_with_notes(text: &str) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, text);
    let mut two = TwoBuffers::over(core);
    two.buffers.take(Input::Width { columns: COLUMNS });
    two
}

/// The same side by side, with the keys in the code.
fn side_by_side(text: &str) -> TwoBuffers {
    let mut two = two_with_notes(text);
    two.press("space v");
    two
}

fn frames(two: &TwoBuffers) -> [Frame; 2] {
    [Buffer::Code, Buffer::Notes].map(|buffer| two.buffers.frame_of(buffer))
}

fn rows_of_text(frame: &Frame) -> Vec<String> {
    let texts = frame.rows.iter().filter_map(|row| match row {
        Row::Line { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn space_v_shows_both_and_the_keys_stay() {
    let mut two = two_with_notes("a wish\n");
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));

    two.press("space v");

    assert_eq!(two.buffers.panes(), Panes::Both { left: 59 });
    assert_eq!(two.buffers.shown(), Buffer::Code);
    let [code, notes] = frames(&two);
    assert!(code.cursor.is_some() && code.has_the_keys);
    assert!(notes.cursor.is_none() && !notes.has_the_keys);
    assert_eq!(rows_of_text(&notes)[0], "a wish");
    assert!(code.status.starts_with("main  1 block"), "{}", code.status);
    assert!(notes.status.starts_with("notes"), "{}", notes.status);

    two.press("space v");
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));
}

/// The pane that is taken off the screen is the one without the keys.
#[test]
fn space_v_in_the_notes_leaves_the_notes() {
    let mut two = side_by_side("a wish\n");
    two.press("ctrl-l space v");
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Notes));
}

#[test]
fn ctrl_l_moves_the_keys_and_neither_cursor() {
    let mut two = side_by_side("one\ntwo\n");
    two.press("1 0 G l l");
    let code = head(two.view(Buffer::Code));

    two.press("ctrl-l j");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
    let notes = head(two.view(Buffer::Notes));
    assert_eq!(head(two.view(Buffer::Code)), code);
    two.press("ctrl-l");
    assert_eq!(two.buffers.shown(), Buffer::Notes);

    two.press("ctrl-h j k");
    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(head(two.view(Buffer::Code)), code);
    assert_eq!(head(two.view(Buffer::Notes)), notes);

    two.press("space p");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
    two.press("space p");
    assert_eq!(two.buffers.shown(), Buffer::Code);
}

/// What is typed next goes on where it was left, and what was copied goes along.
#[test]
fn the_keys_go_over_while_typing_too() {
    let mut two = side_by_side("");
    two.press("y y ctrl-l i a ctrl-h j ctrl-l b");
    assert_eq!(two.text_of_the_notes(), "ab");
    assert_eq!(two.mode(), Some("insert"));
    two.press("escape p");
    assert!(two.text_of_the_notes().contains("//! The fixed clock"));
}

#[test]
fn with_one_pane_there_is_nowhere_to_go() {
    let mut two = two_with_notes("");
    for key in ["ctrl-h", "ctrl-l"] {
        two.press(key);
        assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));
        let status = two.buffers.frame().status;
        assert_eq!(status, "only one pane is open: space v opens both");
    }
}

#[test]
fn each_pane_breaks_its_lines_at_its_own_width() {
    let mut two = side_by_side(LONG_LINE);
    assert_eq!(rows_of_text(&frames(&two)[1]).len(), 2);

    // The notes alone have all the columns.
    two.press("ctrl-l space v");
    assert_eq!(rows_of_text(&two.buffers.frame()).len(), 1);
}

/// The text is broken anew, but nobody has scrolled.
#[test]
fn a_pane_that_opens_or_closes_scrolls_nothing() {
    let mut two = two_with_notes("a wish\n");
    two.press("G");
    let before = two.buffers.frame().scrolled;
    two.press("space v");
    assert_eq!(two.buffers.frame().scrolled, before);
    two.press("space v");
    assert_eq!(two.buffers.frame().scrolled, before);
}

#[test]
fn a_push_is_shown_in_the_pane_without_the_keys() {
    let mut two = side_by_side("a wish\n");
    two.press("3 0 G ctrl-l");

    two.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
    two.take_until(Buffer::Code, |code: &View| {
        code.blocks()[0].text.contains("at_time")
    });

    let shown = rows_of_text(&frames(&two)[0]).join("\n");
    assert!(shown.contains("at_time"), "{shown}");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
}

#[test]
fn a_click_gives_its_pane_the_keys_and_the_cursor() {
    let mut two = side_by_side("one\ntwo\n");

    two.buffers.go_by_a_click(Buffer::Notes);
    two.buffers
        .take(Input::Click(Pointer { row: 2, column: 1 }));
    two.settle();

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert_eq!(head(two.view(Buffer::Notes)), "one\nt".len());
}

/// What was open where the click came from would else wait there for a key that goes elsewhere.
#[test]
fn a_click_in_the_other_pane_closes_the_prompt_and_what_has_begun() {
    for keys in ["/ x", "space a", "space d", "space t", "d", "3", "space"] {
        let mut two = side_by_side("one\ntwo\n");
        two.press("j j");
        two.press(keys);

        two.buffers.go_by_a_click(Buffer::Notes);
        two.settle();

        let code = two.view(Buffer::Code);
        assert_eq!(code.context("prompt"), Some("closed"), "{keys}");
        assert_eq!(code.context("waiting"), Some("nothing"), "{keys}");
        assert_eq!(code.wait_wanted(), None, "{keys}");
    }
}

/// The key was in line as the click came: the person has gone by the click, and is not sent back.
#[test]
fn a_key_from_before_the_click_does_not_take_the_keys_away() {
    let mut two = side_by_side("");
    two.press_at_once("i x escape ctrl-l");
    two.buffers.go_by_a_click(Buffer::Notes);
    two.settle();

    assert_eq!(two.buffers.shown(), Buffer::Notes);
    assert!(two.view(Buffer::Code).blocks()[0].text.starts_with('x'));
    two.press("i a");
    assert_eq!(two.text_of_the_notes(), "a");
}

#[test]
fn the_wheel_scrolls_the_pane_under_the_pointer() {
    let mut two = side_by_side("a wish\n");
    two.press("ctrl-l");

    two.buffers.take_for(Buffer::Code, Input::Wheel { rows: 5 });

    let [code, notes] = frames(&two);
    assert_eq!((code.scrolled, notes.scrolled), (5, 0));
    assert_eq!(two.buffers.shown(), Buffer::Notes);
}

#[test]
fn a_narrow_window_shows_one_and_says_why() {
    let mut two = two_with_notes("a wish\n");
    two.buffers.take(Input::Width { columns: 81 });

    two.press("space v");

    let why = "the window is too narrow for two panes: it has 81 columns, and they need 82";
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));
    assert_eq!(two.buffers.frame().status, why);

    two.buffers.take(Input::Width { columns: 82 });
    assert_eq!(two.buffers.panes(), Panes::Both { left: 40 });

    two.press("ctrl-l");
    two.buffers.take(Input::Width { columns: 81 });
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Notes));
    assert_eq!(two.buffers.frame().status, why);
}

/// The panel is of the code, and stays there. What the notes begin in the text takes its place.
#[test]
fn a_panel_stays_in_the_pane_of_the_code() {
    let mut two = side_by_side("a wish\n");
    two.press("space r ctrl-l");
    let [code, notes] = frames(&two);
    assert!(code.panel.is_some() && notes.panel.is_none());
    assert_eq!(code.panel.unwrap().cursor, None);

    two.press("ctrl-h");
    assert!(two.buffers.frame().panel.is_some());

    two.press("ctrl-l space a");
    assert_eq!(two.buffers.shown(), Buffer::Code);
    let code = two.buffers.frame();
    assert!(code.panel.is_none() && code.choices.is_some());

    two.press("escape ctrl-l space r");
    assert!(two.buffers.frame().panel.is_some());
    two.press("ctrl-l space r");
    assert!(two.buffers.frame().panel.is_some());
}

/// The list of the prompt takes its rows from the pane that has the keys, and from no other.
#[test]
fn a_list_opens_in_the_pane_with_the_keys() {
    let mut two = side_by_side("one\ntwo\n");
    two.press("ctrl-l space s s");
    let [code, notes] = frames(&two);
    assert!(code.choices.is_none() && notes.choices.is_some());
}

#[test]
fn the_notes_are_saved_as_their_pane_is_left() {
    let mut two = side_by_side("");
    two.press("ctrl-l i a ctrl-h");
    assert_eq!(two.core.disk.read(NOTES).as_deref(), Some("a"));
}
