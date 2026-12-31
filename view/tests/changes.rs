//! What is one change, and so one undo; undo, redo and save. Unless a test says otherwise the view shows
//! version A of `fixed_clock.rs`, where `time` of line 36 is bytes 1033 to 1037.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Request, WireBlock, WireBlockChange, WireSavedFile,
};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use support::by_hand::{
    answered, block_after, change, pushed, refusal, refused, replacing, text_of_main, turned,
    typed_in_group, version,
};
use support::{
    A_PATH, Desk, VERSION_A, anchor_and_head, block, document, head, press, run, typed_at,
    view_of_blocks_with_mapping,
};

/// The built-in mapping with some keys more: `j k` leaves typing, as a person may have it, `ctrl-z`
/// undoes while typing, `z` types two letters with an edit each, and `Z` saves and closes the window.
const MAPPING: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
keys."ctrl-z" = "undo"
[[layer]]
when = "mode == normal and prompt == closed"
keys."z" = ["insert_text x", "insert_text y"]
keys."Z" = ["save", "quit"]
"#;

/// Where a desk's text is when it is not version A.
const TEXT_PATH: &str = "src/text.txt";

// --- What a test does ------------------------------------------------------------------------------

fn version_of(desk: &Desk) -> String {
    desk.view.blocks()[0].version[..8].to_string()
}

fn line_36(desk: &Desk) -> String {
    desk.text().lines().nth(35).unwrap().to_string()
}

/// The text and the head are these, and nothing is left to do.
fn assert_text(desk: &Desk, text: &str, at: usize) {
    assert_eq!((desk.text().as_str(), head(&desk.view)), (text, at));
    assert!(desk.view.settled());
}

/// A view of block 1, whose text is `text`, with [`MAPPING`]. The core's replies are given by hand.
fn view_of(text: &str) -> View {
    view_of_blocks_with_mapping(MAPPING, vec![block(1, text)])
}

/// The group that the edit asked for now names.
fn group_asked(view: &mut View) -> Option<u64> {
    match view.next_request() {
        Some(Request::TypeInBlocks { group, .. }) => group,
        other => panic!("the view asks for no edit: {other:?}"),
    }
}

fn undo_of_main() -> Request {
    Request::Undo {
        document: "main".to_string(),
    }
}

fn undone(changes: Vec<WireBlockChange>) -> Input {
    answered(turned(changes, &[], &[]))
}

fn by_an_agent(change: WireBlockChange) -> WireBlockChange {
    WireBlockChange {
        author: "session 1".to_string(),
        ..change
    }
}

// --- What is one undo ------------------------------------------------------------------------------

#[test]
fn what_is_typed_until_escape_is_one_undo() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("i n o w escape u");

    assert_eq!(version_of(&desk), "5613ed51");
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));

    desk.press("ctrl-r");

    assert_eq!(line_36(&desk), "        self.nowtime");
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
}

#[test]
fn what_is_typed_until_two_keys_that_leave_is_one_undo() {
    for keys in ["i a b j k u", "i a j b j k u"] {
        let mut desk = Desk::with_mapping(MAPPING, "c\n");

        desk.press(keys);

        assert_text(&desk, "c\n", 0);
        assert_eq!(desk.view.context("mode"), Some("normal"), "{keys}");
        desk.press("u");
        assert_eq!(desk.view.status(), "nothing to undo.", "{keys}");
    }
}

#[test]
fn two_changes_are_two_undos() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("i a escape i b escape");
    assert_eq!(line_36(&desk), "        self.batime");

    desk.press("u");
    assert_eq!(line_36(&desk), "        self.atime");
    desk.press("u");
    assert_eq!(version_of(&desk), "5613ed51");
}

#[test]
fn a_click_while_typing_begins_another_change() {
    let mut desk = Desk::on_text("one\ntwo\n");

    desk.press("i a");
    desk.view.take(Input::Click(Pointer { row: 2, column: 1 }));
    desk.press("b escape u");
    assert_text(&desk, "aone\ntwo\n", "aone\nt".len());

    desk.press("u");
    assert_text(&desk, "one\ntwo\n", 0);
}

