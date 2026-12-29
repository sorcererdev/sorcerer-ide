//! `repeat`: what is recorded of a change, and what running it again does. What `.` gives key by key is
//! measured in `neovim.rs`.

mod support;

use sorcerer_ide::protocol::messages::{Message, Push, Request};
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::register::RegisterName;
use sorcerer_ide_view::view::View;
use support::asked::edits_sent;
use support::keys::{agent_renames_at, assert_typed};
use support::{Desk, press};

/// The built-in mapping with some keys more: `j k` leaves typing, as a person may have it, `ctrl-z`
/// repeats while typing, `Q` makes two edits with a move between them, `K` deletes a word that it
/// selects itself, and `U` types and then takes that back.
const MAPPING: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
keys."ctrl-z" = "repeat"
[[layer]]
when = "mode == normal and prompt == closed"
keys."Q" = ["insert_text a", "move left", "insert_text b"]
keys."K" = ["select inside_word", "delete"]
keys."U" = ["insert_text a", "undo"]
"#;

// --- What a test does ------------------------------------------------------------------------------

fn desk_on(text: &str) -> Desk {
    Desk::with_mapping(MAPPING, text)
}

/// The recorded change: the text form of each action. Empty when nothing is recorded.
fn recorded(view: &View) -> Vec<String> {
    let record = view.recorded_change();
    record.map_or(Vec::new(), |record| {
        record.actions.iter().map(|action| action.text()).collect()
    })
}

fn recorded_count(view: &View) -> Option<usize> {
    view.recorded_change().unwrap().count
}

fn click(desk: &mut Desk, row: usize, column: usize) {
    desk.view.take(Input::Click(Pointer { row, column }));
}

fn line_36(desk: &Desk) -> String {
    desk.text().lines().nth(35).unwrap().to_string()
}

/// Gives the view the reply it awaits, and what came before it, and sends nothing of what it asks next.
fn take_the_reply_alone(desk: &mut Desk) {
    loop {
        let message = desk.link.next_soon();
        let is_the_reply = matches!(message, Message::Reply(_));
        desk.view.take(Input::FromCore(message));
        if is_the_reply {
            return;
        }
    }
}

/// The groups that the requests to type have named since the first `after` of them.
fn groups_named(desk: &Desk, after: usize) -> Vec<Option<u64>> {
    let seen = desk.link.requests_seen();
    let groups = seen.into_iter().filter_map(|request| match request {
        Request::TypeInBlocks { group, .. } => Some(group),
        _ => None,
    });
    groups.skip(after).collect()
}

// --- What is recorded ------------------------------------------------------------------------------

#[test]
fn the_example_s_last_row() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("c w n o w escape");
    assert_eq!(
        recorded(&desk.view),
        [
            "operator change",
            "move end_of_the_run_or_next_word_start",
            "set mode insert",
            "insert_text now",
            "move left",
            "set mode normal",
        ]
    );
    let before = desk.text();
    assert_eq!(before.lines().nth(36), Some("    }"));

    desk.press("j .");
    assert_eq!(desk.text().lines().nth(36), Some("    now"));
    assert_eq!(desk.view.context("mode"), Some("normal"));

    desk.press("u");
    assert_eq!(desk.text(), before);
}

/// The maintainer leaves typing with `j k`. The `j` that begins it is no text.
#[test]
fn a_change_that_two_keys_ended() {
    let mut desk = desk_on("one two three\n");

    desk.press("c w n o w j k");
    assert_typed(&desk, "now two three\n", 2, "normal");
    assert_eq!(
        recorded(&desk.view)[3..],
        ["insert_text now", "move left", "set mode normal"]
    );

    desk.press("w .");
    assert_typed(&desk, "now now three\n", 6, "normal");
    desk.press("u");
    assert_typed(&desk, "now two three\n", 4, "normal");
}

/// A `j` that no `k` came after is text.
#[test]
fn a_sequence_that_came_to_nothing_is_typed_text() {
    let mut desk = desk_on("c\n");

    desk.press("i j a j k");
    assert_eq!(
        recorded(&desk.view),
        [
            "set mode insert",
            "cancel",
            "insert_text ja",
            "move left",
            "set mode normal"
        ]
    );

    desk.press(".");
    assert_typed(&desk, "jjaac\n", 2, "normal");
}

