//! A block that is lost: the core does not find it in its file. In most of these tests the file is gone, but
//! it may be there and be broken. The window keeps the text it showed last, with the cursor in
//! it. It can be read and copied, and nothing typed in it changes any file. Two files are shown, so that
//! there is another one to be hurt. The same holds for every other reason why the core gives no text of a
//! block. The core's messages are made by hand, but for most tests of a file that comes back.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireMade,
};
use sorcerer_ide_view::color::grammar_colors::GrammarColors;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edit_asked};
use support::by_hand::{
    answered, change, list_changed, pushed, refused, replacing, text_of_main, turned, typed,
    version,
};
use support::{
    A_PATH, Clipboard, Desk, VERSION_A, anchor_and_head, block, document, head, lost_block, press,
    run, typed_at, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The text of the file that stays.
const FIRST_TEXT: &str = "one\n";

/// The text of the file that goes.
const SECOND_TEXT: &str = "two words\n  more\n";

/// What the status row says of it.
const GONE: &str =
    "no text for this block is found in src/b.rs now: mend the file, or take the block out";

/// The first word of the first file, which is on the clipboard.
const COPIED: &str = "one";

/// Block 2, which shows `text` of `src/b.rs`.
fn second(text: &str) -> WireBlock {
    WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, text)
    }
}

/// Block 2 as the core gives it when the document is read and its file is gone.
fn second_read_as_lost() -> WireBlock {
    WireBlock {
        state: "lost".to_string(),
        text: String::new(),
        ..second(SECOND_TEXT)
    }
}

/// Block 2 as the core gives it for each other reason, with its header and what the status row says of an
/// edit. The last reason is one that no core gives now: the view needs no code of its own for it.
fn out_of_date_blocks() -> [(WireBlock, &'static str, &'static str); 2] {
    let read_as = |state: &str, reason: Option<&str>| WireBlock {
        state: state.to_string(),
        reason: reason.map(str::to_string),
        ..second_read_as_lost()
    };
    [
        (
            read_as("unreadable", Some("src/b.rs is not UTF-8 text.")),
            "src/b.rs  lines 1-2  unreadable: src/b.rs is not UTF-8 text.",
            "src/b.rs cannot be read, so nothing in it can be changed: src/b.rs is not UTF-8 text.",
        ),
        (
            read_as("moved", None),
            "src/b.rs  lines 1-2  moved",
            "src/b.rs is moved, so nothing in it can be changed",
        ),
    ]
}

/// The two files, with the cursor at the start of the second, and the first word copied.
fn view_in_the_second() -> View {
    view_in_the_second_with(SECOND_TEXT)
}

fn view_in_the_second_with(text: &str) -> View {
    let blocks = vec![block(1, FIRST_TEXT), second(text)];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    let mut clipboard = Clipboard::default();
    clipboard.press(&mut view, "y w j");
    assert_eq!(clipboard.text.as_deref(), Some(COPIED));
    assert_eq!(view.selections()[0].head().block, 2);
    assert_eq!(head(&view), 0);
    view
}

/// The document is read, now with `second` as the second block, which mostly
/// has no text of its file.
fn read_with_the_second(view: &mut View, second: WireBlock) {
    view.take(document(vec![block(1, FIRST_TEXT), second]));
}

/// Block number `block` is lost, which is the first that is told of the list after the document was read.
fn lost(block: u64) -> Input {
    support::by_hand::lost(block, 1)
}

/// `change`, made in the second block.
fn in_the_second(change: WireBlockChange) -> WireBlockChange {
    WireBlockChange { block: 2, ..change }
}

/// The core's reply to an edit made in the second block, which is `change`.
fn made(change: WireBlockChange) -> Input {
    let change = in_the_second(change);
    answered(Answer::Typed {
        group: 1,
        made: vec![WireMade {
            block: 2,
            number: change.number,
        }],
        changes: vec![change],
    })
}

/// The change of the second block's file that says it is back with the text that went: change 1 there, by
/// the disk, with no edits.
fn back_with_the_same_text() -> WireBlockChange {
    WireBlockChange {
        author: "disk".to_string(),
        edits: Vec::new(),
        ..in_the_second(change(1, 0, ""))
    }
}

/// Presses `keys`, the last of which edits, and has the edit sent and not answered.
fn press_with_an_edit_in_flight(view: &mut View, keys: &str) {
    Clipboard::holding(COPIED).press(view, keys);
    let request = view.next_request();
    assert!(
        matches!(request, Some(Request::TypeInBlocks { .. })),
        "{keys}: {request:?}"
    );
}

/// Nothing is asked of the core, both texts are as they were, and the cursor is still in the second.
fn assert_nothing_changed(view: &mut View, after: &str) {
    assert_texts_and_cursor_stay(view, after);
    assert_eq!(view.blocks()[1].state, "lost", "{after}");
}

