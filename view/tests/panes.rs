//! The code and the notes side by side: which pane has the keys, and what each shows.

mod support;

use sorcerer_ide::documents::commands::show_code_under::{
    CodeToShow, ShowCodeUnderRequest, show_code_under,
};
use sorcerer_ide::documents::{BlockNumber, DocumentName};
use sorcerer_ide::protocol::commands::pass_told_on::pass_told_on;
use sorcerer_ide::protocol::messages::Request;
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide_view::buffers::{Buffer, Buffers, Panes};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::{Frame, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use support::by_hand::refused;
use support::two_buffers::{FIRST_NOTE, NOTES, TwoBuffers};
use support::{A_PATH, Chance, TestCore, VERSION_A, head};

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

/// The code and the notes as a window opens with them, before it has told its width.
fn as_a_window_opens() -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write(NOTES, "a wish\n");
    let mut two = TwoBuffers::over(core);
    two.buffers.open_with_both();
    two
}

#[test]
fn a_window_opens_with_both_and_the_keys_in_the_code() {
    let mut two = as_a_window_opens();
    two.buffers.take(Input::Width { columns: COLUMNS });
    two.settle();

    assert_eq!(two.buffers.panes(), Panes::Both { left: 59 });
    assert_eq!(two.buffers.shown(), Buffer::Code);
    assert_eq!(rows_of_text(&frames(&two)[1])[0], "a wish");

    two.press("space v");
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));
}

/// Nobody asked for two with a key. Once they did, they are told.
#[test]
fn a_narrow_window_opens_with_the_code_and_says_nothing() {
    let mut two = as_a_window_opens();
    two.buffers.take(Input::Width { columns: 81 });
    two.settle();
    assert_eq!(two.buffers.panes(), Panes::One(Buffer::Code));
    let status = two.buffers.frame().status;
    assert!(status.starts_with("main  1 block"), "{status}");

    two.press("space v");
    let status = two.buffers.frame().status;
    assert!(status.contains("too narrow for two panes"), "{status}");

    let mut wider = as_a_window_opens();
    wider.buffers.take(Input::Width { columns: 81 });
    wider.buffers.take(Input::Width { columns: 82 });
    assert_eq!(wider.buffers.panes(), Panes::Both { left: 40 });
}

/// The second connection can fail, and then no half of the window is empty.
#[test]
fn with_no_notes_a_window_opens_with_one() {
    let code = View::opening(None, Box::new(NoColors), default_mapping());
    let mut buffers = Buffers::of(code);

    buffers.open_with_both();
    buffers.take(Input::Width { columns: COLUMNS });

    assert_eq!(buffers.panes(), Panes::One(Buffer::Code));
}

/// No panel is seen without the keys. What opens it from the notes brings the keys back to the code.
#[test]
fn a_panel_closes_as_the_notes_get_the_keys() {
    for panel in ["space r", "space e"] {
        let mut two = side_by_side("a wish\n");
        two.press(panel);
        assert!(has_a_panel(&two), "{panel}");
        two.press("ctrl-l");
        assert_eq!(two.buffers.shown(), Buffer::Notes);
        assert!(!has_a_panel(&two), "{panel}");

        two.press("ctrl-h");
        two.press(panel);
        two.buffers.go_by_a_click(Buffer::Notes);
        assert_eq!(two.buffers.shown(), Buffer::Notes);
        assert!(!has_a_panel(&two), "{panel}");

        two.press(panel);
        assert_eq!(two.buffers.shown(), Buffer::Code);
        assert!(has_a_panel(&two), "from the notes, {panel}");
    }
}

/// The review or the tree is open in the code.
fn has_a_panel(two: &TwoBuffers) -> bool {
    let code = two.buffers.frame_of(Buffer::Code);
    code.panel.is_some() || code.side.is_some()
}

#[test]
fn the_other_keys_of_the_panes_and_the_wheel_leave_a_panel_open() {
    for panel in ["space r", "space e"] {
        let mut two = side_by_side("a wish\n");
        two.press(panel);

        for keys in ["ctrl-h", "space v", "space v"] {
            two.press(keys);
            assert_eq!(two.buffers.shown(), Buffer::Code);
            assert!(has_a_panel(&two), "{panel} {keys}");
        }
        assert_eq!(two.buffers.panes(), Panes::Both { left: 59 });
        two.buffers
            .take_for(Buffer::Notes, Input::Wheel { rows: 1 });
        assert!(has_a_panel(&two), "{panel}");
    }
}