#[test]
fn typed_text_is_one_run() {
    let mut desk = desk_on("x\n");

    desk.press("i a b backspace c escape");

    assert_eq!(recorded(&desk.view)[2], "insert_text ac");
}

#[test]
fn a_backspace_with_no_text_before_it_is_an_action_of_its_own() {
    let mut desk = desk_on("one two\n");

    desk.press("w i backspace b escape");
    assert_typed(&desk, "onebtwo\n", 3, "normal");
    assert_eq!(recorded(&desk.view)[2..4], ["delete_back", "insert_text b"]);

    desk.press("$ .");
    assert_typed(&desk, "onebtbo\n", 5, "normal");
}

/// Neovim leaves it out too.
#[test]
fn a_backspace_that_took_nothing_is_not_recorded() {
    let mut desk = desk_on("one\n");

    desk.press("i backspace a escape");
    assert_eq!(recorded(&desk.view)[2], "insert_text a");

    desk.press("$ .");
    assert_typed(&desk, "aonae\n", 3, "normal");
}

/// To type and take it back is to keep the line's indent, which nobody would have typed after else. More
/// text takes the place of both.
#[test]
fn text_that_was_taken_back_whole() {
    let mut desk = desk_on("  a\n  b\n");
    desk.press("o x backspace escape");
    assert_eq!(desk.text(), "  a\n  \n  b\n");
    assert_eq!(recorded(&desk.view)[2..4], ["insert_text x", "delete_back"]);

    desk.press("j .");
    assert_typed(&desk, "  a\n  \n  b\n  \n", 12, "normal");

    desk.press("A x backspace y backspace z escape");
    assert_eq!(recorded(&desk.view)[3], "insert_text z");
}

/// The count and the register are what waited when the first edit was made, and what only shows or
/// asks something is in no record.
#[test]
fn what_waited_and_what_is_never_recorded() {
    let mut desk = desk_on("a b c d e f g h\n");

    desk.press("2 \" + f1 d 3 w f1");

    let record = desk.view.recorded_change().unwrap().clone();
    assert_eq!(record.count, Some(6));
    assert_eq!(record.register, Some(RegisterName::Clipboard));
    assert_eq!(
        recorded(&desk.view),
        [
            "operator delete",
            "move next_word_start_or_lines_left_blank"
        ]
    );
}

/// An action asked for in the prompt is recorded as itself. The prompt and its line are not.
#[test]
fn an_action_from_the_prompt() {
    let mut desk = desk_on("a\n");
    desk.press("y y");

    desk.press(": p a s t e space a f t e r enter");
    assert_eq!(recorded(&desk.view), ["paste after"]);

    desk.press(": r e p e a t enter");
    assert_eq!(desk.text(), "a\na\na\n");
}

#[test]
fn what_makes_no_edit_leaves_the_record_as_it_was() {
    let mut desk = desk_on("one two three four\n");
    desk.press("x");
    let was = recorded(&desk.view);
    assert_eq!(was, ["operator delete", "move right"]);

    let tried = [
        "w",
        "y w",
        "i escape",
        "u",
        "ctrl-r",
        ": s a v e enter",
        "v escape",
        "d escape",
    ];
    for keys in tried {
        desk.press(keys);
        assert_eq!(recorded(&desk.view), was, "{keys}");
    }
}

#[test]
fn a_change_on_a_selection_is_not_recorded() {
    for keys in ["v e d", "v d", "V y v d", "v e c n escape", "y l v e p"] {
        let mut desk = desk_on("one two three\nfour five\n");
        desk.press("x");
        desk.press(keys);
        assert_eq!(
            recorded(&desk.view),
            ["operator delete", "move right"],
            "{keys}"
        );
    }
    let mut desk = desk_on("one two three\n");
    desk.press("x v e d .");
    assert_typed(&desk, "two three\n", 0, "normal");
}

/// The selection is the row's own doing, so the row can make it again.
#[test]
fn a_row_that_selects_what_it_deletes_is_recorded() {
    let mut desk = desk_on("one two\n");

    desk.press("K w .");

    assert_eq!(recorded(&desk.view), ["select inside_word", "delete"]);
    assert_eq!(desk.text(), " \n");
}

