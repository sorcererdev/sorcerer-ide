//! The list from which a person adds blocks: its files, the nodes of one, what is typed to narrow them, and
//! the block that is added.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Request, WireBlock, WireNode, WireNodeToAdd, WirePlace,
};
use sorcerer_ide_view::frame::{ChoiceIs, Choices};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edit_asked, edits_in};
use support::by_hand::{
    answered, change, list_changed, lost, refused, replacing, text_of_main, typed,
};
use support::{
    A_PATH, Desk, SYSTEM_CLOCK_PATH, block, document_at, head, lost_block, press,
    view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// The keys that open the list. No key of its own is bound to it.
const TO_THE_LIST: &str = ": a d d _ t o _ d o c u m e n t enter";

/// Those keys, and `keys` behind them.
fn adding(keys: &str) -> String {
    format!("{TO_THE_LIST} {keys}")
}

/// The keys that open the list and choose `at` of version A.
const TO_AT: &str = ": a d d _ t o _ d o c u m e n t enter f i x enter p u b space f n space a t";

const IN_THE_DOCUMENT: &str = "  (in the document)";

/// Where the text of both functions begins: they are in an `impl`, and the four blanks before them are hidden.
const THE_LEFT_EDGE: usize = 4;

fn choices(view: &View) -> Choices {
    view.frame().choices.expect("the list is open")
}

fn texts(view: &View) -> Vec<String> {
    let rows = choices(view).rows.into_iter();
    rows.map(|row| row.text).collect()
}

/// The text of the one row that is chosen.
fn chosen(view: &View) -> String {
    let rows = choices(view).rows.into_iter();
    let chosen: Vec<_> = rows.filter(|row| row.is == ChoiceIs::Chosen).collect();
    assert_eq!(chosen.len(), 1, "{chosen:?}");
    chosen[0].text.clone()
}

fn line(view: &View) -> Option<String> {
    view.frame().prompt
}

fn assert_closed(view: &View) {
    assert_eq!(view.frame().choices, None);
    assert_eq!(line(view), None);
    assert_eq!(view.context("list"), Some("closed"));
    assert_eq!(view.context("prompt"), Some("closed"));
}

// --- The files -------------------------------------------------------------------------------------

#[test]
fn space_a_lists_the_files_and_letters_narrow_them() {
    let mut desk = Desk::on_version_a();

    desk.press(TO_THE_LIST);

    let listed = choices(&desk.view);
    assert_eq!(listed.label, "add: ");
    assert_eq!(texts(&desk.view), [A_PATH, SYSTEM_CLOCK_PATH]);
    assert_eq!(listed.rows[0].is, ChoiceIs::Chosen);
    assert_eq!(listed.rows[1].is, ChoiceIs::ToChoose);
    assert_eq!(line(&desk.view).as_deref(), Some(""));
    assert_eq!(desk.view.context("list"), Some("open"));
    assert_eq!(desk.view.context("prompt"), Some("open"));

    desk.press("f i x");
    assert_eq!(texts(&desk.view), [A_PATH]);
    assert_eq!(chosen(&desk.view), A_PATH);
    assert_eq!(line(&desk.view).as_deref(), Some("fix"));
}

/// A document with nothing in it has no cursor, and is where a list is needed most.
#[test]
fn an_empty_document_gets_its_first_block() {
    let mut desk = Desk::on_nodes(&[]);
    assert!(desk.view.selections().is_empty());

    desk.press(TO_AT);
    desk.press("enter");

    assert_eq!(desk.view.blocks()[0].first_line, AT);
    assert_eq!(head(&desk.view), THE_LEFT_EDGE);
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn with_no_row_left_enter_does_nothing() {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("z z z"));
    desk.link.forget_the_requests_seen();

    desk.press("enter ctrl-n ctrl-p");

    assert_eq!(texts(&desk.view), [""; 0]);
    assert_eq!(line(&desk.view).as_deref(), Some("zzz"));
    assert!(desk.link.requests_seen().is_empty());
}

#[test]
fn a_changed_line_chooses_the_first_row_again() {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("ctrl-n"));
    assert_eq!(chosen(&desk.view), SYSTEM_CLOCK_PATH);

    desk.press("s");
    assert_eq!(chosen(&desk.view), texts(&desk.view)[0]);
    desk.press("ctrl-n");
    assert_eq!(chosen(&desk.view), texts(&desk.view)[1]);
    desk.press("backspace");
    assert_eq!(chosen(&desk.view), A_PATH);
}

/// A dead key's accent is shown apart from the line until it is typed, and narrows the list then.
#[test]
fn a_composition_goes_into_the_lists_line() {
    let mut desk = Desk::on_text("one\n");
    desk.core.disk.write("src/été.txt", "two\n");
    desk.press(TO_THE_LIST);

    desk.view.take(Input::Composing("´".to_string()));
    let shown = desk.view.frame().composition.map(|shown| shown.text);
    assert_eq!(shown.as_deref(), Some("´"));
    assert_eq!(line(&desk.view).as_deref(), Some(""));
    desk.view.take(Input::Composed("é".to_string()));

    assert_eq!(desk.view.frame().composition, None);
    assert_eq!(line(&desk.view).as_deref(), Some("é"));
    assert_eq!(texts(&desk.view), ["src/été.txt"]);
    assert_eq!(desk.text(), "one\n");
}

