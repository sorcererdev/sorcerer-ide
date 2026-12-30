//! A window outlives its core: what the view does once the core has closed the connection, until there is
//! another and after that, and how a link is read for as long as the window runs.

mod support;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sorcerer_ide::protocol::commands::close_watching::close_watching;
use sorcerer_ide::protocol::messages::{Answer, LinkError, Message, Reply, Request, WireBlock};
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::in_process_core_link::InProcessCoreLink;
use sorcerer_ide_view::link::reading::{FromTheLink, Reading, read_for_ever, read_with_pauses};
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edits_sent};
use support::by_hand::{
    block_after, change, pushed, refusal, refused, text_of_main, typed, version,
};
use support::keys::assert_typed;
use support::{
    A_PATH, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, TestCore, VERSION_A, anchor_and_head, block,
    document, head, press, run, view_of_blocks_with_mapping,
};

const GONE: &str = "the core is not answering; trying again";
const GONE_WITH_AN_EDIT: &str =
    "the core is not answering; trying again. Look at the last thing you typed";
const OPEN_WITH_AN_EDIT: &str = "main  1 block. Look at the last thing you typed";

const VIM: &str = "name = \"test\"\nparent = \"vim\"\n";

// --- What a test does ------------------------------------------------------------------------------

/// A view of `blocks` by hand, settled, with the built-in mapping. It was opened with no file.
fn view_of(blocks: Vec<WireBlock>) -> View {
    view_of_blocks_with_mapping(VIM, blocks)
}

/// The same block, of the file `file`.
fn in_file(file: &str, block: WireBlock) -> WireBlock {
    WireBlock {
        file: file.to_string(),
        ..block
    }
}

/// Another connection opens, and the document it gives has `blocks`.
fn opened_with(view: &mut View, blocks: Vec<WireBlock>) {
    view.take(Input::LinkOpened);
    view.take(document(blocks));
}

/// Nothing is to be sent, and nothing waits: the next key is taken at once.
fn assert_nothing_waits(view: &mut View) {
    assert_eq!(view.next_request(), None);
    assert!(view.settled());
    assert!(!view.wants_a_moment());
}

// --- What was in flight ----------------------------------------------------------------------------

#[test]
fn an_edit_in_flight_is_not_sent_again() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i");
    desk.press_with_the_reply_held("a");
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE_WITH_AN_EDIT);
    assert_eq!(
        desk.text(),
        "one\n",
        "the view does not know that it was made"
    );
    assert_nothing_waits(&mut desk.view);

    desk.connect_again();
    assert_typed(&desk, "aone\n", 0, "insert");
    assert!(edits_sent(&desk).is_empty(), "nothing is sent again");
    assert_eq!(desk.view.status(), OPEN_WITH_AN_EDIT);

    desk.press("escape i b escape");
    assert_typed(&desk, "baone\n", 0, "normal");
    assert_eq!(edits_sent(&desk).len(), 1);
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn an_edit_that_the_core_never_took() {
    let mut desk = Desk::on_text("one\n");
    press(&mut desk.view, "i a");
    assert!(desk.view.next_request().is_some(), "it is lost on its way");

    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE_WITH_AN_EDIT);

    desk.connect_again();
    assert_typed(&desk, "one\n", 0, "insert");
    assert!(edits_sent(&desk).is_empty());

    desk.press("b escape");
    assert_typed(&desk, "bone\n", 0, "normal");
}

/// An undo may have been made too, and it is about the last thing typed.
#[test]
fn an_undo_in_flight_is_not_sent_again() {
    let mut desk = Desk::on_text("one\n");
    desk.press("x x");
    desk.press_with_the_reply_held("2 u");
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE_WITH_AN_EDIT);

    desk.connect_again();
    assert_eq!(desk.text(), "ne\n");
    assert_eq!(desk.link.requests_seen().len(), 1, "only the `Watch`");

    desk.press("u");
    assert_eq!(desk.text(), "one\n");
}

/// What a row still had to do goes with it, and so do the keys behind it.
#[test]
fn the_rest_of_the_row_and_the_line_are_dropped() {
    let mut desk = Desk::on_text("one two\nend\n");
    desk.press_with_the_reply_held("c w a b : q enter");
    desk.view.take(Input::Click(Pointer { row: 1, column: 5 }));
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_nothing_waits(&mut desk.view);

    desk.connect_again();
    assert_typed(&desk, " two\nend\n", 0, "normal");
    assert_eq!(desk.view.next_effect(), None, "`q` was in line");
    assert!(edits_sent(&desk).is_empty());
}

#[test]
fn a_save_in_flight_is_not_an_edit() {
    let mut desk = Desk::on_text("one\n");
    desk.press("x");
    desk.press_with_the_reply_held(": w enter");
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE);

    desk.connect_again();
    assert!(!desk.view.blocks()[0].unsaved);
    assert_eq!(desk.view.status(), "main  1 block");
}