/// What the core refused was not typed.
#[test]
fn a_refused_letter_is_in_no_record() {
    let mut desk = desk_on("x\n");
    desk.press("i a");
    press(&mut desk.view, "b");
    desk.refuse_what_is_asked("no_such_block", "no.");
    desk.press("c escape");

    assert_eq!(recorded(&desk.view)[2], "insert_text ac");
}

// --- Running it again ------------------------------------------------------------------------------

#[test]
fn a_count_replaces_the_recorded_one() {
    let mut desk = desk_on("a b c d e f\n");
    desk.press("d w 2 .");
    assert_typed(&desk, "d e f\n", 0, "normal");
    assert_eq!(recorded_count(&desk.view), None);

    desk.press(".");
    assert_typed(&desk, "e f\n", 0, "normal");

    let mut desk = desk_on("abcdefgh\n");
    desk.press("3 x");
    assert_eq!(recorded_count(&desk.view), Some(3));
    desk.press("1 . .");
    assert_typed(&desk, "h\n", 0, "normal");
}

#[test]
fn nothing_recorded() {
    let mut desk = desk_on("one\n");

    desk.press("3 .");

    assert_eq!(desk.view.status(), "repeat cannot run now");
    assert_eq!(desk.view.context("count"), Some("none"));
    assert_typed(&desk, "one\n", 0, "normal");
}

/// Every edit pauses the row, and all of them are one undo.
#[test]
fn a_repeat_is_one_undo_of_its_own() {
    let mut desk = desk_on("  one\n");
    desk.press("o a enter b escape");
    assert_eq!(desk.text(), "  one\n  a\n  b\n");
    let sent = edits_sent(&desk).len();

    desk.press(".");
    assert_eq!(desk.text(), "  one\n  a\n  b\n  a\n  b\n");
    let groups = groups_named(&desk, sent);
    assert_eq!(groups.len(), 4);
    assert_eq!(groups[0], None);
    assert!(groups[1].is_some() && groups[1..].iter().all(|group| *group == groups[1]));

    desk.press("u");
    assert_eq!(desk.text(), "  one\n  a\n  b\n");
    desk.press("u");
    assert_eq!(desk.text(), "  one\n");
}

#[test]
fn keys_pressed_while_it_runs_come_after_it() {
    let mut desk = desk_on("one two three four\n");
    desk.press("c w n o w escape w");

    desk.press_with_the_reply_held(". w x");
    desk.let_the_reply_come();

    assert_typed(&desk, "now now hree four\n", 8, "normal");
}

#[test]
fn a_repeat_of_a_new_line_takes_its_indent_out_again() {
    let mut desk = desk_on("  a\nb\n");
    desk.press("o escape");
    assert_eq!(desk.text(), "  a\n\nb\n");
    assert_eq!(
        recorded(&desk.view),
        [
            "open_line below",
            "set mode insert",
            "move left",
            "set mode normal"
        ]
    );

    desk.press("k .");
    assert_eq!(desk.text(), "  a\n\n\nb\n");
    desk.press("u");
    assert_eq!(desk.text(), "  a\n\nb\n");
}

/// Heads rest between the steps of a row, but not where an edit has just left them.
#[test]
fn at_a_line_s_end_and_on_an_empty_line() {
    let tried = [
        ("ab\n\ncd\n", "A x escape j .", "abx\nx\ncd\n", 4),
        ("ab\n\ncd\n", "A x escape j j .", "abx\n\ncdx\n", 7),
        ("ab\n\ncd\n", "a x escape j .", "axb\nx\ncd\n", 4),
        ("ab cd\ne fg\n", "w C x escape j 0 w .", "ab x\ne x\n", 7),
        (
            "ab cd\ne fg\n",
            "w c w x y escape j 0 w .",
            "ab xy\ne xy\n",
            9,
        ),
        ("ab\n\n\n", "j i x y escape j .", "ab\nxy\nxy\n", 7),
        ("ab\ncd", "A enter x escape j .", "ab\nx\ncd\nx\n", 8),
    ];
    for (text, keys, gives, at) in tried {
        let mut desk = desk_on(text);
        desk.press(keys);
        assert_typed(&desk, gives, at, "normal");
    }
}