/// The same, whatever the reason is why the text is not the file's.
fn assert_texts_and_cursor_stay(view: &mut View, after: &str) {
    assert_eq!(view.next_request(), None, "{after}");
    let texts: Vec<&str> = view.blocks().iter().map(|one| one.text.as_str()).collect();
    assert_eq!(texts, [FIRST_TEXT, SECOND_TEXT], "{after}");
    assert_eq!(view.selections()[0].head().block, 2, "{after}");
}

/// The same, and the status row says why.
fn assert_refused_as_gone(view: &mut View, after: &str) {
    assert_nothing_changed(view, after);
    assert_eq!(view.status(), GONE, "{after}");
}

fn headers(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Header { text, .. } => Some(text),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    })
    .collect()
}

/// How many lines of text the window shows.
fn lines_shown(view: &View) -> usize {
    let rows = view.frame().rows.into_iter();
    rows.filter(|row| matches!(row, Row::Line { .. })).count()
}

// --- What stays ------------------------------------------------------------------------------------

#[test]
fn only_the_header_changes_when_a_block_is_lost() {
    let unsaved = WireBlock {
        unsaved: true,
        ..second("fn two() {}\n// more\n")
    };
    let mut view = View::opening(None, Box::new(GrammarColors::new()), default_mapping());
    view.take(document(vec![block(1, FIRST_TEXT), unsaved]));
    view.take(Input::Resize { rows: 4 });
    press(&mut view, "j j");
    view.take(Input::Wheel { rows: 1 });
    press(&mut view, "v");
    let mut expected = view.frame();
    let header = |state: &str| Row::Header {
        text: format!("src/b.rs  lines 1-2{state}"),
        star: None,
        block: 2,
        at_work: None,
        brought: None,
        has_the_cursor: true,
    };
    assert_eq!(expected.rows[1], header("  unsaved"));
    expected.rows[1] = header("  lost");

    view.take(lost(2));

    assert_eq!(view.frame(), expected, "text, colors, cursor and scroll");
    assert_eq!(view.context("mode"), Some("visual"));
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_block_lost_that_the_copy_does_not_have_changes_nothing() {
    let mut view = view_in_the_second();
    let before = view.blocks().to_vec();

    view.take(lost(9));

    assert_eq!(view.blocks(), before);
}

/// An empty file has one line to stand on, and keeps that too: the cursor does not go to the other file.
#[test]
fn the_cursor_stays_in_an_empty_file_that_is_lost() {
    let mut view = view_in_the_second_with("");

    view.take(lost(2));
    view.take(document(vec![
        block(1, FIRST_TEXT),
        WireBlock {
            state: "lost".to_string(),
            ..second("")
        },
    ]));
    press(&mut view, "i q");

    assert_eq!(view.selections()[0].head().block, 2);
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), GONE);
}

/// Block 2 as it is read at change 2, saved or not.
fn second_at_change_2(unsaved: bool) -> WireBlock {
    WireBlock {
        version: version(2),
        last_change: 2,
        unsaved,
        ..second(SECOND_TEXT)
    }
}

/// Both are told of late. The change is older than the text, and the save is of a file that is gone.
#[test]
fn an_older_change_and_a_save_told_of_after_the_loss_do_nothing() {
    let mut view = view_in_the_second();
    view.take(document(vec![
        block(1, FIRST_TEXT),
        second_at_change_2(false),
    ]));
    view.take(lost(2));
    let before = view.frame();

    view.take(pushed(in_the_second(change(1, 0, "x"))));
    view.take(Input::FromCore(Message::Push(Push::FileSaved {
        document: "main".to_string(),
        file: "src/b.rs".to_string(),
        version: "f".repeat(32),
        author: "person".to_string(),
    })));
    view.take(Input::AMomentPassed);

    assert_eq!(view.frame(), before);
    assert_nothing_changed(&mut view, "a change and a save");
}

/// A reading had the text of the file that was back before the loss was told of. The change that gave that
/// text says nothing of the block, as it may be from before the loss. The list that comes after it has the
/// block, and neither the text nor the cursor moves.
#[test]
fn a_text_it_has_that_the_list_gives_after_the_loss_shows_the_block_again() {
    for (unsaved, header) in [
        (false, "src/b.rs  lines 1-2"),
        (true, "src/b.rs  lines 1-2  unsaved"),
    ] {
        let mut view = view_in_the_second();
        let read = second_at_change_2(unsaved);
        view.take(document(vec![block(1, FIRST_TEXT), read.clone()]));
        press(&mut view, "w");
        view.take(lost(2));

        view.take(pushed(in_the_second(change(2, 0, "x"))));
        assert_eq!(view.blocks()[1].state, "lost");
        view.take(list_changed(2, &[1, 2], vec![read]));

        assert_texts_and_cursor_stay(&mut view, header);
        assert_eq!(headers(&view)[1], header);
        assert_eq!(anchor_and_head(&view), (4, 4), "{header}");
        press_with_an_edit_in_flight(&mut view, "x");
    }
}

// --- Reading and copying in it ---------------------------------------------------------------------