#[test]
fn a_move_while_typing_begins_another_change() {
    let mut desk = Desk::on_text("one\n");

    desk.press("i a");
    run(&mut desk.view, "move left");
    desk.press("b escape u");
    assert_eq!(desk.text(), "aone\n");
    desk.press("u");
    assert_eq!(desk.text(), "one\n");

    // It does so from the prompt too.
    desk.press("i a");
    run(&mut desk.view, "ask_action");
    desk.press("m o v e space l e f t enter b escape u");
    assert_eq!(desk.text(), "aone\n");
}

#[test]
fn what_moves_no_head_leaves_the_change_open() {
    let mut desk = Desk::on_text("one\n");

    desk.press("i a");
    run(&mut desk.view, "show_keys");
    run(&mut desk.view, "show_keys");
    desk.view.take(Input::Wheel { rows: 1 });
    desk.press("b escape u");

    assert_text(&desk, "one\n", 0);
}

#[test]
fn a_push_does_not_close_a_change() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("i a");
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
    desk.take_pushes_up_to(2);
    desk.press("b");
    assert_eq!(line_36(&desk), "        self.abtime");
    desk.press("escape u");

    assert_eq!(line_36(&desk), "        self.time");
    assert_eq!(desk.text().matches("pub fn at_time(").count(), 1);
    assert_eq!(head(&desk.view), 1038);
}

#[test]
fn typing_nothing_is_no_change() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("i a escape i escape u");

    assert_eq!(version_of(&desk), "5613ed51");
}

/// A row that edits twice is one change, also where nothing is typed after it.
#[test]
fn the_edits_of_a_row_are_one_undo() {
    let mut desk = Desk::with_mapping(MAPPING, "b\n");
    desk.press("z z");
    assert_eq!(desk.text(), "xyxyb\n");

    desk.press("u");
    assert_text(&desk, "xyb\n", 2);
    desk.press("u");
    assert_text(&desk, "b\n", 0);
}

/// The row of `z` waits for the document, as its first reply has a gap. The wheel does not wait, and its
/// row ends meanwhile. The second edit still goes in the first one's group.
#[test]
fn a_wheel_that_turns_while_a_row_waits_leaves_its_change_open() {
    let mut view = view_of("b\n");
    press(&mut view, "z");
    assert_eq!(group_asked(&mut view), None);
    view.take(typed_in_group(1, vec![change(3, 0, "x")]));
    assert_eq!(view.next_request(), Some(text_of_main()));

    view.take(Input::Wheel { rows: 1 });
    view.take(document(vec![block_after(3, "xb\n")]));

    assert_eq!(group_asked(&mut view), Some(1));
}

#[test]
fn a_row_that_a_refusal_ends_closes_its_change() {
    let mut view = view_of("b\n");
    press(&mut view, "z");
    assert_eq!(group_asked(&mut view), None);
    view.take(typed_in_group(1, vec![change(1, 0, "x")]));
    assert_eq!(group_asked(&mut view), Some(1));
    view.take(refused("outside_the_block"));

    press(&mut view, "z");

    assert_eq!(group_asked(&mut view), None);
}

#[test]
fn a_letter_that_is_refused_leaves_the_change_open() {
    let mut view = view_of("b\n");
    press(&mut view, "i a");
    group_asked(&mut view);
    view.take(typed_in_group(1, vec![change(1, 0, "a")]));
    press(&mut view, "c");
    group_asked(&mut view);
    view.take(refused("text_changed"));

    press(&mut view, "d");

    assert_eq!(group_asked(&mut view), Some(1));
}

/// Another window's key has closed the group, and the change goes on in the one the reply names.
#[test]
fn a_change_goes_on_in_the_group_that_took_the_place_of_a_closed_one() {
    let mut view = view_of("d\n");
    press(&mut view, "i a");
    assert_eq!(group_asked(&mut view), None);
    view.take(typed_in_group(1, vec![change(1, 0, "a")]));

    press(&mut view, "b");
    assert_eq!(group_asked(&mut view), Some(1));
    view.take(refused("group_closed"));
    assert_eq!(group_asked(&mut view), None);
    view.take(typed_in_group(5, vec![change(2, 1, "b")]));

    press(&mut view, "c");
    assert_eq!(group_asked(&mut view), Some(5));
}

#[test]
fn a_key_typed_in_another_window_parts_a_change_in_two() {
    let mut desk = Desk::on_text("c\n");
    desk.press("i a");
    let elsewhere = typed_at(&desk.view.blocks()[0], 2, "o");
    send(&desk.core.protocol, &elsewhere).unwrap();
    desk.press("b escape");
    assert_eq!(desk.text(), "abco\n");

    desk.press("u");
    assert_text(&desk, "aco\n", 1);
    desk.press("2 u");
    assert_text(&desk, "c\n", 0);
}