#[test]
fn ten_rows_are_shown_around_the_chosen_one() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, TO_THE_LIST);
    assert_eq!(view.next_request(), Some(Request::Files));
    let files: Vec<String> = (0..25).map(|n| format!("src/file_{n:02}.rs")).collect();
    view.take(answered(Answer::Files(files.clone())));
    assert_eq!(texts(&view), files[..10]);

    for _ in 0..12 {
        press(&mut view, "ctrl-n");
    }
    assert_eq!(chosen(&view), files[12]);
    let shown = texts(&view);
    assert_eq!(shown.len(), 10);
    let first = files.iter().position(|file| *file == shown[0]).unwrap();
    assert_eq!(shown, files[first..first + 10]);

    for _ in 0..30 {
        press(&mut view, "ctrl-n");
    }
    assert_eq!(chosen(&view), files[24]);
    assert_eq!(texts(&view), files[15..]);
}

// --- The nodes -------------------------------------------------------------------------------------

#[test]
fn enter_on_a_file_lists_its_nodes_and_marks_those_that_are_shown() {
    let mut desk = Desk::on_nodes(&[NOW]);

    desk.press(&adding("f i x enter"));

    let listed = choices(&desk.view);
    assert_eq!(listed.label, "add: fixed_clock.rs > ");
    assert_eq!(line(&desk.view).as_deref(), Some(""));
    let file = &listed.rows[0];
    assert!(file.text.starts_with("file  "), "{}", file.text);
    assert!(
        file.text
            .ends_with(&format!("  (whole file, 38 lines){IN_THE_DOCUMENT}")),
        "{}",
        file.text
    );
    assert_eq!(file.is, ChoiceIs::Chosen);
    assert_eq!(listed.rows[1].is, ChoiceIs::ToChoose);

    desk.press("f n space n o w");
    let now = &choices(&desk.view).rows[0];
    let widest = "field_declaration".len();
    let kind = format!("{:widest$}", "function_item");
    assert_eq!(now.text, format!("{kind}  {NOW}{IN_THE_DOCUMENT}"));
    assert_eq!(now.is, ChoiceIs::Chosen);
}

#[test]
fn enter_on_a_node_adds_it_below_the_cursors_block_with_the_cursor_in_it() {
    let mut desk = Desk::on_nodes(&[NOW]);
    let now = desk.view.blocks()[0].number;

    desk.press(TO_AT);
    desk.press("enter");

    let below = |request: &Request| matches!(request, Request::AddBlock { place, .. } if *place == WirePlace::Below(now));
    let seen = desk.link.requests_seen();
    assert!(seen.iter().any(below), "{seen:?}");
    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(desk.view.blocks()[1].first_line, AT);
    let at = desk.view.selections()[0].head();
    assert_eq!(
        (at.block, at.byte),
        (desk.view.blocks()[1].number, THE_LEFT_EDGE)
    );
    assert_eq!(desk.view.selections().len(), 1);
    assert_closed(&desk.view);
    assert_eq!(desk.view.status(), "main  2 blocks");
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

/// The whole file is shown, and `now` is in it from byte 990 on.
#[test]
fn enter_on_a_node_that_is_shown_goes_to_it() {
    let mut desk = Desk::on_version_a();

    desk.press(&adding("f i x enter f n space n o w enter"));

    assert_eq!(desk.view.blocks().len(), 1);
    let now = desk.view.selections()[0].head();
    assert_eq!((now.block, now.byte), (1, 990));
    assert_closed(&desk.view);
}

#[test]
fn a_whole_file_takes_the_place_of_its_nodes() {
    let mut desk = Desk::on_nodes(&[NOW]);

    desk.press(&adding("f i x enter enter"));

    let kinds: Vec<&str> = desk
        .view
        .blocks()
        .iter()
        .map(|it| it.kind.as_str())
        .collect();
    assert_eq!(kinds, ["file"]);
    let start = desk.view.selections()[0].head();
    assert_eq!((start.block, start.byte), (desk.view.blocks()[0].number, 0));
}

#[test]
fn the_added_block_is_shown_in_the_window() {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("s y s t e m enter enter"));

    assert_eq!(desk.view.blocks()[1].file, SYSTEM_CLOCK_PATH);
    let frame = desk.view.frame();
    assert!(frame.cursor.is_some(), "the cursor is shown");
    assert_eq!(frame.scrolled, 0, "a jump does not slide");
}