#[test]
fn moving_selecting_and_copying_work_in_a_lost_block() {
    let mut view = view_in_the_second();
    let mut clipboard = Clipboard::default();
    view.take(lost(2));

    press(&mut view, "w");
    assert_eq!(head(&view), 4);
    clipboard.press(&mut view, "y w");
    assert_eq!(clipboard.text.as_deref(), Some("words"));
    clipboard.press(&mut view, "j ^ v e y");
    assert_eq!(clipboard.text.as_deref(), Some("more"));
    clipboard.press(&mut view, "cmd-c");
    assert_eq!(clipboard.text.as_deref(), Some("  more\n"));
    assert_nothing_changed(&mut view, "copies");
}

#[test]
fn a_click_in_a_lost_block_puts_the_cursor_there_in_its_turn_too() {
    let on_words = Input::Click(Pointer { row: 3, column: 4 });
    let mut view = view_in_the_second();
    press_with_an_edit_in_flight(&mut view, "x");
    view.take(on_words.clone());

    view.take(lost(2));
    view.take(refused("block_not_shown"));
    assert_eq!(anchor_and_head(&view), (4, 4));

    press(&mut view, "0");
    view.take(on_words);
    assert_eq!(anchor_and_head(&view), (4, 4));
    assert_nothing_changed(&mut view, "clicks");
}

/// A sequence that began before the loss goes on in the same text: `g g` goes to the document's top.
#[test]
fn a_begun_sequence_of_keys_goes_on() {
    let mut view = view_in_the_second();
    press(&mut view, "g");

    view.take(lost(2));
    assert_eq!(view.pending_keys(), "g");
    press(&mut view, "g");

    assert_eq!(view.selections()[0].head().block, 1);
}

// --- An edit in it changes nothing -----------------------------------------------------------------

#[test]
fn no_edit_in_a_lost_block_changes_a_file() {
    let edits = [
        "i q",
        "a backspace",
        "i enter",
        "x",
        "d w",
        "d d",
        "c w",
        "o",
        "O",
        "p",
        "P",
        "v d",
        "v c",
        "v p",
        "cmd-x",
        "cmd-v",
        "i cmd-v",
    ];
    for keys in edits {
        let mut view = view_in_the_second();
        press(&mut view, "l");
        view.take(lost(2));

        Clipboard::holding(COPIED).press(&mut view, keys);

        assert_refused_as_gone(&mut view, keys);
    }
}

/// Here the first keys come before the loss, and the last one after it.
#[test]
fn what_was_begun_before_the_loss_changes_no_file_after_it() {
    for (before, after) in [("i", "q"), ("d", "w"), ("c", "w"), ("v", "d")] {
        let mut view = view_in_the_second();
        press(&mut view, before);
        view.take(lost(2));

        press(&mut view, after);

        assert_refused_as_gone(&mut view, before);
    }
}

/// The typing mode stays, so each letter is refused, and `escape` leaves it.
#[test]
fn typing_can_be_left_in_a_lost_block() {
    let mut view = view_in_the_second();
    press(&mut view, "i");
    view.take(lost(2));

    press(&mut view, "q");
    assert_refused_as_gone(&mut view, "q");
    assert_eq!(view.context("mode"), Some("insert"));
    press(&mut view, "escape");
    assert_eq!(view.context("mode"), Some("normal"));
    assert_ne!(view.status(), GONE);
}

/// With `j k` bound where a person types, `j a` types two letters: both are refused, and none waits.
#[test]
fn the_letters_of_a_begun_sequence_change_no_file() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == insert\"\nkeys.\"j k\" = \"set mode normal\"\n"
    );
    let blocks = vec![block(1, FIRST_TEXT), second(SECOND_TEXT)];
    let mut view = view_of_blocks_with_mapping(&toml, blocks);
    press(&mut view, "j i j");
    view.take(lost(2));

    press(&mut view, "a");
    assert_refused_as_gone(&mut view, "j a");
    press(&mut view, "j k");
    assert_eq!(view.context("mode"), Some("normal"));
    assert_nothing_changed(&mut view, "j k");
}

/// The `j` of a begun `j k` is typed before an action that is run by name. It is refused with no reply to
/// wait for, and the action, which was behind it, still runs.
#[test]
fn an_action_run_by_name_runs_after_a_letter_that_is_refused() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == insert\"\nkeys.\"j k\" = \"set mode normal\"\n"
    );
    let blocks = vec![block(1, FIRST_TEXT), second(SECOND_TEXT)];
    let mut view = view_of_blocks_with_mapping(&toml, blocks);
    press(&mut view, "j i");
    view.take(lost(2));
    press(&mut view, "j");

    run(&mut view, "move line_end");

    assert_refused_as_gone(&mut view, "j and an action");
    assert_eq!(head(&view), 9);
}

#[test]
fn a_composition_goes_on_and_its_end_changes_no_file() {
    let mut view = view_in_the_second();
    press(&mut view, "i");
    view.take(Input::Composing("´".to_string()));

    view.take(lost(2));
    assert!(view.frame().composition.is_some());
    view.take(Input::Composed("é".to_string()));

    assert_refused_as_gone(&mut view, "é");
}