/// The row ends with the connection. What the window then says of the clipboard is for nobody.
#[test]
fn a_paste_that_waits_for_the_clipboard() {
    for (paste, mode) in [("p", "normal"), ("cmd-v", "normal"), ("i cmd-v", "insert")] {
        let mut desk = Desk::on_text("one\n");
        desk.press("y l");
        press(&mut desk.view, paste);
        assert_eq!(desk.view.next_effect(), Some(Effect::ReadClipboard));

        desk.lose_the_connection();
        assert_eq!(desk.view.status(), GONE);
        assert_eq!(desk.view.context("count"), Some("none"));
        desk.view.take(Input::Clipboard(Some("late".to_string())));
        assert_nothing_waits(&mut desk.view);

        desk.connect_again();
        desk.view.take(Input::Clipboard(Some("late".to_string())));
        assert_typed(&desk, "one\n", 0, mode);
        desk.press("escape p");
        assert_eq!(desk.text(), "oone\n");
    }
}

// --- Look at the last thing you typed --------------------------------------------------------------

/// Somebody who types `hello` over a close presses its last keys while the core is gone. They are to read
/// that it did not all arrive.
#[test]
fn what_was_typed_stays_in_doubt_until_the_text_can_be_read() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "i h");
    assert!(view.next_request().is_some());
    press(&mut view, "e l");

    view.take(Input::LinkClosed);
    assert_eq!(view.status(), GONE_WITH_AN_EDIT);
    for key in ["l", "o", "escape"] {
        press(&mut view, key);
        assert_eq!(view.status(), GONE_WITH_AN_EDIT, "{key}");
    }
    run(&mut view, "prompt_accept");
    assert_eq!(
        view.status(),
        "prompt_accept cannot run now. Look at the last thing you typed"
    );

    view.take(Input::LinkOpened);
    press(&mut view, "l");
    assert_eq!(
        view.status(),
        "prompt_accept cannot run now. Look at the last thing you typed"
    );
    view.take(document(vec![block_after(1, "hone\n")]));
    assert!(view.status().ends_with("Look at the last thing you typed"));

    press(&mut view, "h");
    assert_eq!(view.status(), "main  1 block");
}

/// The key after it is enough, also where it waits behind another.
#[test]
fn a_key_in_line_after_the_document_ends_the_doubt() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "x");
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    press(&mut view, "x");
    view.take(document(vec![block(1, "one\n")]));
    assert!(view.next_request().is_some());
    assert_eq!(view.status(), OPEN_WITH_AN_EDIT);

    press(&mut view, "x");
    assert_eq!(view.status(), "main  1 block");
}

/// Behind a save nothing was in flight that changes the text, but what was typed is lost.
#[test]
fn keys_in_line_are_in_doubt_too() {
    let mut desk = Desk::on_text("one\n");
    desk.press_with_the_reply_held(": w enter i a b c escape");
    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE_WITH_AN_EDIT);
    desk.connect_again();
    assert_eq!(desk.view.status(), OPEN_WITH_AN_EDIT);

    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    press(&mut view, "x");
    view.take(Input::LinkClosed);
    assert_eq!(view.status(), GONE_WITH_AN_EDIT);
}

/// With nothing typed that has no answer there is nothing to look at, whatever is pressed meanwhile.
#[test]
fn nothing_is_in_doubt_when_nothing_was_typed() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i a escape");
    desk.press_with_the_reply_held(": w enter");
    desk.view.take(Input::Click(Pointer { row: 1, column: 1 }));

    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE);
    press(&mut desk.view, "x l");
    assert_eq!(desk.view.status(), GONE);

    desk.connect_again();
    assert_eq!(desk.view.status(), "main  1 block");
}

/// They were for its rows, and would have typed nothing.
#[test]
fn keys_that_wait_for_the_tree_are_no_typing_in_doubt() {
    let mut desk = Desk::on_text("one\n");
    desk.press_with_the_reply_held("space e j l");

    desk.lose_the_connection();

    assert_eq!(desk.view.status(), GONE);
    desk.connect_again();
    assert_ne!(desk.view.status(), OPEN_WITH_AN_EDIT);
}

/// The text it took out is in the register only once the core has said that it made the edit.
#[test]
fn a_paste_in_flight_leaves_the_clipboard() {
    let mut desk = Desk::on_text("one two\n");
    desk.press("y l w v e");
    desk.press_with_the_reply_held("p");
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    desk.connect_again();

    assert_eq!(desk.text(), "one o\n");
    assert_eq!(desk.clipboard.text.as_deref(), Some("o"));
}

// --- While there is no core ------------------------------------------------------------------------