#[test]
fn the_choice_goes_over_every_row_and_stops_at_the_ends() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, TO_THE_LIST);
    view.next_request().unwrap();
    view.take(answered(Answer::Files(vec!["src/a.rs".to_string()])));
    press(&mut view, "enter");
    view.next_request().unwrap();
    let nodes = [
        ("item", "one", None),
        ("item", "two", Some(1)),
        ("item", "three", None),
    ];
    let nodes = nodes.map(|(kind, first_line, in_block)| to_add(kind, first_line, in_block));
    view.take(answered(Answer::NodesToAdd(nodes.to_vec())));

    let two = format!("item  two{IN_THE_DOCUMENT}");
    for (key, expected) in [
        ("up", "item  one"),
        ("ctrl-n", two.as_str()),
        ("down", "item  three"),
        ("ctrl-n", "item  three"),
        ("ctrl-p", two.as_str()),
        ("up", "item  one"),
    ] {
        press(&mut view, key);
        assert_eq!(chosen(&view), expected, "{key}");
    }
}

#[test]
fn a_file_of_one_node_lists_its_own_row() {
    let mut desk = Desk::on_version_a();
    desk.core.disk.write("src/one.txt", "one\n");
    desk.press(&adding("o n e enter"));

    assert_eq!(texts(&desk.view), ["file  (whole file, 1 line)"]);
    desk.press("enter");
    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(desk.view.blocks()[1].text, "one\n");
}

// --- Going back, and other keys --------------------------------------------------------------------

#[test]
fn escape_goes_back_to_the_files_with_their_line_and_then_closes() {
    goes_back_and_then_closes("escape", "escape");
}

#[test]
fn backspace_on_an_empty_line_goes_back_too() {
    goes_back_and_then_closes("backspace", "backspace backspace backspace backspace");
}

/// `back` is pressed on the empty line of the nodes, and `close` on `fix`, the line of the files.
fn goes_back_and_then_closes(back: &str, close: &str) {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("f i x enter"));

    desk.press(back);
    assert_eq!(choices(&desk.view).label, "add: ");
    assert_eq!(line(&desk.view).as_deref(), Some("fix"));
    assert_eq!(chosen(&desk.view), A_PATH);

    desk.press(close);
    assert_closed(&desk.view);
    assert_eq!(desk.view.status(), "main  1 block");
    assert_eq!(desk.view.blocks().len(), 1);
}

#[test]
fn a_key_that_is_not_bound_leaves_the_list_open() {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("f i x"));
    let before = desk.view.frame();

    desk.press("f5");

    assert_eq!(desk.view.frame(), before);
}

#[test]
fn the_list_of_keys_is_not_shown_with_the_list() {
    let mut desk = Desk::on_version_a();
    desk.press("space ?");
    assert!(desk.view.frame().keys.is_some());

    desk.press(TO_THE_LIST);
    let frame = desk.view.frame();
    assert_eq!(frame.keys, None);
    assert_eq!(frame.rows.len(), 20 - 2);

    desk.press("escape");
    assert!(desk.view.frame().keys.is_some());
}

// --- What is typed while the core answers ----------------------------------------------------------

#[test]
fn keys_typed_before_the_files_come_narrow_them_in_order() {
    let mut desk = Desk::on_version_a();

    desk.press_with_the_reply_held(&adding("f i x"));
    assert_eq!(texts(&desk.view), [""; 0]);
    assert_eq!(line(&desk.view).as_deref(), Some(""));
    desk.let_the_reply_come();

    assert_eq!(line(&desk.view).as_deref(), Some("fix"));
    assert_eq!(texts(&desk.view), [A_PATH]);
}

/// From the first key to a letter in the added block, all typed before the core has answered once.
#[test]
fn keys_typed_ahead_go_to_the_files_the_nodes_and_the_added_block() {
    let mut desk = Desk::on_nodes(&[NOW]);

    desk.press_with_the_reply_held(&format!("{TO_AT} enter i j x escape"));
    desk.let_the_reply_come();

    let first_lines: Vec<Option<&str>> = desk
        .view
        .blocks()
        .iter()
        .map(|block| block.text.lines().next())
        .collect();
    // The block begins at the comment above `at`, which is part of it.
    let expected = [
        Some("    fn now(&self) -> SystemTime {"),
        Some("    jx/// A clock that always says `time`."),
    ];
    assert_eq!(first_lines, expected);
}

/// Keys that wait while the list is open are for its line, whatever becomes of the cursor's block.
#[test]
fn keys_for_the_list_are_kept_when_somebody_removes_the_cursors_block() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, TO_THE_LIST);
    view.next_request().unwrap();
    press(&mut view, "f i x");

    view.take(list_changed(1, &[], Vec::new()));
    view.take(answered(Answer::Files(vec![A_PATH.to_string()])));

    assert_eq!(line(&view).as_deref(), Some("fix"));
}