#[test]
fn a_paste_that_waited_for_the_clipboard_changes_no_file() {
    for keys in ["p", "v p", "v P", "cmd-v", "i cmd-v", "v cmd-v"] {
        let mut view = view_in_the_second();
        press(&mut view, keys);
        assert_eq!(view.next_effect(), Some(Effect::ReadClipboard));

        view.take(lost(2));
        view.take(Input::Clipboard(Some("CLIP".to_string())));

        assert_refused_as_gone(&mut view, keys);
    }
}

/// The word was changed before the loss. The repeat of it is refused whole, and types nothing.
#[test]
fn a_repeat_changes_no_file() {
    let mut view = view_in_the_second();
    press_with_an_edit_in_flight(&mut view, "x");
    view.take(made(replacing(1, (0, 1), "")));
    view.take(lost(2));

    press(&mut view, ".");

    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, FIRST_TEXT);
    assert_eq!(view.blocks()[1].text, &SECOND_TEXT[1..]);
    assert_eq!(view.status(), GONE);
}

/// The change that was open in the lost block ends as any does, and is no part of the next one, which is
/// made in the other file: a repeat of that only deletes.
#[test]
fn a_change_open_at_the_loss_is_not_joined_by_one_in_the_other_file() {
    let mut view = view_in_the_second();
    press_with_an_edit_in_flight(&mut view, "i q");
    view.take(made(change(1, 0, "q")));
    view.take(lost(2));

    press(&mut view, "escape k x");
    assert_eq!(
        edit_and_group_asked(&mut view),
        ((0, 1), String::new(), None)
    );
    view.take(typed(vec![replacing(1, (0, 1), "")]));
    press(&mut view, ".");

    assert_eq!(edit_asked(&mut view), ((0, 1), String::new()));
    view.take(typed(vec![replacing(2, (0, 1), "")]));
    assert_eq!(view.next_request(), None);
}

/// All of one action is made or nothing, as in the core: the file that is there is not changed either.
#[test]
fn a_selection_that_reaches_into_a_lost_block_is_not_deleted() {
    let mut view = view_in_the_second();
    press(&mut view, "g g v j");
    view.take(lost(2));

    press(&mut view, "d");

    assert_refused_as_gone(&mut view, "v j d");
}

#[test]
fn typing_in_another_block_goes_on() {
    let mut view = view_in_the_second();
    press(&mut view, "k i");

    view.take(lost(2));
    press_with_an_edit_in_flight(&mut view, "q");

    assert_eq!(view.context("mode"), Some("insert"));
}

#[test]
fn an_undo_is_asked_for_as_ever() {
    let mut view = view_in_the_second();
    view.take(lost(2));

    press(&mut view, "u");

    let document = "main".to_string();
    assert_eq!(view.next_request(), Some(Request::Undo { document }));
}

/// The blanks that `o` gave would go out at `escape` or before an undo. They are in no file any more, so
/// nothing is asked and nothing is said.
#[test]
fn a_given_indent_is_not_taken_out_of_a_lost_block() {
    let mut view = view_in_the_second_with("  two\nend\n");
    press_with_an_edit_in_flight(&mut view, "o");
    view.take(made(change(1, 5, "\n  ")));
    assert_eq!(view.blocks()[1].text, "  two\n  \nend\n");
    view.take(lost(2));

    let status = view.status().to_string();
    press(&mut view, "escape");
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), status);
    press(&mut view, "u");
    assert!(matches!(view.next_request(), Some(Request::Undo { .. })));
}

// --- An edit on its way at the loss ----------------------------------------------------------------

/// The core refuses an edit while the file is gone. The text is that of before it, and no later action of
/// the row or key in line changes a file.
#[test]
fn an_edit_refused_after_the_loss_moves_no_text_and_nothing_behind_it_changes_a_file() {
    for keys in ["i q", "x", "d w", "c w", "o", "p"] {
        let mut view = view_in_the_second();
        press_with_an_edit_in_flight(&mut view, keys);
        press(&mut view, "y z");
        view.take(lost(2));

        view.take(refused("block_not_shown"));
        press(&mut view, "escape i r");

        assert_refused_as_gone(&mut view, keys);
    }
}

/// The core made the edit after the loss, so the file was back by then. `P` puts text in before the cursor,
/// and `o` opens a line.
#[test]
fn the_cursor_goes_where_an_edit_leaves_it_that_was_made_once_the_file_was_back() {
    for (keys, made_of_it, expected) in [
        ("w i q", change(2, 4, "q"), 5),
        ("w P", change(2, 4, "two "), 7),
        ("w o", change(2, 9, "\n"), 10),
    ] {
        let mut view = view_in_the_second();
        press_with_an_edit_in_flight(&mut view, keys);

        view.take(lost(2));
        assert_eq!(anchor_and_head(&view), (4, 4), "{keys}");
        view.take(answered(Answer::Typed {
            group: 1,
            made: vec![WireMade {
                block: 2,
                number: 2,
            }],
            changes: vec![back_with_the_same_text(), in_the_second(made_of_it)],
        }));

        assert_eq!(view.blocks()[1].state, "shown", "{keys}");
        assert_eq!(anchor_and_head(&view), (expected, expected), "{keys}");
    }
}