// --- A change that a move closed, or that began after one ------------------------------------------

#[test]
fn after_a_click_while_typing() {
    let mut desk = desk_on("one\ntwo\n");
    desk.press("i a");
    click(&mut desk, 2, 1);
    desk.press("b escape");
    assert_eq!(desk.text(), "aone\ntbwo\n");
    assert_eq!(
        recorded(&desk.view),
        ["insert_text b", "move left", "set mode normal"]
    );

    desk.press("k .");
    assert_typed(&desk, "abone\ntbwo\n", 1, "normal");
}

/// Its record has nothing that leaves typing, and yet `.` leaves the mode as it was.
#[test]
fn a_change_that_a_click_closed() {
    let mut desk = desk_on("one\ntwo\n");
    desk.press("i a");
    click(&mut desk, 2, 1);
    assert_eq!(
        recorded(&desk.view),
        ["set mode insert", "cancel", "insert_text a"]
    );

    desk.press("escape .");
    assert_typed(&desk, "aone\natwo\n", 6, "normal");
    desk.press("u");
    assert_eq!(desk.text(), "aone\ntwo\n");
}

/// Nothing can drag again without the pointer.
#[test]
fn a_change_that_a_drag_closed() {
    let mut desk = desk_on("one\ntwo\n");
    desk.press("i a");
    desk.view.take(Input::Drag(Pointer { row: 2, column: 1 }));
    assert_eq!(desk.view.context("mode"), Some("visual"));

    desk.press("escape 0 .");

    assert_typed(&desk, "aone\natwo\n", 6, "normal");
}

/// What is typed is closed and recorded first. Its indent, which nobody typed after, goes out.
#[test]
fn a_repeat_while_typing() {
    let mut desk = desk_on("  a\n");

    desk.press("o b enter ctrl-z");
    assert_typed(&desk, "  a\n  b\n\nb\n\n", 11, "insert");

    desk.press("escape u");
    assert_eq!(desk.text(), "  a\n  b\n\n");
    desk.press("u");
    assert_eq!(desk.text(), "  a\n");
}

// --- The register and the clipboard ----------------------------------------------------------------

/// The register is used as it is then: `x` of another letter came between.
#[test]
fn a_paste_uses_the_register_as_it_is_then() {
    let mut desk = desk_on("abc\n");
    desk.press("y l p");
    assert_eq!(desk.text(), "aabc\n");

    desk.press("$ y l .");

    assert_eq!(desk.text(), "aabcc\n");
}

#[test]
fn a_paste_from_the_clipboard_reads_it_again() {
    let mut desk = desk_on("ab\n");
    desk.press("3 \" + p");
    assert_eq!(desk.view.next_effect(), Some(Effect::ReadClipboard));
    desk.view.take(Input::Clipboard(Some("x".to_string())));
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "axxxb\n");

    desk.press(". $");
    assert_eq!(desk.view.next_effect(), Some(Effect::ReadClipboard));
    assert_eq!(desk.view.next_effect(), None);
    desk.view.take(Input::Clipboard(Some("y".to_string())));
    desk.let_the_reply_come();

    assert_typed(&desk, "axxxyyyb\n", 7, "normal");
}

/// It takes the place of the recorded one, as a count does, and for this once.
#[test]
fn a_register_replaces_the_recorded_one() {
    let mut desk = desk_on("ab\n");
    desk.press("y l p \" + .");
    assert_eq!(desk.view.next_effect(), Some(Effect::ReadClipboard));
    desk.view.take(Input::Clipboard(Some("x".to_string())));
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "aaxb\n");
    desk.press(".");
    assert_eq!(desk.view.next_effect(), None);
    assert_eq!(desk.text(), "aaxab\n");

    let mut desk = desk_on("abc\n");
    desk.press("x \" + .");
    assert_eq!(
        desk.view.next_effect(),
        Some(Effect::ToClipboard("b".to_string()))
    );

    let mut desk = desk_on("abc\n");
    desk.press("\" + x \" \" .");
    assert_eq!(
        desk.view.next_effect(),
        Some(Effect::ToClipboard("a".to_string()))
    );
    assert_eq!(desk.view.next_effect(), None);
}