/// The list of the blocks may be told of before the document is read again, and after.
#[test]
fn the_cursor_is_in_the_added_block_whichever_comes_first() {
    for the_list_comes in [
        "before the reply",
        "before the reading",
        "after the reading",
    ] {
        let mut view = view_that_adds_a_block("i x");
        let read = document_at(1, vec![two(), block(1, "one\n")]);
        if the_list_comes == "before the reply" {
            view.take(two_added(1));
        }
        view.take(two_is_added());
        assert_eq!(view.next_request(), Some(text_of_main()));
        if the_list_comes == "before the reading" {
            view.take(two_added(1));
        }
        view.take(read);
        if the_list_comes == "after the reading" {
            view.take(two_added(1));
        }

        let at = view.selections()[0].head();
        assert_eq!((at.block, at.byte), (2, 0), "{the_list_comes}");
        assert_eq!(view.blocks().len(), 2);
        assert_eq!(edits_asked(&mut view), [(2, (0, 0), "x".to_string())]);
    }
}

/// `enter i x` is typed at once, and the block is not there to type in once the document is read. The `x` is
/// typed in no other block. All else that the keys do is done, as where the cursor's own block goes.
#[test]
fn keys_typed_ahead_for_a_block_that_does_not_come_edit_no_other() {
    let removed = "the block is gone, and so are the keys typed after that";
    let only_one = || document_at(2, vec![block(1, "one\n")]);
    let lost_two = WireBlock {
        state: "lost".to_string(),
        ..two()
    };
    let cases = [
        (
            "removed, as told",
            vec![two_added(1), list_changed(2, &[1], Vec::new()), only_one()],
            removed,
        ),
        ("removed, as read", vec![only_one()], removed),
        (
            "lost, as told",
            vec![
                two_added(1),
                lost(2, 2),
                document_at(2, vec![lost_two.clone(), block(1, "one\n")]),
            ],
            removed,
        ),
        (
            "lost, as read",
            vec![document_at(2, vec![lost_two, block(1, "one\n")])],
            removed,
        ),
        (
            "the reading refused",
            vec![refused("no_such_document")],
            "no.",
        ),
    ];
    for (case, from_the_core, why) in cases {
        let mut view = view_that_adds_a_block("i x");
        view.take(two_is_added());
        assert_eq!(view.next_request(), Some(text_of_main()));
        for input in from_the_core {
            view.take(input);
        }

        assert_eq!(edits_asked(&mut view), [], "{case}");
        assert_eq!(view.status(), why, "{case}");
        assert_eq!(view.context("mode"), Some("insert"), "{case}");
        // What is pressed from now on is meant for what the window shows.
        press(&mut view, "y");
        let y = (1, (0, 0), "y".to_string());
        assert_eq!(edits_asked(&mut view), [y], "{case}");
    }
}

/// The cursor was in the block that goes, but the keys are for the added one.
#[test]
fn keys_typed_ahead_for_the_added_block_go_there_when_the_old_one_goes() {
    for goes_before_the_reply in [true, false] {
        let mut view = view_that_adds_a_block("i x");
        if goes_before_the_reply {
            view.take(two_added(1));
            view.take(list_changed(2, &[2], Vec::new()));
            view.take(two_is_added());
        } else {
            view.take(two_is_added());
            view.take(two_added(1));
            view.take(list_changed(2, &[2], Vec::new()));
        }
        assert_eq!(view.next_request(), Some(text_of_main()));
        view.take(document_at(2, vec![two()]));

        let x = (2, (0, 0), "x".to_string());
        assert_eq!(edits_asked(&mut view), [x], "{goes_before_the_reply}");
        assert_eq!(view.status(), "main  1 block", "{goes_before_the_reply}");
    }
}

/// A view of block 1, `one`, that has just asked for all of `src/b.rs` as block 2, with `keys` pressed behind that.
fn view_that_adds_a_block(keys: &str) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, TO_THE_LIST);
    view.next_request().unwrap();
    view.take(answered(Answer::Files(vec!["src/b.rs".to_string()])));
    press(&mut view, "enter");
    view.next_request().unwrap();
    view.take(answered(Answer::NodesToAdd(vec![to_add("file", "", None)])));
    press(&mut view, "enter");
    press(&mut view, keys);
    let asked = view.next_request();
    assert!(matches!(asked, Some(Request::AddBlock { .. })), "{asked:?}");
    view
}

/// The block that is added: number 2, all of `src/b.rs`.
fn two() -> WireBlock {
    WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    }
}

fn two_is_added() -> Input {
    answered(Answer::BlockAdded {
        block: two(),
        at: 0,
        was_there: false,
    })
}

/// The push number `list` of the document's list, with block 2 above block 1.
fn two_added(list: u64) -> Input {
    list_changed(list, &[2, 1], vec![two()])
}

/// The block, the bytes and the text of each edit that the view asks for now. None where
/// it asks for nothing.
fn edits_asked(view: &mut View) -> Vec<(u64, (usize, usize), String)> {
    let Some(asked) = view.next_request() else {
        return Vec::new();
    };
    let edits = edits_in(asked).expect("something else than an edit is asked");
    let edits = edits.into_iter();
    edits
        .map(|edit| (edit.block, edit.range, edit.text))
        .collect()
}

// --- Taking a block out ----------------------------------------------------------------------------