#[test]
fn moving_works_while_the_core_is_gone() {
    let mut desk = Desk::on_text("one two\nthree\n");
    desk.lose_the_connection();
    assert_eq!(desk.view.status(), GONE);

    desk.press("j");
    assert_eq!(head(&desk.view), 8);

    for keys in [
        "x",
        "d d",
        "o",
        "i a escape",
        "p",
        "u",
        "ctrl-r",
        ".",
        ": w enter",
        "\" + p",
        "v d escape",
        "cmd-v",
        "cmd-x",
        "i cmd-v escape",
    ] {
        press(&mut desk.view, keys);
        assert_eq!(desk.view.status(), GONE, "{keys}");
        assert_nothing_waits(&mut desk.view);
        assert_eq!(desk.view.context("mode"), Some("normal"), "{keys}");
        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{keys}");
        assert_eq!(desk.text(), "one two\nthree\n");
    }
    assert_eq!(desk.view.next_effect(), None);

    press(&mut desk.view, "k w y i w");
    let copied = Effect::ToClipboard("two".to_string());
    assert_eq!(desk.view.next_effect(), Some(copied));
    desk.view.take(Input::Click(Pointer { row: 1, column: 1 }));
    assert_eq!(head(&desk.view), 1);
    press(&mut desk.view, ": q enter");
    assert_eq!(desk.view.next_effect(), Some(Effect::CloseWindow));
}

/// By name it is said in the same words.
#[test]
fn an_action_asked_for_by_name_while_the_core_is_gone() {
    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(Input::LinkClosed);

    for action in ["delete_back", "insert_text a", "undo", "save", "repeat"] {
        run(&mut view, action);
        assert_eq!(view.status(), GONE, "{action}");
        assert_nothing_waits(&mut view);
    }
    run(&mut view, "prompt_accept");
    assert_eq!(view.status(), "prompt_accept cannot run now");
}

/// The list says what can be pressed, and there is no use in `x` now.
#[test]
fn the_list_of_keys_while_the_core_is_gone() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "space ?");
    let lists = |view: &View, keys: &str| {
        let lines = view.frame().keys.unwrap();
        lines.iter().any(|line| line.keys == keys)
    };
    assert!(lists(&view, "x") && lists(&view, "y"));

    view.take(Input::LinkClosed);
    assert!(!lists(&view, "x") && lists(&view, "y"));

    opened_with(&mut view, vec![block(1, "one\n")]);
    assert!(lists(&view, "x"));
}

/// `c` on a selection means a change of it, core or not. It does not come to mean what `c` is where nothing
/// is selected, which would leave the text and type beside it.
#[test]
fn a_key_keeps_its_meaning_while_the_core_is_gone() {
    let mut view = view_of(vec![block(1, "one two\n")]);
    press(&mut view, "v e");
    let selected = anchor_and_head(&view);
    view.take(Input::LinkClosed);

    for key in ["c", "d", "x", "p"] {
        press(&mut view, key);
        assert_eq!(view.context("mode"), Some("visual"), "{key}");
        assert_eq!(anchor_and_head(&view), selected, "{key}");
        assert_eq!(view.status(), GONE, "{key}");
    }
    press(&mut view, "space ?");
    let lines = view.frame().keys.unwrap();
    assert!(!lines.iter().any(|line| line.keys == "c"));

    opened_with(&mut view, vec![block(1, "one two\n")]);
    press(&mut view, "c");
    let ((start, end), text, _) = edit_and_group_asked(&mut view);
    assert_eq!((start, end, text.as_str()), (0, 3, ""));
}

/// A message that was read before the close, and a moment asked for before it, come too late.
#[test]
fn what_comes_late_changes_nothing() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "i a");
    assert!(view.next_request().is_some());
    view.take(Input::LinkClosed);

    view.take(typed(vec![change(1, 0, "a")]));
    view.take(pushed(change(3, 0, "z")));
    view.take(refused("no_such_block"));
    view.take(Input::AMomentPassed);

    assert_eq!(view.blocks()[0].text, "one\n");
    assert_eq!(view.status(), GONE_WITH_AN_EDIT);
    assert_nothing_waits(&mut view);
}

/// A mark in doubt has the document read again in a moment, but not from a core that is gone.
#[test]
fn a_mark_in_doubt_is_not_asked_for_while_the_core_is_gone() {
    let unsaved = WireBlock {
        unsaved: true,
        ..block(1, "one\n")
    };
    let mut view = view_of(vec![unsaved.clone()]);
    view.take(pushed(change(1, 0, "x")));
    assert!(view.wants_a_moment());

    view.take(Input::LinkClosed);
    assert_nothing_waits(&mut view);
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), None);

    // The document of the next connection says whether it is saved.
    opened_with(&mut view, vec![unsaved]);
    assert_nothing_waits(&mut view);
}

/// The blanks that `o` gave stay when the connection closes: they were given in a change that has closed.
#[test]
fn a_given_indent_when_the_connection_closes() {
    let mut desk = Desk::on_text("  a\nb\n");
    desk.press("o");
    desk.lose_the_connection();

    press(&mut desk.view, "escape");
    assert_nothing_waits(&mut desk.view);

    desk.connect_again();
    assert_typed(&desk, "  a\n  \nb\n", 5, "normal");
}

// --- Keys that began before ------------------------------------------------------------------------