/// With one pane there are no notes to go to, so nothing closes.
#[test]
fn ctrl_l_in_a_panel_of_one_pane_leaves_it_open() {
    let mut two = two_with_notes("");
    two.press("space r ctrl-l");
    assert!(has_a_panel(&two));
}

/// The core answers what the panel waited for only after the click, and what was typed for its rows does nothing in the
/// code.
#[test]
fn a_panel_that_opens_after_the_click_closes_too() {
    for keys in [
        "space r a",
        "space e j enter",
        "space e l l x",
        "space h enter x",
        "space h j enter x",
    ] {
        let mut two = side_by_side("a wish\n");
        let before = two.view(Buffer::Code).blocks()[0].text.clone();
        two.press_at_once(keys);
        two.buffers.go_by_a_click(Buffer::Notes);
        two.settle();

        assert_eq!(two.buffers.shown(), Buffer::Notes, "{keys}");
        assert!(!has_a_panel(&two), "{keys}");
        assert_eq!(two.view(Buffer::Code).blocks()[0].text, before, "{keys}");
        two.press("ctrl-h i z");
        assert_ne!(two.view(Buffer::Code).blocks()[0].text, before, "{keys}");
    }
}

/// The versions of a definition are over the code. The notes have none, so the key does nothing there.
#[test]
fn the_history_closes_as_the_notes_get_the_keys() {
    let mut two = side_by_side("a wish\n");
    for to_the_notes in ["ctrl-l", "space p"] {
        two.press("space h");
        assert!(has_a_panel(&two), "{to_the_notes}");

        two.press_at_once("j tab");
        two.press(to_the_notes);

        assert_eq!(two.buffers.shown(), Buffer::Notes);
        assert!(!has_a_panel(&two), "{to_the_notes}");
        two.press("space h");
        assert_eq!(two.buffers.shown(), Buffer::Notes);
        assert!(!has_a_panel(&two), "from the notes");
        two.press("ctrl-h");
    }
}

/// The panel that would say it is gone, so the status row of the code does.
#[test]
fn a_version_refused_after_the_click_is_said_all_the_same() {
    let mut two = with_a_version_to_bring_back();
    two.press("space h");
    two.press_at_once("enter");
    let asked = two.buffers.next_request(Buffer::Code);
    assert!(matches!(asked, Some(Request::BringBack { .. })));

    two.buffers.go_by_a_click(Buffer::Notes);
    two.buffers
        .take_for(Buffer::Code, refused("changed_since_read"));

    assert_eq!(frames(&two)[0].status, "no.");
    assert_eq!(two.buffers.shown(), Buffer::Notes);
}

/// Side by side, with line 30 of the code begun to be changed, and the text before that in the history.
fn with_a_version_to_bring_back() -> TwoBuffers {
    let mut two = side_by_side("a wish\n");
    two.core.has_the_held_files_kept();
    two.press("3 0 G x");
    two
}

const KEYS_BY_CHANCE: [&str; 6] = ["space h", "space h enter", "space h enter", "j", "tab", "q"];

/// Clicks in both panes come between the keys, the questions and the answers. The code has one of its two texts in the end,
/// and takes a key.
#[test]
fn no_click_leaves_the_code_waiting_for_a_version() {
    for seed in 0..60 {
        let mut chance = Chance(seed);
        let mut two = with_a_version_to_bring_back();
        let changed = two.view(Buffer::Code).blocks()[0].text.clone();
        for _ in 0..12 {
            match chance.below(8) {
                0 | 1 => two.buffers.go_by_a_click(Buffer::Notes),
                2 | 3 => two.buffers.go_by_a_click(Buffer::Code),
                4 => two.send_what_the_code_asks(),
                5 => two.settle(),
                _ => two.press_at_once(KEYS_BY_CHANCE[chance.below(KEYS_BY_CHANCE.len())]),
            }
        }
        two.settle();
        two.buffers.go_by_a_click(Buffer::Code);
        two.press("q");

        let text = two.view(Buffer::Code).blocks()[0].text.clone();
        assert!(text == changed || text == VERSION_A, "seed {seed}");
        two.press("i z");
        assert_ne!(two.view(Buffer::Code).blocks()[0].text, text, "seed {seed}");
    }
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
    assert_eq!(two.core.disk.read(FIRST_NOTE).as_deref(), Some("a"));
}