/// The two blanks are the file's own: it is back as it was before the `o`, whose line went with it. They
/// stay when `escape` takes out what `o` gave.
#[test]
fn blanks_the_file_had_are_not_taken_for_a_given_indent() {
    let mut view = view_in_the_second_with("  \nend\n");
    press_with_an_edit_in_flight(&mut view, "o");
    view.take(made(change(1, 2, "\n  ")));
    view.take(lost(2));

    view.take(document(vec![block(1, FIRST_TEXT), second("  \nend\n")]));
    press(&mut view, "escape");

    assert_eq!(view.next_request(), None);
}

/// The indent that `o` gave is to go out once the document has been read, when the block is lost. It stays,
/// as the core would take the same blanks out of a file that came back.
#[test]
fn a_given_indent_on_its_way_out_at_the_loss_is_not_taken_out() {
    let mut view = view_in_the_second_with("  two\nend\n");
    press_with_an_edit_in_flight(&mut view, "o");
    view.take(made(change(1, 5, "\n  ")));
    view.take(pushed(change(5, 0, "x")));
    assert_eq!(view.next_request(), Some(text_of_main()));
    press(&mut view, "escape");

    view.take(lost(2));
    view.take(document(vec![block(1, FIRST_TEXT), second_read_as_lost()]));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[1].text, "  two\n  \nend\n");
}

/// The undo is of a change to the lost file. Refused, it changed no text here, so the cursor stays.
#[test]
fn an_undo_in_the_lost_file_moves_the_cursor_only_once_the_file_is_back() {
    for (is_back, expected) in [(false, (4, 4)), (true, (0, 0))] {
        let mut view = view_in_the_second();
        press(&mut view, "w u");
        assert!(view.next_request().is_some());
        view.take(lost(2));

        if is_back {
            view.take(answered(turned(
                vec![back_with_the_same_text(), in_the_second(change(2, 0, "x"))],
                &[],
                &[],
            )));
            assert_eq!(view.blocks()[1].text, format!("x{SECOND_TEXT}"));
        } else {
            view.take(refused("no_such_file"));
            assert_nothing_changed(&mut view, "u");
        }

        assert_eq!(anchor_and_head(&view), expected);
    }
}

/// The rest of the repeat, which types `n`, comes after the edit that was in flight, and the loss before it.
#[test]
fn the_rest_of_a_repeat_in_flight_changes_no_file() {
    let mut view = view_in_the_second();
    press_with_an_edit_in_flight(&mut view, "c w");
    view.take(made(replacing(1, (0, 3), "")));
    press_with_an_edit_in_flight(&mut view, "n");
    view.take(made(replacing(2, (0, 0), "n")));
    press(&mut view, "escape");
    press_with_an_edit_in_flight(&mut view, ".");

    view.take(made(replacing(3, (0, 1), "")));
    view.take(lost(2));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, FIRST_TEXT);
    assert_eq!(view.blocks()[1].text, " words\n  more\n");
    assert_eq!(view.status(), GONE);
    assert_eq!(view.context("mode"), Some("normal"));
}

/// The edit waits for the document, which is being read, when its block is lost. It is not sent.
#[test]
fn an_edit_not_yet_sent_at_the_loss_is_not_sent_after_it() {
    let mut view = view_in_the_second();
    view.take(pushed(change(5, 0, "x")));
    assert_eq!(view.next_request(), Some(text_of_main()));
    press(&mut view, "x");

    view.take(lost(2));
    view.take(document(vec![block(1, FIRST_TEXT), second_read_as_lost()]));

    assert_refused_as_gone(&mut view, "x");
}

/// A refusal because the group is closed has the same edit sent once more, but not to a lost block.
#[test]
fn an_edit_in_flight_is_not_asked_for_again() {
    let mut view = view_in_the_second();
    press_with_an_edit_in_flight(&mut view, "x");

    view.take(lost(2));
    view.take(refused("group_closed"));

    assert_refused_as_gone(&mut view, "x");
}

// --- The document read again -----------------------------------------------------------------------

#[test]
fn a_document_read_again_keeps_the_text() {
    for is_told_of_the_loss in [true, false] {
        let mut view = view_in_the_second();
        press(&mut view, "w i");
        if is_told_of_the_loss {
            view.take(lost(2));
        }

        view.take(document(vec![block(1, FIRST_TEXT), second_read_as_lost()]));

        assert_eq!(anchor_and_head(&view), (4, 4));
        assert_eq!(view.context("mode"), Some("insert"));
        assert_eq!(headers(&view)[1], "src/b.rs  lines 1-2  lost");
        assert_eq!(lines_shown(&view), 3);
        press(&mut view, "q");
        assert_refused_as_gone(&mut view, "q");
    }
}