#[test]
fn a_sequence_that_has_begun_goes_on() {
    let mut desk = Desk::on_text("one\ntwo\n").at(4);
    desk.press("g");

    desk.lose_the_connection();
    assert_eq!(desk.view.pending_keys(), "g");
    desk.connect_again();
    desk.press("g");

    assert_eq!(head(&desk.view), 0);
}

/// Were the operator given up without a word, `i w` would type a `w`.
#[test]
fn an_operator_that_waits_goes_on() {
    let mut desk = Desk::on_text("one two\n");
    desk.press("d i");
    desk.lose_the_connection();
    desk.connect_again();
    desk.press("w");
    assert_typed(&desk, " two\n", 0, "normal");

    desk.press("d");
    desk.lose_the_connection();
    press(&mut desk.view, "w");
    assert_eq!(desk.view.status(), GONE);
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_eq!(head(&desk.view), 0);
    assert_nothing_waits(&mut desk.view);

    press(&mut desk.view, "y w");
    assert_eq!(desk.view.register().unwrap().text, " ");
}

// --- Once there is a connection again --------------------------------------------------------------

/// With a core that has no document yet, the block of the file is added as at the start.
#[test]
fn a_core_started_again_gets_the_file_again() {
    let mut desk = Desk::on_version_a();
    desk.press("x");
    desk.lose_the_connection();
    desk.start_the_core_again();
    desk.connect_again();

    assert_typed(&desk, VERSION_A, 0, "normal");
    assert_eq!(desk.view.blocks()[0].file, A_PATH);
    let said = format!("the core was started again: unsaved edits in {A_PATH} are lost");
    assert_eq!(desk.view.status(), said);
    let asked = desk.link.requests_seen();
    assert!(
        matches!(
            asked.as_slice(),
            [
                Request::Watch { .. },
                Request::Nodes { .. },
                Request::AddBlock { .. },
                Request::DocumentText { .. }
            ]
        ),
        "{asked:?}"
    );

    desk.press("u");
    assert_eq!(desk.view.status(), "nothing to undo.");
    desk.press("i b escape u");
    assert_eq!(desk.text(), VERSION_A);
}

/// Block `number`, of a file of its own, as it is after change 3 with that not saved.
fn unsaved(number: u64) -> WireBlock {
    WireBlock {
        number,
        file: format!("src/{number}.rs"),
        unsaved: true,
        ..block_after(3, "typed\n")
    }
}

/// The same block as a core that has just started gives it, with what is on the disk.
fn as_on_the_disk(block: WireBlock) -> WireBlock {
    WireBlock {
        text: "saved\n".to_string(),
        version: version(0),
        last_change: 0,
        unsaved: false,
        ..block
    }
}

/// A core that dies takes what was not saved with it. The third file here had nothing unsaved. Of the second the
/// new core finds no block, as that was never saved.
#[test]
fn edits_that_went_with_a_core_are_said_until_the_next_key() {
    let saved = WireBlock {
        unsaved: false,
        ..unsaved(3)
    };
    let lost = WireBlock {
        state: "lost".to_string(),
        text: String::new(),
        ..as_on_the_disk(unsaved(2))
    };
    for (second, said) in [
        (unsaved(2), "in 2 files"),
        (as_on_the_disk(unsaved(2)), "in src/1.rs"),
    ] {
        let mut view = view_of(vec![unsaved(1), second, saved.clone()]);
        view.take(Input::LinkClosed);
        assert_eq!(view.status(), GONE);

        let read = [as_on_the_disk(unsaved(1)), lost.clone(), saved.clone()];
        opened_with(&mut view, read.to_vec());

        let said = format!("the core was started again: unsaved edits {said} are lost");
        assert_eq!(view.status(), said);
        press(&mut view, "l");
        assert_eq!(view.status(), "main  3 blocks");
    }
}

/// The core that is there still has them, though somebody may have typed on or saved since. One that was started
/// again has them where they had been saved.
#[test]
fn nothing_is_said_to_be_lost_that_is_there() {
    let typed_on = WireBlock {
        version: version(4),
        last_change: 4,
        ..unsaved(1)
    };
    let saved_since = WireBlock {
        unsaved: false,
        ..unsaved(1)
    };
    let started_again = WireBlock {
        last_change: 0,
        ..saved_since.clone()
    };
    for read in [unsaved(1), typed_on, saved_since, started_again] {
        let mut view = view_of(vec![unsaved(1)]);
        view.take(Input::LinkClosed);
        opened_with(&mut view, vec![read]);
        assert_eq!(view.status(), "main  1 block");
    }

    let mut desk = Desk::on_version_a();
    desk.press("x : w enter l");
    desk.lose_the_connection();
    let saved = desk.core.disk.read(A_PATH).unwrap();
    desk.start_the_core_again();
    desk.core.disk.write(A_PATH, &saved);
    desk.connect_again();
    assert_eq!(desk.view.status(), "main  1 block");
}

