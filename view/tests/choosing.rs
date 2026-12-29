//! The list from which a person adds blocks: its files, the nodes of one, what is typed to narrow them, and
//! the block that is added.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Request, WireNode, WireNodeToAdd, WirePlace};
use sorcerer_ide_view::frame::{ChoiceIs, Choices};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, list_changed, text_of_main};
use support::{
    A_PATH, Desk, SYSTEM_CLOCK_PATH, block, document_at, head, press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// The keys that open the list and choose `at` of version A.
const TO_AT: &str = "space a f i x enter p u b space f n space a t";

const IN_THE_DOCUMENT: &str = "  (in the document)";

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

    desk.press("space a");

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
    assert_eq!(head(&desk.view), 0);
    assert_eq!(desk.view.status(), "main  1 block");
}

#[test]
fn with_no_row_left_enter_does_nothing() {
    let mut desk = Desk::on_version_a();
    desk.press("space a z z z");
    desk.link.forget_the_requests_seen();

    desk.press("enter ctrl-n ctrl-p");

    assert_eq!(texts(&desk.view), [""; 0]);
    assert_eq!(line(&desk.view).as_deref(), Some("zzz"));
    assert!(desk.link.requests_seen().is_empty());
}

#[test]
fn a_changed_line_chooses_the_first_row_again() {
    let mut desk = Desk::on_version_a();
    desk.press("space a ctrl-n");
    assert_eq!(chosen(&desk.view), SYSTEM_CLOCK_PATH);

    desk.press("s");
    assert_eq!(chosen(&desk.view), texts(&desk.view)[0]);
    desk.press("ctrl-n");
    assert_eq!(chosen(&desk.view), texts(&desk.view)[1]);
    desk.press("backspace");
    assert_eq!(chosen(&desk.view), A_PATH);
}

#[test]
fn ten_rows_are_shown_around_the_chosen_one() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "space a");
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
fn enter_on_a_file_lists_its_nodes_and_marks_those_in_the_way() {
    let mut desk = Desk::on_nodes(&[NOW]);

    desk.press("space a f i x enter");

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
    assert_eq!(file.is, ChoiceIs::NotToBeChosen);
    assert_eq!(listed.rows[1].is, ChoiceIs::Chosen);

    desk.press("f n space n o w");
    let now = &choices(&desk.view).rows[0];
    let widest = "field_declaration".len();
    let kind = format!("{:widest$}", "function_item");
    assert_eq!(now.text, format!("{kind}  {NOW}{IN_THE_DOCUMENT}"));
    assert_eq!(now.is, ChoiceIs::NotToBeChosen);
}

#[test]
fn enter_on_a_node_adds_it_at_the_top_with_the_cursor_in_it() {
    let mut desk = Desk::on_nodes(&[NOW]);

    desk.press(TO_AT);
    desk.press("enter");

    let seen = desk.link.requests_seen();
    assert!(
        seen.iter().any(
            |request| matches!(request, Request::AddBlock { place, .. } if *place == WirePlace::Top)
        ),
        "{seen:?}"
    );
    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(desk.view.blocks()[0].first_line, AT);
    let at = desk.view.selections()[0].head();
    assert_eq!((at.block, at.byte), (desk.view.blocks()[0].number, 0));
    assert_eq!(desk.view.selections().len(), 1);
    assert_closed(&desk.view);
    assert_eq!(desk.view.status(), "main  2 blocks");
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

#[test]
fn the_added_block_is_shown_in_the_window() {
    let mut desk = Desk::on_version_a();
    desk.press("G");
    desk.press("space a s y s t e m enter enter");

    assert_eq!(desk.view.blocks()[0].file, SYSTEM_CLOCK_PATH);
    let cursor = desk.view.frame().cursor.expect("the cursor is shown");
    assert_eq!((cursor.row, cursor.column), (1, 0));
}

#[test]
fn the_choice_steps_over_marked_rows_and_stops_at_the_ends() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "space a");
    view.next_request().unwrap();
    view.take(answered(Answer::Files(vec!["src/a.rs".to_string()])));
    press(&mut view, "enter");
    view.next_request().unwrap();
    let nodes = [
        ("file", "", Some(1)),
        ("item", "one", None),
        ("item", "two", Some(1)),
        ("item", "three", None),
        ("item", "four", Some(1)),
    ];
    let nodes = nodes.map(|(kind, first_line, in_block)| to_add(kind, first_line, in_block));
    view.take(answered(Answer::NodesToAdd(nodes.to_vec())));

    for (key, expected) in [
        ("up", "item  one"),
        ("ctrl-n", "item  three"),
        ("down", "item  three"),
        ("ctrl-p", "item  one"),
        ("down", "item  three"),
        ("up", "item  one"),
    ] {
        press(&mut view, key);
        assert_eq!(chosen(&view), expected, "{key}");
    }
}

#[test]
fn where_every_row_is_marked_none_is_chosen() {
    let mut desk = Desk::on_version_a();
    desk.press("space a f i x enter");
    let rows = choices(&desk.view).rows;
    assert!(rows.iter().all(|row| row.is == ChoiceIs::NotToBeChosen));
    let label = choices(&desk.view).label;

    desk.press("ctrl-n enter");

    assert_eq!(choices(&desk.view).label, label);
    assert_eq!(desk.view.blocks().len(), 1);
}