/// The file went while there was no connection, or before it.
#[test]
fn another_connection_keeps_the_text() {
    let mut view = view_in_the_second();
    press(&mut view, "w");
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);

    view.take(document(vec![block(1, FIRST_TEXT), second_read_as_lost()]));

    assert_eq!(anchor_and_head(&view), (4, 4));
    press(&mut view, "x");
    assert_refused_as_gone(&mut view, "x");
}

/// A core that was started again gives the numbers anew: block 2 is then another file.
#[test]
fn a_lost_block_of_another_file_does_not_get_the_text() {
    let mut view = view_in_the_second();

    view.take(document(vec![
        block(1, FIRST_TEXT),
        WireBlock {
            file: "src/c.rs".to_string(),
            ..second_read_as_lost()
        },
    ]));

    assert_eq!(view.blocks()[1].text, "");
    assert_eq!(lines_shown(&view), 1);
    assert_eq!(view.selections()[0].head().block, 1);
}

#[test]
fn a_block_first_seen_as_lost_has_no_lines() {
    let blocks = vec![block(1, FIRST_TEXT), second_read_as_lost()];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());
    assert_eq!(lines_shown(&view), 1);

    view.take(document(blocks));
    view.take(lost(2));

    assert_eq!(lines_shown(&view), 1);
    assert_eq!(headers(&view)[1], "src/b.rs  lines 1-2  lost");
    press(&mut view, "j");
    assert_eq!(view.selections()[0].head().block, 1);
}

#[test]
fn a_document_of_one_lost_block_never_seen_has_no_cursor() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);

    view.take(lost(1));

    assert!(view.selections().is_empty());
}

#[test]
fn a_block_shown_again_has_the_text_of_the_core_and_can_be_typed_in() {
    let mut view = view_in_the_second();
    view.take(lost(2));

    view.take(document(vec![block(1, FIRST_TEXT), second("back\n")]));

    assert_eq!(view.blocks()[1].text, "back\n");
    assert_eq!(headers(&view)[1], "src/b.rs  lines 1-1");
    press_with_an_edit_in_flight(&mut view, "x");
}

// --- Any other reason why the text is not the file's -----------------------------------------------

/// Another checkout has put another text at the path, or one that is not UTF-8. The letter goes nowhere,
/// and once the block is shown the person types on.
#[test]
fn a_block_read_without_its_text_keeps_what_was_shown_until_it_is_shown_again() {
    for (read, header, status) in out_of_date_blocks() {
        let mut view = view_in_the_second();
        press(&mut view, "w i");

        read_with_the_second(&mut view, read);
        assert_eq!(headers(&view)[1], header);
        assert_eq!(lines_shown(&view), 3, "{header}");
        press(&mut view, "q");

        assert_texts_and_cursor_stay(&mut view, header);
        assert_eq!(anchor_and_head(&view), (4, 4), "{header}");
        assert_eq!(view.context("mode"), Some("insert"), "{header}");
        assert_eq!(view.status(), status);

        let shown = second("a new text\n");
        view.take(document(vec![block(1, FIRST_TEXT), shown]));
        assert_eq!(view.blocks()[1].text, "a new text\n", "{header}");
        assert_eq!(headers(&view)[1], "src/b.rs  lines 1-1", "{header}");
        press(&mut view, "q");
        assert_eq!(edit_asked(&mut view), ((4, 4), "q".to_string()), "{header}");
    }
}

#[test]
fn a_block_first_seen_without_its_text_has_no_lines() {
    for (read, header, _) in out_of_date_blocks() {
        let blocks = vec![block(1, FIRST_TEXT), read];
        let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());

        view.take(document(blocks));

        assert_eq!(headers(&view)[1], header);
        assert_eq!(lines_shown(&view), 1, "{header}");
        press(&mut view, "j");
        assert_eq!(view.selections()[0].head().block, 1, "{header}");
    }
}

/// The core tells of the end of it, so nothing is asked with nothing told of. A file that is gone
/// or cannot be read stays so until then.
#[test]
fn a_block_that_is_out_of_date_is_not_read_again_in_a_moment() {
    for (read, header, _) in out_of_date_blocks() {
        let mut view = view_in_the_second();
        read_with_the_second(&mut view, read);

        assert!(!view.wants_a_moment(), "{header}");
        assert_eq!(view.next_request(), None, "{header}");
    }
}

/// The text shown is that of change 0, and the block was read at change 4. Neither the change that goes on
/// from the one nor the change that goes on from the other is made in the old text. Of an unreadable file
/// the list tells once it is back, so the change is passed over. Any other block is read again.
#[test]
fn a_change_to_a_text_that_is_out_of_date_is_not_made_in_it() {
    for number in [1, 5] {
        for (read, header, _) in out_of_date_blocks() {
            let mut view = view_in_the_second();
            let comes_back_with_the_list = read.state == "unreadable";
            let read = WireBlock {
                version: version(4),
                last_change: 4,
                ..read
            };
            read_with_the_second(&mut view, read);

            view.take(pushed(in_the_second(change(number, 0, "x"))));

            assert_eq!(view.blocks()[1].text, SECOND_TEXT, "{header}, {number}");
            let asked = (!comes_back_with_the_list).then(text_of_main);
            assert_eq!(view.next_request(), asked, "{header}");
        }
    }
}