#[test]
fn space_x_takes_the_block_under_the_cursor_out() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    desk.press("j l l");
    let now = desk.view.blocks()[1].number;

    desk.press("space x");

    assert_eq!(numbers(&desk.view), [now]);
    assert_eq!(desk.view.blocks()[0].first_line, NOW);
    assert_eq!(first_head(&desk.view), (now, THE_LEFT_EDGE));
    assert_eq!(desk.view.status(), "main  1 block");
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

#[test]
fn the_last_block_of_a_file_goes_with_unsaved_edits_and_the_next_save_names_the_file() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("i x escape");

    desk.press("space x");

    assert_eq!(numbers(&desk.view), [0; 0]);
    assert!(desk.view.selections().is_empty());
    assert_eq!(desk.view.status(), "main  no blocks");
    desk.press("space w");
    assert_eq!(desk.view.status(), format!("{A_PATH} saved"));
    let written = desk.core.disk.read(A_PATH).unwrap();
    assert!(written.contains("    xfn now"), "{written}");
    desk.press("space w");
    assert_eq!(desk.view.status(), "nothing to save");
}

#[test]
fn a_lost_block_with_its_last_text_can_be_taken_out() {
    let mut desk = Desk::on_version_a();
    desk.core.disk.delete(A_PATH);
    desk.core.disk.tell_something_changed();
    let loss = desk.link.next_soon();
    desk.view.take(Input::FromCore(loss));
    assert_eq!(desk.view.blocks()[0].state, "lost");
    assert!(!desk.text().is_empty());

    desk.press("space x");

    assert_eq!(numbers(&desk.view), [0; 0]);
    assert_eq!(desk.view.status(), "main  no blocks");
}

/// The same for one whose file cannot be read: what is asked is the block alone, and no text of it.
#[test]
fn an_unreadable_block_with_its_last_text_can_be_taken_out() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), two()]);
    let unreadable = WireBlock {
        state: "unreadable".to_string(),
        reason: Some("src/a.rs is not UTF-8 text.".to_string()),
        text: String::new(),
        ..block(1, "one\n")
    };
    view.take(document_at(1, vec![unreadable, two()]));
    assert_eq!(view.blocks()[0].text, "one\n");

    press(&mut view, "space x");

    assert_eq!(view.next_request(), Some(request_to_remove_one()));
    view.take(one_is_removed());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(2, vec![two()]));
    assert_eq!(first_head(&view), (2, 0));
}

/// In an empty document, and where the only block never had a text here.
#[test]
fn space_x_where_there_is_no_cursor_says_it_cannot_run() {
    for blocks in [Vec::new(), vec![lost_block(1)]] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
        assert!(view.selections().is_empty());

        press(&mut view, "space x");

        assert_eq!(view.status(), "remove_from_document cannot run now");
        assert_eq!(view.next_request(), None);
    }
}

/// `later` is typed below `now`, and its own block is taken out, saved or not. An undo of it would change text
/// that no block shows, so the first one shows the block.
#[test]
fn an_undo_after_the_removal_shows_the_block_again_before_it_changes_its_text() {
    for saved_or_not in [": w enter", "escape"] {
        let mut desk = Desk::on_nodes(&[NOW]);
        desk.press("G o f n space l a t e r ( & s e l f ) space { } escape");
        desk.take_pushes_until_blocks(2);
        desk.press(saved_or_not);
        let now = desk.view.blocks()[0].number;
        let later = first_head(&desk.view).0;
        assert_ne!(later, now);

        desk.press("space x");
        assert_eq!(numbers(&desk.view), [now]);
        assert_eq!(first_head(&desk.view).0, now);
        desk.press("u");
        desk.take_pushes_until_blocks(2);

        assert_eq!(numbers(&desk.view), [now, later], "{saved_or_not}");
        assert_eq!(
            first_head(&desk.view),
            (later, THE_LEFT_EDGE),
            "{saved_or_not}"
        );
        desk.press(": w enter");
        let kept = desk.core.disk.read(A_PATH).unwrap();
        assert!(kept.contains("    fn later(&self) {}\n"), "{kept}");
        // Only the next undo takes out what was typed.
        desk.press("u");
        desk.take_pushes_until_blocks(1);
        desk.press(": w enter");
        let kept = desk.core.disk.read(A_PATH).unwrap();
        assert!(!kept.contains("later"), "{kept}");
    }
}

/// The person took the block out themselves, so what they typed next is for the block they see then. The list
/// of the blocks may be told of before the document is read again, and after.
#[test]
fn keys_typed_behind_space_x_go_on_in_the_block_that_took_its_place() {
    for the_list_comes in [
        "before the reply",
        "before the reading",
        "after the reading",
    ] {
        let mut view = view_that_takes_the_first_of_three_out("i x");
        if the_list_comes == "before the reply" {
            view.take(list_changed(1, &[2, 3], Vec::new()));
        }
        view.take(one_is_removed());
        assert_eq!(view.next_request(), Some(text_of_main()));
        if the_list_comes == "before the reading" {
            view.take(list_changed(1, &[2, 3], Vec::new()));
        }
        view.take(document_at(1, vec![two(), three()]));
        if the_list_comes == "after the reading" {
            view.take(list_changed(1, &[2, 3], Vec::new()));
        }

        let x = (2, (0, 0), "x".to_string());
        assert_eq!(edits_asked(&mut view), [x], "{the_list_comes}");
        assert_eq!(view.status(), "main  2 blocks", "{the_list_comes}");
    }
}