#[test]
fn a_file_of_one_node_lists_its_own_row() {
    let mut desk = Desk::on_version_a();
    desk.core.disk.write("src/one.txt", "one\n");
    desk.press("space a o n e enter");

    assert_eq!(texts(&desk.view), ["file  (whole file, 1 line)"]);
    desk.press("enter");
    assert_eq!(desk.text(), "one\n");
    assert_eq!(desk.view.blocks().len(), 2);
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
    desk.press("space a f i x enter");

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
    desk.press("space a f i x");
    let before = desk.view.frame();

    desk.press("f5");

    assert_eq!(desk.view.frame(), before);
}

#[test]
fn the_list_of_keys_is_not_shown_with_the_list() {
    let mut desk = Desk::on_version_a();
    desk.press("f1");
    assert!(desk.view.frame().keys.is_some());

    desk.press("space a");
    let frame = desk.view.frame();
    assert_eq!(frame.keys, None);
    assert_eq!(frame.rows.len(), 20 - 2);

    desk.press("escape");
    assert!(desk.view.frame().keys.is_some());
}

/// The operator is given up, as by any action that is no motion, and the key does no more.
#[test]
fn an_operator_that_waits_is_given_up() {
    let mut desk = Desk::on_version_a();

    desk.press("d space a");

    assert_closed(&desk.view);
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert!(desk.link.requests_seen().is_empty());
}

// --- What is typed while the core answers ----------------------------------------------------------

#[test]
fn keys_typed_before_the_files_come_narrow_them_in_order() {
    let mut desk = Desk::on_version_a();

    desk.press_with_the_reply_held("space a f i x");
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

    assert_eq!(desk.view.blocks().len(), 2);
    // The block begins at the comment above `at`, which is part of it.
    let first = "jx    /// A clock that always says `time`.";
    assert_eq!(desk.text().lines().next(), Some(first));
    assert_eq!(
        desk.view.blocks()[1].text.lines().next(),
        Some("    fn now(&self) -> SystemTime {")
    );
}

/// Keys that wait while the list is open are for its line, whatever becomes of the cursor's block.
#[test]
fn keys_for_the_list_are_kept_when_somebody_removes_the_cursors_block() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "space a");
    view.next_request().unwrap();
    press(&mut view, "f i x");

    view.take(list_changed(1, &[], Vec::new()));
    view.take(answered(Answer::Files(vec![A_PATH.to_string()])));

    assert_eq!(line(&view).as_deref(), Some("fix"));
}

/// The list of the blocks may be told of before the document is read again, and after.
#[test]
fn the_cursor_is_in_the_added_block_whichever_comes_first() {
    for the_list_is_first in [true, false] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
        press(&mut view, "space a");
        view.next_request().unwrap();
        view.take(answered(Answer::Files(vec!["src/b.rs".to_string()])));
        press(&mut view, "enter");
        view.next_request().unwrap();
        view.take(answered(Answer::NodesToAdd(vec![to_add("file", "", None)])));
        press(&mut view, "enter");
        assert!(matches!(
            view.next_request(),
            Some(Request::AddBlock { .. })
        ));

        let mut added = block(2, "two\n");
        added.file = "src/b.rs".to_string();
        let told = || list_changed(1, &[2, 1], vec![added.clone()]);
        let block_added = answered(Answer::BlockAdded {
            block: added.clone(),
        });
        let read = document_at(1, vec![added.clone(), block(1, "one\n")]);
        if the_list_is_first {
            view.take(told());
        }
        view.take(block_added);
        assert_eq!(view.next_request(), Some(text_of_main()));
        view.take(read);
        if !the_list_is_first {
            view.take(told());
        }

        let at = view.selections()[0].head();
        assert_eq!((at.block, at.byte), (2, 0), "{the_list_is_first}");
        assert_eq!(view.blocks().len(), 2);
        assert!(view.settled());
    }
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
        ("space a", "f i x"),
        ("space a f i x enter", "x x"),
        ("space a f i x enter enter", "x x"),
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
    desk.press("space a s y s");
    desk.core.disk.delete(SYSTEM_CLOCK_PATH);

    desk.press("enter");

    assert_closed(&desk.view);
    let refusal = desk.core.refusal_of_the_file(SYSTEM_CLOCK_PATH);
    assert_eq!(desk.view.status(), refusal.text);
}

/// The status row, where the list has its line, is to say that the core is gone.
#[test]
fn the_list_closes_with_the_connection() {
    for keys in ["space a", "space a f i x enter"] {
        let mut desk = Desk::on_version_a();
        desk.press(keys);
        desk.view.take(Input::LinkClosed);
        assert_closed(&desk.view);

        desk.press("space a");
        assert_closed(&desk.view);
        assert_eq!(
            desk.view.status(),
            "the core is not answering; trying again"
        );
    }
}

// --- With other mappings, and beside a change ------------------------------------------------------

/// A person's own mapping, which says nothing of the list, has its keys.
#[test]
fn a_mapping_that_begins_with_the_built_in_one_has_the_keys() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == normal and prompt == closed\"\nkeys.\"space w\" = \"save\"\n";
    let mut desk = Desk::with_mapping(own, "one\n");
    desk.press("space a ctrl-n");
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
    assert_eq!(desk.text(), "btwo\n");
    assert_eq!(desk.view.blocks()[1].text, "aone\n");

    desk.press("escape u");
    assert_eq!(desk.text(), "two\n");
    assert_eq!(desk.view.blocks()[1].text, "aone\n");
}

#[test]
fn adding_a_block_is_no_change_to_repeat() {
    let mut desk = Desk::on_text("one\n");
    desk.press("x");
    let recorded = desk.view.recorded_change().cloned();
    assert!(recorded.is_some());

    desk.press("space a s y s ctrl-n ctrl-p enter enter");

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