/// Nothing in sight is unsaved then.
#[test]
fn a_note_that_is_folded_away_is_saved_too_as_the_pane_is_left() {
    let mut two = side_by_side("one\n");
    two.press("ctrl-l space o t w o escape alt-l");
    let note = two.view(Buffer::Notes).blocks()[1].file.clone();
    two.press("g g tab");
    assert_eq!(two.view(Buffer::Notes).blocks().len(), 1, "folded away");
    assert_ne!(two.core.disk.read(&note).as_deref(), Some("two"));

    two.press("ctrl-h");

    let saved = two.core.disk.read(&note).unwrap();
    assert_eq!(saved.trim_end(), "two");
}

/// Shows all of version A, which an agent has changed and nobody saved, under the first note.
fn with_unsaved_code_in_the_notes() -> TwoBuffers {
    let mut two = side_by_side("a wish\n");
    two.core
        .agent_replaces(A_PATH, "self.time", "self.time.later()");
    let request = ShowCodeUnderRequest {
        document: DocumentName::new("notes").unwrap(),
        under: BlockNumber(1),
        code: vec![CodeToShow {
            file: FilePath::new(A_PATH).unwrap(),
            node: None,
        }],
    };
    show_code_under(&two.core.documents, &request).unwrap();
    pass_told_on(&two.core.protocol);
    two.take_until(Buffer::Notes, |notes| {
        let role = notes.blocks()[0].role.as_ref();
        role.is_some_and(|role| role.folded)
    });
    two.press("ctrl-l tab");
    assert!(two.view(Buffer::Notes).blocks()[1].unsaved);
    two
}

/// A person who leaves the notes has not said that the code is done.
#[test]
fn the_code_among_the_notes_is_not_saved_as_they_are_left() {
    let mut two = with_unsaved_code_in_the_notes();
    let sent = two.notes.requests_seen().len();
    two.press("ctrl-h");
    let asked = two.notes.requests_seen();
    assert!(!asked[sent..].contains(&Request::SaveNotes), "{asked:?}");

    two.press("ctrl-l i a escape ctrl-h");

    let saved = two.core.disk.read(FIRST_NOTE);
    assert_eq!(saved.as_deref(), Some("aa wish\n"));
    assert_eq!(two.core.disk.read(A_PATH).as_deref(), Some(VERSION_A));

    two.press("ctrl-l space w");
    let saved = two.core.disk.read(A_PATH).unwrap();
    assert!(saved.contains("self.time.later()"), "the key saves all");
}

/// No key has asked for the save, so the status row of the notes stays as it was.
#[test]
fn only_a_refused_save_of_the_notes_left_is_said() {
    let mut two = side_by_side("a wish\n");
    let said = |two: &TwoBuffers| two.buffers.frame_of(Buffer::Notes).status;
    let quiet = said(&two);

    two.press("ctrl-l");
    two.press_at_once("ctrl-h");
    assert!(two.buffers.settled(Buffer::Notes), "nothing is to be saved");
    assert_eq!(said(&two), quiet);

    two.press("ctrl-l i a escape ctrl-h");
    assert_eq!(
        two.core.disk.read(FIRST_NOTE).as_deref(),
        Some("aa wish\n"),
        "saved"
    );
    assert_eq!(said(&two), quiet);

    two.press("ctrl-l i b escape");
    two.core.disk.write(FIRST_NOTE, "of another program\n");
    two.press("ctrl-h");
    assert!(said(&two).contains("changed on disk"), "{}", said(&two));
}

/// The person has read the answer in the notes, and goes back.
#[test]
fn an_answer_that_came_in_the_notes_is_not_told_of_in_the_code() {
    let mut two = side_by_side("");
    two.press("space q w h y enter");
    two.core.task_agents.connects(0);
    two.press("ctrl-l");
    two.core.task_agents.is_done(0, "It is so.");
    let is_told = |view: &View| view.frame().status.contains("task 1 answered");
    two.take_until(Buffer::Code, is_told);

    two.press("ctrl-h");

    assert!(!is_told(two.view(Buffer::Code)));
}

/// The keys are pressed before the notes have heard of the line, and nothing ends the last line there.
#[test]
fn words_typed_ahead_at_the_end_stay_out_of_the_question_of_the_code() {
    let mut two = side_by_side("a wish");
    two.press("3 5 G space q w h y");
    two.press_at_once("enter ctrl-l G A x y z");
    two.settle();
    two.take_until(Buffer::Notes, |view| view.blocks().len() == 2);
    two.press("e n d escape");
    assert_eq!(
        two.listed_in_the_notes(),
        ["0 note: a wishxyzend", "0 question at_work: why"]
    );
}