// --- The file comes back ---------------------------------------------------------------------------

/// A checkout to another branch and back puts the same text at the path. The core takes an edit of the
/// text that the window still shows then, and the window goes on showing the old one: so the view asks
/// for none.
#[test]
fn nothing_is_typed_in_a_file_that_came_back_while_its_block_is_shown_as_lost() {
    let mut desk = Desk::on_version_a();
    let shown = desk.view.blocks()[0].clone();
    goes(&mut desk);
    desk.core.disk.write(A_PATH, &shown.text);

    run(&mut desk.view, "insert_text x");

    assert_eq!(desk.view.next_request(), None);
    assert!(desk.view.status().contains(A_PATH));
    let taken = answer(&desk.core.protocol, typed_at(&shown, 0, "x"));
    assert!(
        matches!(taken, Reply::Ok(Answer::Typed { .. })),
        "{taken:?}"
    );
}

/// Another program takes version A away, the core is told, and gives the push of the loss.
fn loss_told_of(desk: &Desk) -> Input {
    desk.core.disk.delete(A_PATH);
    desk.core.disk.tell_something_changed();
    let push = desk.link.next_soon();
    assert!(
        matches!(push, Message::Push(Push::BlockLost { .. })),
        "{push:?}"
    );
    Input::FromCore(push)
}

/// The same, and the view takes the push.
fn goes(desk: &mut Desk) {
    let loss = loss_told_of(desk);
    desk.view.take(loss);
    assert_eq!(desk.view.blocks()[0].state, "lost");
}

/// Another program puts `text` at the path of version A.
fn comes_back(desk: &mut Desk, text: &str) {
    desk.core.disk.write(A_PATH, text);
    desk.core.disk.tell_something_changed();
    take_the_return(desk);
}

/// Gives the view the pushes up to the one that says a lost block was found again, which has its text.
/// Nothing is read for it.
fn take_the_return(desk: &mut Desk) {
    loop {
        let push = desk.link.next_soon();
        let is_the_return = matches!(push, Message::Push(Push::BlocksChanged { .. }));
        desk.view.take(Input::FromCore(push));
        if is_the_return {
            return;
        }
    }
}

/// The first block is shown with `text`, and nothing is left to read.
fn assert_shown(desk: &Desk, text: &str) {
    assert_eq!(desk.view.blocks()[0].state, "shown");
    assert_eq!(desk.text(), text);
    assert!(desk.view.settled() && !desk.view.wants_a_moment());
}

#[test]
fn a_lost_block_is_shown_again_when_the_same_text_is_back_and_can_be_typed_in() {
    let mut desk = Desk::on_version_a().at(1033);

    goes(&mut desk);
    comes_back(&mut desk, VERSION_A);

    assert_shown(&desk, VERSION_A);
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
    desk.press("i q");
    let typed = [&VERSION_A[..1033], "q", &VERSION_A[1033..]].concat();
    assert_eq!(desk.text(), typed);
}

#[test]
fn the_text_that_came_back_changed_is_shown_and_the_cursor_keeps_its_byte() {
    let mut desk = Desk::on_version_a().at(1033);
    let changed = format!("// one\n{VERSION_A}");

    goes(&mut desk);
    comes_back(&mut desk, &changed);

    assert_shown(&desk, &changed);
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
}

#[test]
fn a_change_told_of_after_the_loss_waits_for_the_list() {
    for number in [1, 5] {
        let mut view = view_in_the_second();
        view.take(lost(2));

        view.take(pushed(in_the_second(change(number, 0, "x"))));

        assert_eq!(view.blocks()[1].text, SECOND_TEXT);
        assert_eq!(view.blocks()[1].state, "lost");
        assert_eq!(view.next_request(), None);
        let back = WireBlock {
            version: version(number),
            last_change: number,
            ..second("back\n")
        };
        view.take(list_changed(2, &[1, 2], vec![back.clone()]));
        assert_eq!(view.blocks()[1], back);
        assert_eq!(view.next_request(), None);
    }
}

/// The window connected while the file was gone, so it has no text for the change to go on from, though the
/// numbers fit. It stays so when the document is read once more meanwhile.
#[test]
fn a_block_never_seen_with_its_text_has_it_from_the_list_when_its_file_is_back() {
    for times_read in [1, 2] {
        let blocks = vec![block(1, FIRST_TEXT), second_read_as_lost()];
        let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());
        for _ in 1..times_read {
            view.take(document(blocks.clone()));
        }
        view.take(lost(2));

        let back = back_with_the_same_text();
        view.take(pushed(back));
        assert_eq!(view.blocks()[1].state, "lost");
        assert_eq!(view.next_request(), None);

        view.take(list_changed(2, &[1, 2], vec![second(SECOND_TEXT)]));
        assert_eq!(view.blocks()[1].text, SECOND_TEXT);
        view.take(pushed(in_the_second(change(1, 0, "x"))));
        assert_eq!(view.blocks()[1].text, format!("x{SECOND_TEXT}"));
        assert_eq!(view.next_request(), None);
    }
}