/// The change that was open closes with the connection, and is the one to repeat.
#[test]
fn the_open_change_is_closed_and_the_record_kept() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i a");
    desk.lose_the_connection();
    let recorded: Vec<String> = {
        let record = desk.view.recorded_change().unwrap();
        record.actions.iter().map(|action| action.text()).collect()
    };
    assert_eq!(recorded, ["set mode insert", "cancel", "insert_text a"]);
    desk.connect_again();

    press(&mut desk.view, "b");
    let (_, text, group) = edit_and_group_asked(&mut desk.view);
    assert_eq!((text.as_str(), group), ("b", None));
}

#[test]
fn what_was_typed_before_and_after_are_two_undos() {
    let mut desk = Desk::on_text("one\n");
    desk.press("i a");
    desk.lose_the_connection();
    desk.connect_again();

    desk.press("b escape");
    assert_eq!(desk.text(), "abone\n");
    desk.press("u");
    assert_eq!(desk.text(), "aone\n");
    desk.press("u");
    assert_eq!(desk.text(), "one\n");
}

/// The text is another by now. The cursor is at the nearest place, and what is typed goes in there.
#[test]
fn the_first_key_lands_where_the_cursor_is_shown() {
    let mut view = view_of(vec![block(1, "one\ntwo three\n")]);
    press(&mut view, "j 4 l i");
    assert_eq!(head(&view), 8);
    view.take(Input::LinkClosed);

    // Byte 8 is now behind the last line end, and is drawn at the end of `two`.
    opened_with(&mut view, vec![block_after(7, "one\ntwo\n")]);
    assert_eq!(anchor_and_head(&view), (7, 7));

    press(&mut view, "a");
    let ((start, end), text, _) = edit_and_group_asked(&mut view);
    assert_eq!((start, end, text.as_str()), (7, 7, "a"));
}

#[test]
fn a_selection_stays_selected() {
    let mut view = view_of(vec![block(1, "one\ntwo three\n")]);
    press(&mut view, "j v e");
    view.take(Input::LinkClosed);
    press(&mut view, "l");

    opened_with(&mut view, vec![block_after(7, "one\ntwo four\n")]);

    assert_eq!(anchor_and_head(&view), (4, 7));
    assert_eq!(view.context("mode"), Some("visual"));
}

/// Selections of `abcdef\r\nxyz\r\n` of which one end is at byte 3, which the text has as another when it
/// is read again: the keys that make one, the text then, and the anchor and the head in it.
const ENDS_WITH_NO_PLACE: [(&str, &str, (usize, usize)); 3] = [
    // Byte 3 is between the `\r` and the `\n`.
    ("3 l v l", "ab\r\nxyz\r\n", (2, 4)),
    ("4 l v h", "ab\r\nxyz\r\n", (4, 2)),
    // Byte 3 is inside the `é`.
    ("3 l v 2 l", "abéxyz\r\n", (2, 5)),
];

/// Another window took `cdef` out meanwhile. A line end and a character stay whole: `d` takes the whole of
/// one, and leaves no half of it.
#[test]
fn a_selection_never_ends_inside_a_line_end_or_a_character() {
    for (keys, text, ends) in ENDS_WITH_NO_PLACE {
        let mut view = view_of(vec![block(1, "abcdef\r\nxyz\r\n")]);
        press(&mut view, keys);
        view.take(Input::LinkClosed);
        opened_with(&mut view, vec![block_after(7, text)]);
        assert_eq!(anchor_and_head(&view), ends, "{keys}");
    }

    let mut view = view_of(vec![block(1, "abcdef\r\nxyz\r\n")]);
    press(&mut view, "3 l v l");
    view.take(Input::LinkClosed);
    opened_with(&mut view, vec![block_after(7, "ab\r\nxyz\r\n")]);
    press(&mut view, "d");
    let ((start, end), text, _) = edit_and_group_asked(&mut view);
    assert_eq!((start, end, text.as_str()), (2, 5, ""));
    assert_eq!(view.register().unwrap().text, "\r\nx");
}

/// The same with no close: a push that leaves a gap in the numbers has the document read again.
#[test]
fn nor_when_the_document_is_read_again() {
    for (keys, text, ends) in ENDS_WITH_NO_PLACE {
        let mut view = view_of(vec![block(1, "abcdef\r\nxyz\r\n")]);
        press(&mut view, keys);
        view.take(pushed(change(3, 0, "z")));
        assert_eq!(view.next_request(), Some(text_of_main()), "{keys}");
        view.take(document(vec![block_after(3, text)]));
        assert_eq!(anchor_and_head(&view), ends, "{keys}");
    }
}