// --- What others do meanwhile, and refusals --------------------------------------------------------

/// The agent's edit is above. It comes between the two edits, or before the first is made.
#[test]
fn a_push_while_it_runs() {
    let after = |play: &dyn Fn(&mut Desk)| {
        let mut desk = Desk::with_mapping(MAPPING, support::VERSION_A).at(1033);
        desk.press("Q");
        assert_eq!(line_36(&desk), "        self.batime");
        play(&mut desk);
        desk.let_the_reply_come();
        assert!(desk.text().contains("pub fn at_time("));
        assert!(
            desk.text().contains("        self.bbaatime\n"),
            "{}",
            desk.text()
        );
        desk.press("u");
        assert!(desk.text().contains("        self.batime\n"));
    };
    after(&|desk| {
        desk.press_with_the_reply_held(".");
        agent_renames_at(desk);
    });
    after(&|desk| {
        agent_renames_at(desk);
        desk.press_with_the_reply_held(".");
    });
}

/// The document is read again after `fg` was taken out and before `x` is typed. Behind the last letter is
/// no place for the cursor in `normal`, but the row is not done: `x` goes in there all the same.
#[test]
fn a_document_read_again_while_it_runs() {
    let mut desk = desk_on("ab cd\ne fg\n");
    desk.press("w C x escape j 0 w");

    desk.press_with_the_reply_held(".");
    let list_changed = Push::BlocksChanged {
        document: "main".to_string(),
        list: 1,
        order: vec![1],
        blocks: Vec::new(),
    };
    desk.view.take(Input::FromCore(Message::Push(list_changed)));
    desk.let_the_reply_come();

    assert_typed(&desk, "ab x\ne x\n", 7, "normal");
}

/// It stops there. What it had done is one undo, the record is kept, and nobody is left typing.
#[test]
fn a_repeat_that_is_refused_in_the_middle() {
    let mut desk = desk_on("one two three\n");
    desk.press("c w n o w escape w");
    let was = recorded(&desk.view);

    desk.press_with_the_reply_held(".");
    take_the_reply_alone(&mut desk);
    desk.refuse_what_is_asked("no_such_block", "no.");

    assert_eq!(desk.view.status(), "no.");
    assert_typed(&desk, "now  three\n", 4, "normal");
    assert_eq!(recorded(&desk.view), was);

    desk.press("u .");
    assert_typed(&desk, "now now three\n", 6, "normal");
}

/// It stops at the first action that cannot run.
#[test]
fn a_repeat_that_cannot_go_on() {
    let mut desk = desk_on("one two\n(a)\n");
    desk.press("j d i ( k .");

    assert_eq!(desk.text(), "one two\n()\n");
    assert_eq!(recorded(&desk.view).len(), 2);
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert!(desk.view.settled());
}

/// An operator that acted on what its row had selected does not wait for a motion when the row, run again,
/// finds nothing to select.
#[test]
fn a_repeat_that_finds_nothing_to_select() {
    let mapping = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == normal and prompt == closed"
keys."R" = ["extend right", "operator change", "set mode insert"]
"#;
    let mut desk = Desk::with_mapping(mapping, "ab\n\ncd\n");
    desk.press("R x escape");
    assert_eq!(desk.text(), "xb\n\ncd\n");

    desk.press("j .");

    assert_eq!(desk.view.status(), "change cannot run now");
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_typed(&desk, "xb\n\ncd\n", 3, "normal");
}

/// The change leaves a person typing, as a click closed it. Neither of two repeats in one row does.
#[test]
fn two_repeats_in_one_row() {
    let mapping = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == normal and prompt == closed"
keys."T" = ["repeat", "repeat"]
"#;
    let mut desk = Desk::with_mapping(mapping, "one\ntwo\n");
    desk.press("i a");
    click(&mut desk, 2, 1);

    desk.press("escape T");

    assert_eq!(desk.text(), "aone\naatwo\n");
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

/// What a row does and then takes back itself is no change to repeat.
#[test]
fn an_undone_row_is_not_recorded() {
    let mut desk = desk_on("one\n");
    desk.press("x U");

    assert_eq!(desk.text(), "ne\n");
    assert_eq!(recorded(&desk.view), ["operator delete", "move right"]);
}