/// The `j` may be the start of `j k`. It is typed with the next key, in the text that is back.
#[test]
fn a_begun_j_is_not_lost_when_the_file_comes_back_before_the_next_key() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == insert\"\nkeys.\"j k\" = \"set mode normal\"\n"
    );
    for is_begun_before_the_loss in [true, false] {
        let mut desk = Desk::with_mapping(&toml, VERSION_A).at(1033);
        desk.press("i");
        if is_begun_before_the_loss {
            desk.press("j");
            goes(&mut desk);
        } else {
            goes(&mut desk);
            desk.press("j");
        }
        comes_back(&mut desk, VERSION_A);
        assert_eq!(desk.view.pending_keys(), "j");

        desk.press("a");

        let typed = [&VERSION_A[..1033], "ja", &VERSION_A[1033..]].concat();
        assert_eq!(desk.text(), typed);
    }
}

/// The key was asked for before the view knew of the loss, and the core took it once the file was back. Its
/// reply tells of the return and of the key.
#[test]
fn an_edit_in_flight_when_the_file_went_lands_once_it_is_back() {
    let mut desk = Desk::on_version_a().at(1033);
    let loss = loss_told_of(&desk);
    desk.core.disk.write(A_PATH, VERSION_A);
    desk.press_with_the_reply_held("i q");

    desk.view.take(loss);
    assert_eq!(desk.view.blocks()[0].state, "lost");
    desk.let_the_reply_come();

    let typed = [&VERSION_A[..1033], "q", &VERSION_A[1033..]].concat();
    assert_shown(&desk, &typed);
    assert_eq!(head(&desk.view), 1034);
    take_the_return(&mut desk);
    assert_shown(&desk, &typed);
    assert_eq!(head(&desk.view), 1034);
}

/// The document is read while the file is back and the core has not looked, and the view hears of the loss only
/// after that. Then the core tells of the return.
#[test]
fn a_block_read_before_its_loss_is_told_of_is_shown_by_the_return() {
    let mut desk = Desk::on_version_a().at(1033);
    let loss = loss_told_of(&desk);
    desk.core.disk.write(A_PATH, VERSION_A);
    desk.link.ask(&text_of_main()).unwrap();
    let read = desk.link.next_soon();
    desk.view.take(Input::FromCore(read));

    desk.view.take(loss);
    assert_eq!(desk.view.blocks()[0].state, "lost");
    comes_back(&mut desk, VERSION_A);

    assert_shown(&desk, VERSION_A);
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
    desk.press("i q");
    let typed = [&VERSION_A[..1033], "q", &VERSION_A[1033..]].concat();
    assert_eq!(desk.text(), typed);
}

#[test]
fn gone_back_and_gone_again_is_lost_shown_and_lost() {
    let mut desk = Desk::on_version_a().at(1033);
    let changed = format!("// one\n{VERSION_A}");

    goes(&mut desk);
    comes_back(&mut desk, &changed);
    assert_shown(&desk, &changed);
    goes(&mut desk);
    assert_eq!(desk.text(), changed);
    comes_back(&mut desk, VERSION_A);

    assert_shown(&desk, VERSION_A);
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
}

/// A file made through the core where one went is the next change from the text that went, as one that
/// another program put there.
#[test]
fn a_block_is_shown_again_when_a_file_is_made_in_the_place_of_its_own() {
    let mut desk = Desk::on_version_a().at(1033);
    goes(&mut desk);

    done_by_an_agent(&desk, made_at(A_PATH));
    take_the_return(&mut desk);

    assert_shown(&desk, "// made\n");
}

/// A file renamed to where one went is another file. Its text is what the block shows from then on.
#[test]
fn a_block_is_shown_again_when_another_file_is_renamed_to_its_place() {
    let mut desk = Desk::on_version_a().at(1033);
    goes(&mut desk);

    done_by_an_agent(&desk, made_at("src/new.rs"));
    let renamed_to_it = Request::RenameFile {
        file: "src/new.rs".to_string(),
        to: A_PATH.to_string(),
    };
    done_by_an_agent(&desk, renamed_to_it);
    take_the_return(&mut desk);

    assert_shown(&desk, "// made\n");
}

fn made_at(path: &str) -> Request {
    Request::CreateFile {
        file: path.to_string(),
        text: "// made\n".to_string(),
    }
}

fn done_by_an_agent(desk: &Desk, request: Request) {
    let reply = answer(&desk.core.protocol, request);
    assert!(matches!(reply, Reply::Ok(_)), "{reply:?}");
}