/// A core that was started again numbers its blocks anew: the number alone says nothing.
#[test]
fn a_selection_stays_only_in_the_block_it_was_in() {
    let both = || vec![block(1, "one\n"), in_file("src/b.rs", block(2, "two\n"))];
    let in_the_second = || {
        let mut view = view_of(both());
        press(&mut view, "j l");
        view.take(Input::LinkClosed);
        view
    };
    let place = |view: &View| {
        let at = view.selections()[0].head();
        (at.block, at.byte)
    };

    let mut view = in_the_second();
    opened_with(&mut view, both());
    assert_eq!(place(&view), (2, 1));

    let mut view = in_the_second();
    opened_with(
        &mut view,
        vec![block(1, "one\n"), in_file("src/c.rs", block(2, "two\n"))],
    );
    assert_eq!(place(&view), (1, 0));

    let mut view = in_the_second();
    opened_with(&mut view, vec![in_file("src/b.rs", block(5, "two\n"))]);
    assert_eq!(place(&view), (5, 0));
}

/// The window was started on version A, whose block is at the top. It goes there when it opens, and not again.
#[test]
fn the_cursor_stays_on_its_text_though_the_window_was_started_on_another_file() {
    let mut desk = Desk::on_version_a();
    let first_line = SYSTEM_CLOCK.lines().next().unwrap();
    desk.core.add_at_the_bottom(SYSTEM_CLOCK_PATH, first_line);
    desk.take_pushes_until_blocks(2);
    desk.press("G l l");
    let before = desk.view.selections().to_vec();
    assert_eq!(before[0].head().block, desk.view.blocks()[1].number);

    desk.lose_the_connection();
    desk.connect_again();

    assert_eq!(desk.view.selections(), before);
}

/// They are taken once the document has come, in its text.
#[test]
fn keys_pressed_before_the_document_has_come() {
    let mut view = view_of(vec![block(1, "one\n")]);
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    assert!(!view.settled());

    press(&mut view, "l x");
    assert_eq!(view.next_request(), None);
    assert_eq!(head(&view), 0);

    view.take(document(vec![block_after(4, "two\n")]));
    let ((start, end), text, _) = edit_and_group_asked(&mut view);
    assert_eq!((start, end, text.as_str()), (1, 2, ""));
}

/// It says so again, still asks to look at what was typed, and keeps no key for later.
#[test]
fn the_new_connection_closes_before_the_document_has_come() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "l i a");
    assert!(view.next_request().is_some());
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    assert_eq!(view.status(), GONE_WITH_AN_EDIT);

    press(&mut view, "b");
    view.take(Input::LinkClosed);
    assert_eq!(view.status(), GONE_WITH_AN_EDIT);
    assert_nothing_waits(&mut view);

    opened_with(&mut view, vec![block(1, "one\n")]);
    assert_eq!(head(&view), 1);
    assert_eq!(view.status(), OPEN_WITH_AN_EDIT);
    assert_nothing_waits(&mut view);
    press(&mut view, "escape");
    assert_eq!(view.status(), "main  1 block");
}

/// The wheel waits for nothing, so where it is bound to an edit it makes none in a text that is about to go.
#[test]
fn a_wheel_that_edits_before_the_document_has_come() {
    let toml = "name = \"test\"\nparent = \"vim\"\n[[layer]]\nwheel = \"insert_text w\"\n";
    let mut view = view_of_blocks_with_mapping(toml, vec![block(1, "one\n")]);
    view.take(Input::LinkClosed);
    view.take(Input::Wheel { rows: 1 });
    view.take(Input::LinkOpened);
    view.take(Input::Wheel { rows: 1 });

    view.take(document(vec![block(1, "one\n")]));
    assert_nothing_waits(&mut view);

    view.take(Input::Wheel { rows: 1 });
    assert_eq!(edit_and_group_asked(&mut view).1, "w");
}

#[test]
fn a_file_that_the_core_refuses_when_connecting_again() {
    let mut desk = Desk::on_version_a();
    desk.lose_the_connection();
    desk.start_the_core_again();
    desk.core
        .disk
        .write_bytes(A_PATH, &[0x66, 0x6e, 0xff, 0xfe]);
    let refused = desk.core.refusal_of_the_file(A_PATH);

    desk.connect_again();

    assert_eq!(desk.view.status(), refused.text);
    assert!(desk.view.blocks().is_empty());
    press(&mut desk.view, "x");
    assert_nothing_waits(&mut desk.view);
}

/// What the core says of the file is there to read, and so is what became of the typing.
#[test]
fn a_refused_file_and_an_edit_in_doubt() {
    let mut view = view_of(vec![block(1, "one\n")]);
    press(&mut view, "i a");
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);

    view.take(refused("no_such_document"));

    let status = view.status().to_string();
    assert!(!status.starts_with(GONE), "{status}");
    assert!(
        status.ends_with(". Look at the last thing you typed"),
        "{status}"
    );
    assert!(!status.contains(".."), "{status}");
}

/// Nobody has pressed a key, so nobody has read what the window said of the person's mapping file.
#[test]
fn a_notice_from_before_the_close() {
    let blocks = || vec![block(1, "one\n")];
    let mut view = view_of(blocks()).with_notice("a fault".to_string());
    view.take(Input::LinkClosed);
    assert_eq!(view.status(), GONE);
    view.take(Input::LinkOpened);
    view.take(Input::LinkClosed);
    opened_with(&mut view, blocks());
    assert_eq!(view.status(), "a fault");

    view.take(Input::LinkClosed);
    press(&mut view, "l");
    opened_with(&mut view, blocks());
    assert_eq!(view.status(), "main  1 block");
}