/// The block that took the place of the removed one is taken by somebody else, before the keys had their turn.
#[test]
fn keys_typed_behind_space_x_are_let_go_when_somebody_takes_the_next_block_too() {
    let mut view = view_that_takes_the_first_of_three_out("i x");

    view.take(one_is_removed());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(list_changed(1, &[2, 3], Vec::new()));
    view.take(list_changed(2, &[3], Vec::new()));
    view.take(document_at(2, vec![three()]));

    assert_eq!(edits_asked(&mut view), []);
    assert_eq!(first_head(&view), (3, 0));
    assert_eq!(view.context("mode"), Some("insert"));
}

/// The keys were meant for another block than the one that stays. So they edit nothing, and all else that they
/// do is done.
#[test]
fn keys_typed_behind_a_space_x_that_is_refused_edit_nothing() {
    let mut view = view_that_takes_the_first_of_three_out("d d i x");

    view.take(refused("no_such_block"));

    assert_eq!(edits_asked(&mut view), []);
    assert_eq!(view.status(), "no.");
    assert_eq!(numbers(&view), [1, 2, 3]);
    assert_eq!(first_head(&view), (1, 0));
    assert_eq!(view.context("mode"), Some("insert"));
    press(&mut view, "y");
    assert_eq!(edits_asked(&mut view), [(1, (0, 0), "y".to_string())]);
}

/// Somebody else removes block 1 while a letter is in flight in it. The `space x` in line was for that block.
#[test]
fn a_space_x_for_a_block_that_is_gone_takes_no_other_out() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), two()]);
    press(&mut view, "i x");
    assert!(view.next_request().is_some());
    press(&mut view, "escape space x");

    view.take(list_changed(1, &[2], Vec::new()));
    view.take(refused("no_such_block"));

    assert_eq!(view.next_request(), None);
    assert_eq!(numbers(&view), [2]);
}

/// Bound where a person types: the indent that `o` gave goes out before the block does, and what they type in
/// the next block is another undo.
#[test]
fn a_block_taken_out_while_typing_leaves_no_blanks_and_ends_the_change() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == insert and prompt == closed\"\nkeys.\"ctrl-x\" = \"remove_from_document\"\n";
    let mut view = view_of_blocks_with_mapping(own, vec![block(1, "  one\nend\n"), two()]);
    press(&mut view, "o");
    assert_eq!(edit_asked(&mut view), ((5, 5), "\n  ".to_string()));
    view.take(typed(vec![change(1, 5, "\n  ")]));

    press(&mut view, "ctrl-x");
    let (range, text, group) = edit_and_group_asked(&mut view);
    assert_eq!((range, text.as_str(), group), ((6, 8), "", Some(1)));
    view.take(typed(vec![replacing(2, (6, 8), "")]));
    assert_eq!(view.next_request(), Some(request_to_remove_one()));
    view.take(one_is_removed());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![two()]));

    assert_eq!(view.context("mode"), Some("insert"));
    press(&mut view, "b");
    let (range, text, group) = edit_and_group_asked(&mut view);
    assert_eq!((range, text.as_str(), group), ((0, 0), "b", None));
}

// --- Taking all blocks out -------------------------------------------------------------------------

/// The start page shows then, whatever was selected, and one `u` brings all back. The cursor is at the top, in `now`,
/// though `at` is higher up in their file.
#[test]
fn space_x_with_shift_takes_all_blocks_out_and_one_undo_brings_them_back() {
    for keys in ["space X", "v l space X", "V space X"] {
        let mut desk = Desk::on_nodes(&[NOW, AT]);
        desk.press(&adding("s y s t e m _ c l o c k enter enter"));
        desk.press("G i x escape");
        let (blocks, before) = (numbers(&desk.view), desk.text());
        assert_eq!(blocks.len(), 3);

        desk.press(keys);
        assert!(desk.view.shows_the_start_page(), "{keys}");
        assert!(desk.view.selections().is_empty(), "{keys}");
        assert_eq!(desk.view.context("mode"), Some("normal"), "{keys}");

        desk.press("u");
        desk.take_pushes_until_blocks(3);
        assert_eq!(numbers(&desk.view), blocks, "{keys}");
        assert_eq!(desk.text(), before, "{keys}");
        assert_eq!(first_head(&desk.view), (blocks[0], THE_LEFT_EDGE), "{keys}");
    }
}

#[test]
fn what_is_unsaved_is_saved_after_all_blocks_were_taken_out() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    desk.press("j i x escape space X");

    desk.press("space w");

    assert_eq!(desk.view.status(), format!("{A_PATH} saved"));
    let written = desk.core.disk.read(A_PATH).unwrap();
    assert!(written.contains("    xpub fn at"), "{written}");
}