// --- Undo and redo ---------------------------------------------------------------------------------

#[test]
fn an_undo_while_typing_closes_the_change() {
    let mut desk = Desk::with_mapping(MAPPING, "c\n");

    desk.press("i a ctrl-z");
    assert_text(&desk, "c\n", 0);
    assert_eq!(desk.view.context("mode"), Some("insert"));
    desk.press("b");
    assert_text(&desk, "bc\n", 1);
    desk.press("escape u");
    assert_text(&desk, "c\n", 0);
}

#[test]
fn an_undo_that_is_refused_closes_the_change_too() {
    let mut view = view_of("b\n");
    press(&mut view, "i a");
    group_asked(&mut view);
    view.take(typed_in_group(1, vec![change(1, 0, "a")]));

    press(&mut view, "ctrl-z");
    assert_eq!(view.next_request(), Some(undo_of_main()));
    view.take(refused("changed_since"));
    assert_eq!(view.status(), "no.");

    press(&mut view, "c");
    assert_eq!(group_asked(&mut view), None);
}

#[test]
fn an_undo_that_is_refused_says_why() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("u");
    assert_eq!(desk.view.status(), "nothing to undo.");
    assert_eq!(head(&desk.view), 1033);
    assert!(desk.view.settled());

    desk.press("ctrl-r");
    assert_eq!(desk.view.status(), "nothing to redo.");
    desk.press("l");
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn a_count_takes_as_many_changes_back() {
    let mut desk = Desk::on_text("d\n");
    desk.press("i a escape i b escape i c escape");
    assert_eq!(desk.text(), "cbad\n");

    desk.press("2 u");
    assert_text(&desk, "ad\n", 0);
    assert_eq!(desk.view.context("count"), Some("none"));
    desk.press("u 3 ctrl-r");
    assert_text(&desk, "cbad\n", 0);
    assert_eq!(desk.view.status(), "main  1 block");

    desk.press("9 u");
    assert_text(&desk, "d\n", 0);
    assert_eq!(desk.view.status(), "nothing to undo.");
}

/// The core forgets a group it refuses a second time, so going on would lose one with no word of it.
#[test]
fn a_count_of_undos_stops_at_the_first_refusal() {
    let mut view = view_of("ab\n");
    press(&mut view, "3 u i");
    assert_eq!(view.next_request(), Some(undo_of_main()));
    assert_eq!(view.next_request(), None);
    view.take(undone(vec![replacing(1, (0, 1), "")]));
    assert_eq!(view.next_request(), Some(undo_of_main()));

    view.take(refused("changed_since"));

    assert_eq!(view.next_request(), None);
    assert!(view.settled());
    assert_eq!(view.blocks()[0].text, "b\n");
    // The key in line was taken after them.
    assert_eq!(view.context("mode"), Some("insert"));
}

/// The cursor goes to where the person's text changed, not to what an agent did before it, and what
/// comes after that takes the place along. Of several places it is the topmost.
#[test]
fn the_cursor_goes_to_the_topmost_edit_of_a_person() {
    let mut view = view_of("one two\n");
    press(&mut view, "u");
    view.next_request();

    view.take(undone(vec![
        by_an_agent(change(1, 0, "zz")),
        // Changed outside the block.
        WireBlockChange {
            edits: Vec::new(),
            ..change(2, 0, "")
        },
        replacing(3, (8, 9), ""),
        replacing(4, (4, 5), ""),
        by_an_agent(change(5, 0, "z")),
        change(6, 6, "s"),
    ]));

    assert_eq!(view.blocks()[0].text, "zzzon stw\n");
    assert_eq!(head(&view), 5);
    assert_eq!(view.selections().len(), 1);
}

/// Change 1 came as a push before, so the first that is new is change 2.
#[test]
fn the_cursor_passes_over_a_change_that_is_there_already() {
    let mut view = view_of("one two\n");
    press(&mut view, "u");
    view.next_request();
    view.take(pushed(change(1, 0, "a")));

    view.take(undone(vec![change(1, 0, "a"), change(2, 5, "b")]));

    assert_eq!(view.blocks()[0].text, "aone btwo\n");
    assert_eq!(head(&view), 5);
}