/// The place that was clicked is in a text that is there no more.
#[test]
fn a_click_stays_only_in_the_block_it_was_in() {
    let both = |file: &str| vec![block(1, "one\n"), in_file(file, block(2, "two\n"))];
    let clicked_with = |file_then: &str| {
        let mut view = view_of(both("src/b.rs"));
        view.take(Input::LinkClosed);
        view.take(Input::LinkOpened);
        view.take(Input::Click(Pointer { row: 4, column: 1 }));
        view.take(document(both(file_then)));
        view.selections()[0].head().block
    };

    assert_eq!(clicked_with("src/b.rs"), 2);
    assert_eq!(clicked_with("src/d.rs"), 1);
}

/// The connection closes after each key of some rows of keys, with what that key asked for done by the core
/// or lost on its way. Nothing is left waiting, the text is the core's, and one key types one character
/// where the cursor is.
#[test]
fn the_connection_closes_at_any_key() {
    let rows_of_keys = [
        "d i w . u ctrl-r",
        "2 c w a enter b backspace escape j .",
        "o x escape O escape u u",
        "y w \" + p l",
        "v e y V p d d 3 P",
        "g g f t d t r : w enter",
        "\" + 2 x \" + . : u n d o enter",
        "i a cmd-v cmd-c cmd-x escape V cmd-c cmd-v v cmd-x",
    ];
    for keys in rows_of_keys {
        let keys: Vec<&str> = keys.split(' ').collect();
        for last in 0..keys.len() {
            for is_done in [true, false] {
                let case = format!("{} done: {is_done}", keys[..=last].join(" "));
                let mut desk = Desk::on_text("  one two\n(three four)\nfive\n");
                keys[..last].iter().for_each(|key| desk.press(key));
                if is_done {
                    desk.press_with_the_reply_held(keys[last]);
                    desk.wait_until_the_core_has_answered();
                } else {
                    press(&mut desk.view, keys[last]);
                    desk.view.next_request();
                }

                desk.lose_the_connection();
                assert_nothing_waits(&mut desk.view);
                desk.connect_again();
                assert!(edits_sent(&desk).is_empty(), "{case}");
                assert!(desk.view.settled(), "{case}");

                desk.press("escape escape i");
                let (before, at) = (desk.text(), head(&desk.view));
                desk.press("Z");
                let after = format!("{}Z{}", &before[..at], &before[at..]);
                assert_typed(&desk, &after, at + 1, "insert");
            }
        }
    }
}

// --- Reading for as long as the window runs --------------------------------------------------------

/// A link that gives what it was made with and is then closed. It takes any request.
struct ByHand(Mutex<VecDeque<Message>>);

impl ByHand {
    fn giving(messages: Vec<Message>) -> Arc<dyn CoreLink> {
        Arc::new(ByHand(Mutex::new(messages.into())))
    }
}

impl CoreLink for ByHand {
    fn ask(&self, _: &Request) -> Result<(), LinkError> {
        Ok(())
    }

    fn next(&self, _: Option<Instant>) -> Result<Option<Message>, LinkError> {
        let next = self.0.lock().unwrap().pop_front();
        next.map(Some).ok_or(LinkError::NoCore)
    }

    fn close(&self) {}
}

fn the_document() -> Message {
    match document(vec![block(1, "one\n")]) {
        Input::FromCore(message) => message,
        other => panic!("not from the core: {other:?}"),
    }
}

/// What was told, in a word or two.
fn in_words(told: &FromTheLink) -> &'static str {
    match told {
        FromTheLink::Message(message) => match &**message {
            Message::Reply(Reply::Ok(Answer::Document(_))) => "document",
            Message::Reply(_) => "another reply",
            Message::Push(_) => "push",
        },
        FromTheLink::Closed => "closed",
        FromTheLink::TryingAgain => "trying again",
        FromTheLink::Opened(_) => "opened",
    }
}

/// What reading `link` tells until it has told `last` for the `times`th time, when it is told to end.
/// `connect` is given how often it was called before.
fn told_until(
    (last, times): (&str, usize),
    link: Arc<dyn CoreLink>,
    connect: impl Fn(usize) -> Result<Arc<dyn CoreLink>, LinkError>,
    when_told: impl Fn(&str),
) -> Vec<&'static str> {
    let told = RefCell::new(Vec::new());
    let tries = Cell::new(0);
    let connect = || {
        tries.set(tries.get() + 1);
        connect(tries.get() - 1)
    };
    read_for_ever(link, connect, Duration::ZERO, |from_the_link| {
        let words = in_words(&from_the_link);
        told.borrow_mut().push(words);
        when_told(words);
        let so_often = told.borrow().iter().filter(|one| **one == last).count();
        if so_often == times {
            Reading::Ends
        } else {
            Reading::GoesOn
        }
    });
    told.into_inner()
}