/// The operator gives up, as before `space x`, and nothing goes. The next `space X` takes all out.
#[test]
fn an_operator_that_waits_gives_up_and_the_blocks_stay() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    let text = desk.text();

    desk.press("d space X");
    assert_eq!((numbers(&desk.view).len(), desk.text()), (2, text));

    desk.press("space X");
    assert!(desk.view.shows_the_start_page());
}

#[test]
fn space_x_with_shift_in_an_empty_document_says_it_cannot_run() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());

    press(&mut view, "space X");

    assert_eq!(view.status(), "remove_all_from_document cannot run now");
    assert_eq!(view.next_request(), None);
}

/// Neither has a line to put the cursor on.
#[test]
fn blocks_that_never_had_a_text_here_go_with_all() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1), lost_block(2)]);
    assert!(view.selections().is_empty());

    press(&mut view, "space X");

    assert_eq!(view.next_request(), Some(request_to_remove_all()));
}

/// An `u` pressed at once is for the blocks that went, and an `x` has no text to take a character out of. The list of
/// the blocks may be told of before the reply or not.
#[test]
fn keys_typed_behind_space_x_with_shift_find_an_empty_document() {
    for the_list_is_first in [true, false] {
        let mut view = view_that_takes_all_out("x u");
        if the_list_is_first {
            view.take(list_changed(1, &[], Vec::new()));
        }

        view.take(all_are_removed());
        assert_eq!(view.next_request(), Some(text_of_main()));
        view.take(document_at(1, Vec::new()));

        let undo = Request::Undo {
            document: "main".to_string(),
        };
        assert_eq!(view.next_request(), Some(undo), "{the_list_is_first}");
    }
}

/// The keys were meant for an empty document, so they edit nothing in the blocks that stay.
#[test]
fn all_blocks_stay_when_the_core_refuses() {
    let mut view = view_that_takes_all_out("d d");

    view.take(refused("no_such_document"));

    assert_eq!(edits_asked(&mut view), []);
    assert_eq!(view.status(), "no.");
    assert_eq!(numbers(&view), [1, 2, 3]);
    assert_eq!(first_head(&view), (1, 0));
}

/// What the core did is seen once there is a connection again.
#[test]
fn a_link_that_closes_behind_space_x_with_shift_leaves_the_blocks_until_the_next() {
    let mut view = view_that_takes_all_out("j");

    view.take(Input::LinkClosed);
    assert_eq!(numbers(&view), [1, 2, 3]);
    press(&mut view, "space X");
    assert_eq!(view.next_request(), None);

    view.take(Input::LinkOpened);
    view.take(document_at(1, Vec::new()));
    assert!(view.shows_the_start_page());
    assert_eq!(view.next_request(), None);
}

/// A view of blocks 1, 2 and 3 that has just asked for all of them to be taken out, with `keys` pressed behind that.
fn view_that_takes_all_out(keys: &str) -> View {
    let blocks = vec![block(1, "one\n"), two(), three()];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    press(&mut view, "space X");
    press(&mut view, keys);
    assert_eq!(view.next_request(), Some(request_to_remove_all()));
    view
}

fn request_to_remove_all() -> Request {
    Request::RemoveAllBlocks {
        document: "main".to_string(),
    }
}

fn all_are_removed() -> Input {
    answered(Answer::AllBlocksRemoved {
        document: "main".to_string(),
    })
}

/// A view of blocks 1, 2 and 3, each of a file of its own, that has just asked for block 1 to be taken out, with
/// `keys` pressed behind that.
fn view_that_takes_the_first_of_three_out(keys: &str) -> View {
    let blocks = vec![block(1, "one\n"), two(), three()];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    press(&mut view, "space x");
    press(&mut view, keys);
    assert_eq!(view.next_request(), Some(request_to_remove_one()));
    view
}

fn request_to_remove_one() -> Request {
    Request::RemoveBlock {
        document: "main".to_string(),
        block: 1,
    }
}

fn one_is_removed() -> Input {
    answered(Answer::BlockRemoved {
        document: "main".to_string(),
        block: 1,
    })
}

/// Block 3, all of `src/c.rs`.
fn three() -> WireBlock {
    WireBlock {
        file: "src/c.rs".to_string(),
        ..block(3, "three\n")
    }
}

fn numbers(view: &View) -> Vec<u64> {
    view.blocks().iter().map(|block| block.number).collect()
}

/// The block that the first head is in, and its byte there.
fn first_head(view: &View) -> (u64, usize) {
    let at = view.selections()[0].head();
    (at.block, at.byte)
}

// --- What is refused -------------------------------------------------------------------------------

#[test]
fn a_refusal_closes_the_list_and_is_said() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press(TO_AT);
    press(&mut desk.view, "enter");

    let asked = desk.refuse_what_is_asked("no_such_node", "That node is gone.");
    desk.let_the_reply_come();

    assert!(matches!(asked, Request::AddBlock { .. }), "{asked:?}");
    assert_closed(&desk.view);
    assert_eq!(desk.view.status(), "That node is gone.");
    assert_eq!(desk.view.blocks().len(), 1);
}