/// Another window's undo can leave nothing in this block to go to.
#[test]
fn an_undo_that_changes_no_text_here_leaves_the_cursor() {
    let mut view = view_of("one two\n");
    press(&mut view, "w u");
    view.next_request();

    view.take(undone(vec![WireBlockChange {
        edits: Vec::new(),
        ..change(1, 0, "")
    }]));

    assert_eq!(head(&view), 4);
    assert!(view.settled());
}

#[test]
fn an_undo_shows_where_it_was() {
    let mut desk = Desk::on_version_a();
    desk.press("i a escape G");
    desk.view.take(Input::Resize { rows: 5 });

    desk.press("u");

    assert_eq!(head(&desk.view), 0);
    assert!(desk.view.frame().cursor.is_some());
}

/// The copy is at change 0 and the reply starts at change 3. The document is read before the second
/// undo is sent, and the cursor goes to its place in it.
#[test]
fn an_undo_with_a_gap_has_the_document_read_again() {
    let mut view = view_of("one two\n");
    press(&mut view, "2 u");
    view.next_request();

    view.take(undone(vec![replacing(3, (4, 5), "")]));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block_after(3, "one wo\n")]));

    assert_eq!(head(&view), 4);
    assert_eq!(view.next_request(), Some(undo_of_main()));
    view.take(undone(vec![replacing(4, (1, 2), "")]));
    assert_eq!(
        (view.blocks()[0].text.as_str(), head(&view)),
        ("oe wo\n", 1)
    );
    assert!(view.settled());
}

/// The finding moved an edge of block 1, and the news of it is still on its way. So the change, which goes on
/// from the version here, is counted in another text than the one here. The next key names the finding
/// of the text it is typed in.
#[test]
fn a_change_after_another_finding_has_the_document_read_again() {
    let mut view = view_of("one two\n");
    let after_the_finding = WireBlockChange {
        finding: 1,
        ..change(1, 0, "x")
    };

    view.take(pushed(after_the_finding));

    assert_eq!(view.blocks()[0].text, "one two\n");
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![WireBlock {
        finding: 1,
        ..block_after(1, "xtwo\n")
    }]));
    press(&mut view, "x");
    match view.next_request() {
        Some(Request::TypeInBlocks { edits, .. }) => assert_eq!(edits[0].finding, 1),
        other => panic!("the view asks for no edit: {other:?}"),
    }
}

/// An undo may have brought the saved text back, which the copy cannot tell here.
#[test]
fn an_undo_asks_whether_the_text_is_saved() {
    let unsaved = WireBlock {
        unsaved: true,
        ..block(1, "ab\n")
    };
    let mut view = view_of_blocks_with_mapping(MAPPING, vec![unsaved]);
    press(&mut view, "u");
    view.next_request();

    view.take(undone(vec![replacing(1, (0, 1), "")]));

    assert!(view.settled());
    assert!(view.wants_a_moment());
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), Some(text_of_main()));
}

#[test]
fn an_undo_back_to_the_saved_text_clears_the_mark() {
    let mut desk = Desk::on_text("b\n");
    desk.press("i a escape");
    assert!(desk.view.blocks()[0].unsaved);

    desk.press("u");

    assert!(!desk.view.blocks()[0].unsaved);
    assert!(!desk.view.wants_a_moment());
}

#[test]
fn keys_wait_for_an_undo() {
    let mut desk = Desk::on_text("b\n");
    desk.press("i a escape");

    desk.press_with_the_reply_held("u i c escape");
    assert_eq!(desk.text(), "ab\n");
    desk.let_the_reply_come();

    assert_text(&desk, "cb\n", 0);
}

#[test]
fn an_operator_that_waits_is_only_given_up() {
    for key in ["u", "ctrl-r"] {
        let mut view = view_of("ab\n");
        press(&mut view, "y");
        press(&mut view, key);
        assert_eq!(view.context("waiting"), Some("nothing"), "{key}");
        assert_eq!(view.next_request(), None, "{key}");
    }
}

/// One request is in flight at a time, and the wheel does not wait in line.
#[test]
fn a_wheel_that_undoes_does_nothing_while_a_row_waits() {
    let toml = "name = \"test\"\nparent = \"vim\"\n[[layer]]\nwheel = \"undo\"\n";
    let mut desk = Desk::with_mapping(toml, "b\n");
    desk.press("i a escape");

    desk.press_with_the_reply_held("i c");
    desk.view.take(Input::Wheel { rows: 1 });
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "cab\n");
}