fn never_connects(_: usize) -> Result<Arc<dyn CoreLink>, LinkError> {
    panic!("the reading was to end")
}

#[test]
fn reading_tells_in_order() {
    let core = TestCore::with_version_a();
    let watching = || -> Result<Arc<dyn CoreLink>, LinkError> {
        Ok(Arc::new(InProcessCoreLink::watching(&core.core, "main")?))
    };
    let on_the_third_try = |before: usize| match before {
        0 | 1 => Err(LinkError::NoCore),
        _ => watching(),
    };
    let closed_once = Cell::new(false);
    let close_after_the_document = |told: &str| {
        if told == "document" && !closed_once.replace(true) {
            close_watching(&core.protocol);
        }
    };

    let told = told_until(
        ("document", 2),
        watching().unwrap(),
        on_the_third_try,
        close_after_the_document,
    );

    assert_eq!(
        told,
        [
            "document",
            "closed",
            "trying again",
            "trying again",
            "opened",
            "document"
        ]
    );
}

/// The core can close a connection before it has given the document, and refuse to give it when it has
/// failed at the time. Neither is told as a connection.
#[test]
fn a_connection_with_no_document_is_tried_again() {
    let fault = Reply::Refused(refusal("core_fault", "the core failed."));
    let connect = |before: usize| match before {
        0 => Ok(ByHand::giving(vec![])),
        1 => Ok(ByHand::giving(vec![Message::Reply(fault.clone())])),
        _ => Ok(ByHand::giving(vec![the_document()])),
    };

    let told = told_until(("document", 1), ByHand::giving(vec![]), connect, |_| {});

    assert_eq!(
        told,
        [
            "closed",
            "trying again",
            "trying again",
            "opened",
            "document"
        ]
    );
}

/// A link to a core that takes the connection and never says a word. It is no use to wait for that without
/// a limit, so a wait with none fails the test.
struct Silent;

impl CoreLink for Silent {
    fn ask(&self, _: &Request) -> Result<(), LinkError> {
        Ok(())
    }

    fn next(&self, until: Option<Instant>) -> Result<Option<Message>, LinkError> {
        assert!(until.is_some(), "the reading waits for ever");
        Ok(None)
    }

    fn close(&self) {}
}

/// A core that hangs counts as one that is not there, so that the next try can find one that answers.
#[test]
fn a_core_that_takes_the_connection_and_says_nothing_is_tried_again() {
    let connect = |before: usize| -> Result<Arc<dyn CoreLink>, LinkError> {
        match before {
            0 => Ok(Arc::new(Silent)),
            _ => Ok(ByHand::giving(vec![the_document()])),
        }
    };

    let told = told_until(("document", 1), ByHand::giving(vec![]), connect, |_| {});

    assert_eq!(told, ["closed", "trying again", "opened", "document"]);
}

#[test]
fn reading_ends_when_it_is_told_to() {
    let two = || ByHand::giving(vec![the_document(), the_document()]);

    let told = told_until(("document", 1), two(), never_connects, |_| {});
    assert_eq!(told, ["document"]);

    let told = told_until(("closed", 1), two(), never_connects, |_| {});
    assert_eq!(told, ["document", "document", "closed"]);

    let no_core = |_| Err(LinkError::NoCore);
    let told = told_until(("trying again", 3), two(), no_core, |_| {});
    assert_eq!(
        told[2..],
        ["closed", "trying again", "trying again", "trying again"]
    );

    let told = told_until(("opened", 1), ByHand::giving(vec![]), |_| Ok(two()), |_| {});
    assert_eq!(told, ["closed", "opened"]);
}

/// A core at fault may give the document and close at once, each time. No connection is made without a
/// pause since the one before it, whatever became of that one.
#[test]
fn there_is_a_pause_before_every_try() {
    let seen = RefCell::new(Vec::new());
    let with_the_document = || ByHand::giving(vec![the_document()]);
    let connect = || {
        seen.borrow_mut().push("connect");
        let tries = seen
            .borrow()
            .iter()
            .filter(|one| **one == "connect")
            .count();
        if tries == 3 {
            Err(LinkError::NoCore)
        } else {
            Ok(with_the_document())
        }
    };

    read_with_pauses(
        with_the_document(),
        connect,
        || seen.borrow_mut().push("pause"),
        |told| {
            let words = in_words(&told);
            seen.borrow_mut().push(words);
            let closes = seen.borrow().iter().filter(|one| **one == "closed").count();
            if closes == 4 {
                Reading::Ends
            } else {
                Reading::GoesOn
            }
        },
    );

    let lived = ["pause", "connect", "opened", "document", "closed"];
    let failed = ["pause", "connect", "trying again"];
    let in_order = [&["document", "closed"][..], &lived, &lived, &failed, &lived].concat();
    assert_eq!(seen.into_inner(), in_order);
}