/// The letters were typed for the list: run as commands, the `x` would take a character out.
#[test]
fn letters_typed_for_a_list_that_is_refused_do_nothing_in_the_text() {
    for (before, in_line) in [
        (TO_THE_LIST, "f i x"),
        (&adding("f i x enter"), "x x"),
        (&adding("f i x enter enter"), "x x"),
    ] {
        let mut desk = Desk::on_nodes(&[NOW]);
        let text = desk.text();
        let (settled, last) = before.rsplit_once(' ').unwrap();
        desk.press(settled);
        press(&mut desk.view, last);
        press(&mut desk.view, in_line);

        desk.refuse_what_is_asked("disk", "no.");
        desk.let_the_reply_come();

        assert_closed(&desk.view);
        assert_eq!(desk.view.status(), "no.", "{before}");
        assert_eq!(desk.text(), text, "{before}");
    }
}

#[test]
fn a_file_that_went_is_refused_and_said() {
    let mut desk = Desk::on_version_a();
    desk.press(&adding("s y s"));
    desk.core.disk.delete(SYSTEM_CLOCK_PATH);

    desk.press("enter");

    assert_closed(&desk.view);
    let refusal = desk.core.refusal_of_the_file(SYSTEM_CLOCK_PATH);
    assert_eq!(desk.view.status(), refusal.text);
}

/// The status row, where the list has its line, is to say that the core is gone.
#[test]
fn the_list_closes_with_the_connection() {
    for keys in [TO_THE_LIST, &adding("f i x enter")] {
        let mut desk = Desk::on_version_a();
        desk.press(keys);
        desk.view.take(Input::LinkClosed);
        assert_closed(&desk.view);

        desk.press(TO_THE_LIST);
        assert_closed(&desk.view);
        assert_eq!(
            desk.view.status(),
            "the core is not answering; trying again"
        );
    }
}

/// The `j` was typed for the list's line, and goes with it: no key pressed later types it into the text.
#[test]
fn a_begun_j_goes_with_the_list_when_the_connection_closes() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == insert and prompt == closed\"\nkeys.\"ctrl-a\" = \"add_to_document\"\n[[layer]]\nwhen = \"list == open\"\nkeys.\"j k\" = \"prompt_cancel\"\n";
    let mut view = view_of_blocks_with_mapping(own, vec![block(1, "one\n")]);
    press(&mut view, "i ctrl-a");
    view.next_request().unwrap();
    view.take(answered(Answer::Files(vec!["src/b.rs".to_string()])));
    press(&mut view, "j");
    assert_eq!(view.pending_keys(), "j");

    view.take(Input::LinkClosed);
    assert_eq!(view.pending_keys(), "");
    view.take(Input::LinkOpened);
    view.take(document_at(0, vec![block(1, "one\n")]));
    press(&mut view, "x");

    assert_eq!(edit_asked(&mut view), ((0, 0), "x".to_string()));
}

// --- With other mappings, and beside a change ------------------------------------------------------

/// A person's own mapping, which says nothing of the list, has its keys.
#[test]
fn a_mapping_that_begins_with_the_built_in_one_has_the_keys() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == normal and prompt == closed\"\nkeys.\"space w\" = \"save\"\n";
    let mut desk = Desk::with_mapping(own, "one\n");
    desk.press(&adding("ctrl-n"));
    assert_eq!(chosen(&desk.view), SYSTEM_CLOCK_PATH);

    desk.press("escape space w");
    assert_eq!(desk.view.status(), "nothing to save");
}

/// Bound where a person types: they go on typing in the added block, and that is another undo.
#[test]
fn a_block_added_while_typing_begins_another_change() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == insert and prompt == closed\"\nkeys.\"ctrl-a\" = \"add_to_document\"\n";
    let mut desk = Desk::with_mapping(own, "one\n");
    desk.core.disk.write("src/two.txt", "two\n");

    desk.press("i a ctrl-a t w o enter enter b");
    assert_eq!(desk.view.context("mode"), Some("insert"));
    assert_eq!(desk.text(), "aone\n");
    assert_eq!(desk.view.blocks()[1].text, "btwo\n");

    desk.press("escape u");
    assert_eq!(desk.text(), "aone\n");
    assert_eq!(desk.view.blocks()[1].text, "two\n");
}

#[test]
fn adding_a_block_is_no_change_to_repeat() {
    let mut desk = Desk::on_text("one\n");
    desk.press("x");
    let recorded = desk.view.recorded_change().cloned();
    assert!(recorded.is_some());

    desk.press(&adding("s y s ctrl-n ctrl-p enter enter"));

    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(desk.view.recorded_change(), recorded.as_ref());
}

fn to_add(kind: &str, first_line: &str, in_block: Option<u64>) -> WireNodeToAdd {
    WireNodeToAdd {
        node: WireNode {
            position: 0,
            version: "0".repeat(32),
            hash: "0".repeat(32),
        },
        kind: kind.to_string(),
        lines: (1, 1),
        first_line: first_line.to_string(),
        in_block,
    }
}