#[test]
fn an_undo_before_the_document_has_come_waits_for_it() {
    let mut view = View::opening(None, Box::new(NoColors), default_mapping());
    press(&mut view, "u");
    assert_eq!(view.next_request(), None);

    view.take(document(vec![block(1, "b\n")]));

    assert_eq!(view.next_request(), Some(undo_of_main()));
}

/// The core never does this. If it did, the view would not wait for ever.
#[test]
fn an_answer_of_another_kind_ends_an_undo_and_a_save() {
    for (action, status) in [
        ("undo", "the core did not say whether the text was changed"),
        ("redo", "the core did not say whether the text was changed"),
        ("save", "the core did not say what was saved"),
    ] {
        let mut view = view_of("b\n");
        run(&mut view, action);
        view.next_request().unwrap();

        view.take(document(vec![block(1, "b\n")]));

        assert!(view.settled(), "{action}");
        assert_eq!(view.status(), status, "{action}");
    }
}

// --- Save ------------------------------------------------------------------------------------------

#[test]
fn save_says_what_happened() {
    let mut desk = Desk::on_version_a().at(0);
    desk.press("i / / space a escape");
    assert!(header(&desk.view).ends_with("  unsaved"));

    desk.press(": w enter");

    assert_eq!(desk.view.status(), format!("{A_PATH} saved"));
    assert_eq!(desk.core.disk.read(A_PATH), Some(desk.text()));
    assert!(!header(&desk.view).contains("unsaved"));

    desk.press(": w enter");
    assert_eq!(desk.view.status(), "nothing to save");

    desk.press("i b escape");
    desk.core.disk.write(A_PATH, VERSION_A);
    desk.press(": w enter");
    assert_eq!(
        desk.view.status(),
        format!("{A_PATH} changed on disk since it was opened.")
    );
    assert_eq!(desk.core.disk.read(A_PATH).as_deref(), Some(VERSION_A));
}

/// The row above the first block.
fn header(view: &View) -> String {
    match &view.frame().rows[0] {
        Row::Header { text, .. } => text.clone(),
        other => panic!("not a header: {other:?}"),
    }
}

#[test]
fn a_save_tells_of_every_file() {
    let mut view = view_of("b\n");
    run(&mut view, "save");
    view.next_request();

    view.take(answered(Answer::DocumentSaved {
        files: vec![saved("src/a.rs"), not_saved("src/b.rs"), saved("src/c.rs")],
    }));

    assert_eq!(
        view.status(),
        "src/a.rs saved; src/b.rs: no.; src/c.rs saved"
    );
}

fn saved(file: &str) -> WireSavedFile {
    WireSavedFile {
        file: file.to_string(),
        version: Some(version(0)),
        refusal: None,
    }
}

fn not_saved(file: &str) -> WireSavedFile {
    WireSavedFile {
        file: file.to_string(),
        version: None,
        refusal: Some(refusal("changed_on_disk", "no.")),
    }
}

/// `Z` saves and closes the window. It stays open to say what was not saved.
#[test]
fn a_row_goes_on_only_when_every_file_is_saved() {
    let of_files = |files| answered(Answer::DocumentSaved { files });
    for (reply, effect) in [
        (of_files(vec![saved("src/a.rs")]), Some(Effect::CloseWindow)),
        (of_files(vec![]), Some(Effect::CloseWindow)),
        (
            of_files(vec![saved("src/a.rs"), not_saved("src/b.rs")]),
            None,
        ),
        (refused("closed"), None),
    ] {
        let mut view = view_of("b\n");
        press(&mut view, "Z");
        view.next_request();
        view.take(reply);
        assert_eq!(view.next_effect(), effect);
        assert!(view.settled());
    }
}

/// Saving is no edit and moves no head, so what is typed after it is still the same change.
#[test]
fn a_save_while_typing_leaves_the_change_open() {
    let mut desk = Desk::on_text("c\n");

    desk.press("i a");
    run(&mut desk.view, "save");
    desk.let_the_reply_come();
    assert_eq!(desk.core.disk.read(TEXT_PATH).as_deref(), Some("ac\n"));
    desk.press("b escape u");

    assert_text(&desk, "c\n", 0);
}
