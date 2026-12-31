//! Deleting the definition at the cursor: the question, what answers it, and where the cursor is afterwards.
//!
//! In version A of `fixed_clock.rs` the function `now` is on lines 35 to 37, in an `impl` on lines 34 to 38.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Request, WireBlock, WireBlockChange, WireDefinition, WireEdit, WireNode,
};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::view::View;
use support::asked::{edit_and_group_asked, edit_asked, edits_in};
use support::by_hand::{
    answered, block_after, change, list_changed, pushed, refused, replacing, text_of_main, typed,
    version,
};
use support::{
    A_PATH, Clipboard, Desk, VERSION_A, anchor_and_head, block, document_at, head, lost_block,
    press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// The keys for a person who types: a definition is deleted without leaving that, and `j k` leaves it.
const WHILE_TYPING: &str = r#"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."ctrl-x" = "delete_definition"
keys."j k" = ["move left", "set mode normal"]
"#;

const NOW: &str = "fn now(&self) -> SystemTime {";
const AT: &str = "pub fn at(time: SystemTime) -> Self {";

const TEXT_OF_NOW: &str = "    fn now(&self) -> SystemTime {\n        self.time\n    }\n";

const ABOUT_NOW: &str = "delete fn now from fixed_clock.rs, lines 35-37? y/n";

/// Where the text of both functions begins: they are in an `impl`, and the four blanks before them are hidden.
const THE_LEFT_EDGE: usize = 4;

/// Two functions of one file, and what is left of it without one of them.
const TWO: &str = "fn a() {\n    one();\n}\n\nfn b() {\n    two();\n}\n";
const ONLY_A: &str = "fn a() {\n    one();\n}\n";
const ONLY_B: &str = "fn b() {\n    two();\n}\n";

fn is_asking(view: &View) -> bool {
    view.context("prompt") == Some("question")
}

fn numbers(view: &View) -> Vec<u64> {
    view.blocks().iter().map(|block| block.number).collect()
}

/// The block that the first head is in, and its byte there.
fn first_head(view: &View) -> (u64, usize) {
    let at = view.selections()[0].head();
    (at.block, at.byte)
}

/// The file on the disk once the document is saved.
fn saved(desk: &mut Desk) -> String {
    desk.press("space w");
    desk.core.disk.read(A_PATH).unwrap()
}

// --- The question ----------------------------------------------------------------------------------

#[test]
fn space_d_asks_and_changes_nothing() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    desk.press("G");

    desk.press("space d");

    assert_eq!(desk.view.status(), ABOUT_NOW);
    assert_eq!(desk.view.frame().status, ABOUT_NOW);
    assert!(is_asking(&desk.view));
    assert_eq!(desk.view.blocks().len(), 2);
    assert_eq!(desk.view.blocks()[1].text, TEXT_OF_NOW);
    assert!(desk.view.settled());
}

#[test]
fn a_definition_of_one_line_has_the_line() {
    let mut desk = Desk::on_the_file("fn a() {}\n\nfn b() {}\n");
    desk.press("j j space d");
    assert_eq!(
        desk.view.status(),
        "delete fn b from fixed_clock.rs, line 3? y/n"
    );
}

/// The window has about 120 columns: the lines and `y/n` are to be seen whatever the names are.
#[test]
fn a_long_name_is_cut_in_the_middle() {
    let mut view = view_that_asks_about(WireDefinition {
        name: format!("the_first{}the_last", "_and".repeat(20)),
        file: format!("src/{}.rs", "folder_".repeat(9)),
        lines: (1035, 1037),
        ..one()
    });

    let asked = view.status().to_string();
    assert!(asked.starts_with("delete fn the_first"), "{asked}");
    assert!(asked.contains("the_last from folder_"), "{asked}");
    assert!(asked.ends_with(".rs, lines 1035-1037? y/n"), "{asked}");
    assert!(asked.chars().count() <= 115, "{asked}");
    press(&mut view, "n");

    let accents = WireDefinition {
        name: "é".repeat(50),
        ..one()
    };
    assert!(view_that_asks_about(accents).status().contains("é...é"));
}

/// Neither is run as what it is elsewhere, bound or not.
#[test]
fn any_other_key_closes_the_question_and_does_nothing_else() {
    for key in [
        "n",
        "escape",
        "x",
        "i",
        "d",
        "u",
        "p",
        ".",
        ":",
        "/",
        "space",
        "g",
        "3",
        "j",
        "Y",
        "enter",
        "backspace",
        "ctrl-d",
        "ctrl-r",
        "cmd-v",
        "cmd-x",
        "f12",
    ] {
        let mut desk = Desk::on_nodes(&[NOW]).at(THE_LEFT_EDGE + 3);
        desk.clipboard = Clipboard::holding("pasted");
        desk.press("space d");
        assert!(is_asking(&desk.view));

        desk.press(key);

        assert_eq!(desk.view.context("prompt"), Some("closed"), "{key}");
        assert_eq!(desk.view.status(), "main  1 block", "{key}");
        assert_eq!(desk.text(), TEXT_OF_NOW, "{key}");
        assert_eq!(head(&desk.view), THE_LEFT_EDGE + 3, "{key}");
        assert_eq!(desk.view.context("mode"), Some("normal"), "{key}");
        assert_eq!(desk.view.context("waiting"), Some("nothing"), "{key}");
        assert_eq!(desk.view.context("count"), Some("none"), "{key}");
        assert_eq!(desk.view.pending_keys(), "", "{key}");
        assert_eq!(desk.view.frame().prompt, None, "{key}");
    }
}

/// A mapping of a person's own may bind keys whatever the prompt is. Such a row does not run behind the question.
#[test]
fn a_key_that_is_always_bound_only_closes_the_question() {
    let own = r#"
parent = "vim"
[[layer]]
keys."escape" = ["cancel", "delete_back"]
keys."z" = ["cancel", "insert_text z"]
keys."q q" = "insert_text q"
click = ["cancel", "insert_text c"]
"#;
    for key in ["escape", "z", "q", "a click"] {
        let mut view = view_of_blocks_with_mapping(own, vec![block(1, "one\n")]);
        press(&mut view, "l space d");
        assert!(view.next_request().is_some());
        view.take(found(one()));
        assert!(is_asking(&view));

        match key {
            "a click" => click(&mut view),
            key => press(&mut view, key),
        }

        assert!(!is_asking(&view), "{key}");
        assert_eq!(view.next_request(), None, "{key}");
        assert_eq!(view.pending_keys(), "", "{key}");
    }
}

#[test]
fn a_click_or_a_drag_closes_the_question_and_leaves_the_cursor() {
    let pointer = Pointer { row: 1, column: 0 };
    for input in [Input::Click(pointer), Input::Drag(pointer)] {
        let mut desk = Desk::on_nodes(&[NOW]).at(THE_LEFT_EDGE + 3);
        desk.press("space d");

        desk.view.take(input);

        assert!(!is_asking(&desk.view));
        let at = THE_LEFT_EDGE + 3;
        assert_eq!(anchor_and_head(&desk.view), (at, at));
        assert_eq!(desk.view.context("mode"), Some("normal"));
    }
}

#[test]
fn the_wheel_scrolls_and_leaves_the_question_open() {
    let mut desk = Desk::on_version_a();
    desk.press("G k k space d");
    let rows = desk.view.frame().rows;

    desk.view.take(Input::Wheel { rows: -3 });

    assert_ne!(desk.view.frame().rows, rows);
    assert_eq!(desk.view.status(), ABOUT_NOW);
}

/// Nobody has read the question when a key is pressed before it is there.
#[test]
fn what_is_pressed_before_the_question_is_there_is_let_go() {
    let mut desk = Desk::on_nodes(&[NOW]);
    press(&mut desk.view, "space d y");
    click(&mut desk.view);
    press(&mut desk.view, "y x");

    desk.let_the_reply_come();

    assert_eq!(desk.view.status(), ABOUT_NOW);
    assert_eq!(desk.text(), TEXT_OF_NOW);
    desk.press("y");
    assert_eq!(desk.view.blocks().len(), 0);
}

/// The list of keys says what can be pressed, if it is open.
#[test]
fn the_list_of_keys_has_the_answer() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("space ? space d");
    let lines = desk.view.frame().keys.unwrap();
    let keys: Vec<&str> = lines.iter().map(|line| line.keys.as_str()).collect();
    assert_eq!(keys, ["y", "wheel"]);
}

#[test]
fn a_count_is_for_no_other_key_and_deletes_no_more() {
    let mut desk = Desk::on_the_file(TWO);

    desk.press("3 space d");

    assert_eq!(desk.view.context("count"), Some("none"));
    assert_eq!(
        desk.view.status(),
        "delete fn a from fixed_clock.rs, lines 1-3? y/n"
    );
    desk.press("y");
    assert_eq!(desk.text(), ONLY_B);
}

// --- Where there is nothing to ask -----------------------------------------------------------------

#[test]
fn where_there_is_no_definition_that_is_said() {
    let mut desk = Desk::on_version_a();
    press(&mut desk.view, "space d y w");
    desk.let_the_reply_come();

    assert_eq!(desk.view.status(), "no definition here");
    assert!(!is_asking(&desk.view));
    // The keys were pressed for the question.
    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_eq!(head(&desk.view), 0);
}

/// It cannot be deleted, so the person is not asked. The `y` that comes then is no answer.
#[test]
fn a_definition_that_shares_a_line_is_not_asked_about() {
    let text = "mod a { fn b() {} }\n";
    let mut desk = Desk::on_the_file(text);
    desk.press("f b space d");
    assert!(!is_asking(&desk.view));
    assert_eq!(
        desk.view.status(),
        "the definition shares a line with other code, so it cannot be deleted"
    );
    desk.press("y escape");
    assert_eq!(desk.text(), text);
}

#[test]
fn in_a_file_that_does_not_parse_no_definition_is_found() {
    let mut desk = Desk::on_version_a();
    desk.press("G k k i ( escape space d");

    assert_eq!(
        desk.view.status(),
        "the file does not parse, so no definition is found"
    );
    assert!(!is_asking(&desk.view));
}

#[test]
fn a_file_that_is_still_being_read_is_asked_about_three_times() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), two()]);
    press(&mut view, "space d");
    for _ in 0..3 {
        assert_eq!(
            view.next_request(),
            Some(definition_at(&block(1, "one\n"), 0))
        );
        view.take(refused("not_read_yet"));
    }

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "the file is still being read");
    assert!(!is_asking(&view));

    // Each `space d` has three of its own, and the second look may find it.
    press(&mut view, "space d");
    assert!(view.next_request().is_some());
    view.take(refused("not_read_yet"));
    assert!(view.next_request().is_some());
    view.take(found(one()));
    assert!(is_asking(&view));
}

/// Another author typed above the cursor meanwhile: the next look is for the text as it is now.
#[test]
fn it_is_asked_again_with_the_text_as_it_is_then() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "l space d");
    assert!(view.next_request().is_some());

    view.take(pushed(change(1, 0, "// \n")));
    view.take(refused("not_read_yet"));

    let now = block_after(1, "// \none\n");
    assert_eq!(view.next_request(), Some(definition_at(&now, 5)));
}

#[test]
fn any_other_refusal_has_the_document_read_and_is_said_in_the_end() {
    let one = || block(1, "one\n");
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![one(), two()]);
    press(&mut view, "space d");
    // The core knew of the text of another moment each time.
    for _ in 0..2 {
        assert_eq!(view.next_request(), Some(definition_at(&one(), 0)));
        view.take(refused("text_changed"));
        assert_eq!(view.next_request(), Some(text_of_main()));
        view.take(document_at(1, vec![one(), two()]));
    }
    assert_eq!(view.next_request(), Some(definition_at(&one(), 0)));
    view.take(refused("text_changed"));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "no.");
    assert!(!is_asking(&view));
}

/// The block went and nothing told of it before the core refused. The next definition is not asked about in its place.
#[test]
fn a_block_that_went_meanwhile_has_no_other_definition_asked_about() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), two()]);
    press(&mut view, "space d");
    assert!(view.next_request().is_some());
    view.take(refused("no_such_block"));
    assert_eq!(view.next_request(), Some(text_of_main()));

    view.take(document_at(1, vec![two()]));

    assert_eq!(view.next_request(), None);
    assert_eq!(
        view.status(),
        "this block was taken out, so nothing in it can be changed"
    );
    assert!(!is_asking(&view));
}

/// In an empty document, and where the only block never had a text here.
#[test]
fn space_d_where_there_is_no_cursor_says_it_cannot_run() {
    for blocks in [Vec::new(), vec![lost_block(1)]] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);

        press(&mut view, "space d");

        assert_eq!(view.status(), "delete_definition cannot run now");
        assert_eq!(view.next_request(), None);
    }
}

/// Its last text is shown still, and nothing is known of the file.
#[test]
fn space_d_on_a_lost_block_says_what_an_edit_there_says() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    view.take(support::by_hand::lost(1, 1));
    press(&mut view, "x");
    let of_an_edit = view.status().to_string();
    assert!(of_an_edit.contains("src/a.rs"), "{of_an_edit}");
    press(&mut view, "l");

    press(&mut view, "space d");

    assert_eq!(view.status(), of_an_edit);
    assert_eq!(view.next_request(), None);
}

// --- While the question is open --------------------------------------------------------------------

/// The core judges the answer by the definition as it is then.
#[test]
fn what_others_do_leaves_the_question_open() {
    let mut view = view_that_asks_about(one());
    let asked = view.status().to_string();

    view.take(pushed(change(1, 4, "// more\n")));
    assert_eq!(view.status(), asked);
    // Two lists are missing before this one, so the document is read again.
    view.take(list_changed(3, &[1, 2], Vec::new()));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(
        3,
        vec![block_after(1, "one\n// more\n"), two()],
    ));
    assert_eq!(view.status(), asked);
    view.take(list_changed(4, &[1], Vec::new()));

    assert_eq!(view.status(), asked);
    press(&mut view, "y");
    assert_eq!(view.next_request(), Some(request_to_delete_one()));
}

#[test]
fn the_question_goes_with_the_connection() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("space d");

    desk.lose_the_connection();
    assert!(!is_asking(&desk.view));
    assert_eq!(
        desk.view.status(),
        "the core is not answering; trying again"
    );
    press(&mut desk.view, "y escape");
    desk.connect_again();
    press(&mut desk.view, "y escape");

    assert!(desk.view.settled());
    assert_eq!(desk.text(), TEXT_OF_NOW);
}

/// The answer to `y` never came, so nobody here can say whether the function is there.
#[test]
fn a_deletion_in_flight_at_the_close_is_in_doubt() {
    let mut view = view_that_asks_about(one());
    press(&mut view, "y");
    assert!(view.next_request().is_some());

    view.take(Input::LinkClosed);

    let status = view.status();
    assert!(
        status.ends_with("Look at the last thing you typed"),
        "{status}"
    );
}

// --- Deleting --------------------------------------------------------------------------------------

#[test]
fn y_deletes_the_definition_and_its_block_goes() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    desk.clipboard = Clipboard::holding("copied before");
    desk.press("G");
    let at = desk.view.blocks()[0].number;

    desk.press("space d y");

    assert_eq!(numbers(&desk.view), [at]);
    assert_eq!(first_head(&desk.view).0, at);
    assert_eq!(desk.view.status(), "main  1 block");
    assert_eq!(desk.clipboard.text.as_deref(), Some("copied before"));
    assert_eq!(saved(&mut desk), VERSION_A.replace(TEXT_OF_NOW, ""));
}

#[test]
fn undo_and_redo_go_over_it_as_one_step() {
    let mut desk = Desk::on_nodes(&[AT, NOW]);
    // The first block begins with the doc comment of `at`.
    desk.press("x G space d y");
    let without = desk.view.blocks()[0].text.clone();
    let after_the_x = VERSION_A.replace("    /// A clock that", "    // A clock that");

    desk.press("u");
    desk.take_pushes_until_blocks(2);
    assert_eq!(desk.view.blocks()[1].text, TEXT_OF_NOW);
    let now = desk.view.blocks()[1].number;
    assert_eq!(first_head(&desk.view), (now, THE_LEFT_EDGE));
    assert_eq!(saved(&mut desk), after_the_x);

    desk.press("ctrl-r");
    desk.take_pushes_until_blocks(1);
    assert_eq!(desk.view.blocks()[0].text, without);
    assert_eq!(saved(&mut desk), after_the_x.replace(TEXT_OF_NOW, ""));

    desk.press("u");
    desk.take_pushes_until_blocks(2);
    assert_eq!(saved(&mut desk), after_the_x);

    desk.press("ctrl-r");
    desk.take_pushes_until_blocks(1);
    desk.press("2 u");
    desk.take_pushes_until_blocks(2);
    assert_eq!(saved(&mut desk), VERSION_A);
}

/// The comment above `now` was typed in the block of `later`, and goes and comes back with `now`. The cursor is at the
/// top of what came back, and that is so as well where the block of `now` has the comment.
#[test]
fn an_undo_goes_to_the_top_of_what_came_back_whichever_block_has_it() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("O f n space l a t e r ( ) space { } escape");
    desk.core.wait_until_all_is_told_of(A_PATH);
    desk.take_pushes_until_blocks(2);
    desk.press("o / / space a escape");
    desk.core.wait_until_all_is_told_of(A_PATH);

    desk.press("space d y u");

    let later = "    fn later() {}\n";
    assert_eq!(desk.view.blocks()[0].text, format!("{later}    // a\n"));
    let its_block = desk.view.blocks()[0].number;
    assert_eq!(
        first_head(&desk.view),
        (its_block, later.len() + THE_LEFT_EDGE)
    );
}

/// In a block of the whole file: on the line that comes in the place of the first that went, or on the last.
#[test]
fn in_a_larger_block_the_cursor_stays_where_the_definition_was() {
    for (keys, left, at) in [
        ("j l l", ONLY_B, 0),
        ("4 j j l l", ONLY_A, ONLY_A.len() - 2),
    ] {
        let mut desk = Desk::on_the_file(TWO);
        desk.press(keys);

        desk.press("space d y");

        assert_eq!(desk.text(), left);
        assert_eq!(anchor_and_head(&desk.view), (at, at), "{keys}");
        desk.press("u");
        assert_eq!(desk.text(), TWO, "{keys}");
    }
}

/// The nearest line of the same file comes before a block that is nearer in the list.
#[test]
fn the_cursor_goes_to_the_nearest_line_of_the_file() {
    let mut view = view_that_deletes_the_middle_one("");
    view.take(answered(the_middle_one_is_deleted()));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(
        1,
        vec![other(1), of_the_file(3, 9, "nine\n", 1)],
    ));

    assert_eq!(first_head(&view), (3, 0));
    assert_eq!(view.status(), "main  2 blocks");
}

#[test]
fn with_no_line_of_the_file_it_goes_to_the_block_that_took_the_place() {
    let mut view = view_that_deletes_the_middle_one("i x");
    view.take(answered(the_middle_one_is_deleted()));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![other(1), other(4)]));

    // What was typed behind the `y` goes there too.
    let Some(edits) = view.next_request().and_then(edits_in) else {
        panic!("no edit is asked for");
    };
    assert_eq!((edits[0].block, edits[0].range), (4, (0, 0)));
}

/// The core tells of the list in its own time: before the answer or after it, the cursor goes to one place.
#[test]
fn the_cursor_goes_there_whatever_comes_first() {
    for the_list_comes in ["before the answer", "before the reading", "after it"] {
        let mut view = view_that_deletes_the_middle_one("i x");
        let list = || list_changed(1, &[1, 3], Vec::new());
        if the_list_comes == "before the answer" {
            view.take(list());
        }
        view.take(answered(the_middle_one_is_deleted()));
        assert_eq!(view.next_request(), Some(text_of_main()));
        if the_list_comes == "before the reading" {
            view.take(list());
        }
        view.take(document_at(
            1,
            vec![other(1), of_the_file(3, 9, "nine\n", 1)],
        ));
        if the_list_comes == "after it" {
            view.take(list());
        }

        let Some(edits) = view.next_request().and_then(edits_in) else {
            panic!("no edit is asked for: {the_list_comes}");
        };
        assert_eq!(edits[0].block, 3, "{the_list_comes}");
        assert_eq!(edits[0].range, (0, 0), "{the_list_comes}");
    }
}

/// So does a redo that makes a deletion again, from wherever the cursor was. What is typed behind it goes there too.
#[test]
fn a_redo_of_it_takes_the_cursor_there_whatever_comes_first() {
    for the_list_comes_first in [true, false] {
        let blocks = vec![
            other(1),
            of_the_file(2, 5, "five\n", 0),
            of_the_file(3, 10, "nine\n", 0),
        ];
        let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
        press(&mut view, "ctrl-r i x");
        assert!(view.next_request().is_some());
        let Answer::DefinitionDeleted { changes, .. } = the_middle_one_is_deleted() else {
            panic!("no deletion");
        };
        let below = of_the_file(3, 9, "nine\n", 1);
        let made_again = Answer::Redone {
            group: 1,
            changes,
            shown: Vec::new(),
            stayed_away: Vec::new(),
            went: Vec::new(),
        };

        if the_list_comes_first {
            view.take(list_changed(1, &[1, 3], vec![below]));
            view.take(answered(made_again));
        } else {
            view.take(answered(made_again));
            assert_eq!(view.next_request(), Some(text_of_main()));
            view.take(document_at(1, vec![other(1), below]));
        }

        let Some(edits) = view.next_request().and_then(edits_in) else {
            panic!("no edit is asked for: {the_list_comes_first}");
        };
        assert_eq!(edits[0].block, 3, "{the_list_comes_first}");
        assert_eq!(edits[0].range, (0, 0), "{the_list_comes_first}");
    }
}

#[test]
fn the_last_block_leaves_an_empty_document() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("space d y");

    assert_eq!(desk.view.blocks().len(), 0);
    assert!(desk.view.selections().is_empty());
    assert_eq!(desk.view.status(), "main  no blocks");

    desk.press("u");
    desk.take_pushes_until_blocks(1);
    assert_eq!(desk.text(), TEXT_OF_NOW);
    assert_eq!(head(&desk.view), THE_LEFT_EDGE);
}

/// `self.time` is all that the block shows. The question named the function, and all of it goes.
#[test]
fn a_definition_larger_than_its_block_goes_whole() {
    let mut desk = Desk::on_nodes(&["self.time"]);
    desk.press("space d");
    assert_eq!(desk.view.status(), ABOUT_NOW);

    desk.press("y");

    assert_eq!(desk.view.blocks().len(), 0);
    assert_eq!(saved(&mut desk), VERSION_A.replace(TEXT_OF_NOW, ""));
}

// --- Where nothing is deleted ----------------------------------------------------------------------

#[test]
fn a_definition_that_changed_meanwhile_is_not_deleted() {
    let mut desk = Desk::on_nodes(&[NOW]);
    desk.press("space d");
    let changed = "fn now(&self) -> SystemTime {\n        todo!()\n    }";
    desk.core.agent_replaces(A_PATH, NOW, changed);

    desk.press("y");

    assert_eq!(
        desk.view.status(),
        "the definition changed, nothing was deleted"
    );
    assert_eq!(desk.text(), format!("    {changed}\n"));
    // The person sees what it is now, and may ask again.
    desk.press("space d y");
    assert_eq!(desk.view.blocks().len(), 0);
}

/// The row named lines 35 to 37. A comment that an agent puts above them would go too, so nothing does.
#[test]
fn what_an_agent_put_above_it_meanwhile_is_not_deleted() {
    let mut desk = Desk::on_nodes(&[NOW, AT]);
    desk.press("space d");
    assert_eq!(desk.view.status(), ABOUT_NOW);
    let above = "fn now(&self) -> SystemTime {";
    desk.core
        .agent_puts_above(A_PATH, above, "/// From the agent.");

    desk.press("y");

    assert_eq!(
        desk.view.status(),
        "the definition changed, nothing was deleted"
    );
    desk.press("space d");
    assert_eq!(
        desk.view.status(),
        "delete fn now from fixed_clock.rs, lines 35-38? y/n"
    );
}

#[test]
fn what_a_refused_deletion_says() {
    for (reason, said) in [
        (
            "node_changed",
            "the definition changed, nothing was deleted",
        ),
        ("node_gone", "the definition changed, nothing was deleted"),
        // Something in the file changed. Nobody can say whether it was the definition.
        ("read_again", "the file changed, nothing was deleted"),
        ("shares_a_line", "no."),
    ] {
        let mut view = view_that_asks_about(one());
        press(&mut view, "y");
        assert_eq!(view.next_request(), Some(request_to_delete_one()));
        press(&mut view, "d d i x");

        view.take(refused(reason));

        assert_eq!(view.status(), said, "{reason}");
        // What was told of meanwhile was passed over.
        assert_eq!(view.next_request(), Some(text_of_main()), "{reason}");
        view.take(document_at(0, vec![block(1, "one\n"), two()]));
        // The keys were for the text that was to come in its place: they edit nothing.
        assert_eq!(view.next_request(), None, "{reason}");
        assert_eq!(view.status(), said, "{reason}");
        assert_eq!(view.context("mode"), Some("insert"), "{reason}");
        press(&mut view, "z");
        assert_eq!(edit_asked(&mut view), ((0, 0), "z".to_string()));
    }
}

// --- Beside typing, a selection and a repeat -------------------------------------------------------

/// Bound where a person types. The indent that `o` gave goes out before the question is asked, and what they type
/// after the answer is another undo.
#[test]
fn asked_while_typing_an_indent_goes_out_first_and_the_change_ends() {
    let mut view = view_of_blocks_with_mapping(WHILE_TYPING, vec![block(1, "  one\nend\n"), two()]);
    press(&mut view, "o");
    assert_eq!(edit_asked(&mut view), ((5, 5), "\n  ".to_string()));
    view.take(typed(vec![change(1, 5, "\n  ")]));

    press(&mut view, "ctrl-x");
    let (range, text, group) = edit_and_group_asked(&mut view);
    assert_eq!((range, text.as_str(), group), ((6, 8), "", Some(1)));
    view.take(typed(vec![replacing(2, (6, 8), "")]));
    let now = block_after(2, "  one\n\nend\n");
    assert_eq!(view.next_request(), Some(definition_at(&now, 6)));
    view.take(found(one()));
    press(&mut view, "y");
    assert_eq!(view.next_request(), Some(request_to_delete_one()));
    view.take(answered(Answer::DefinitionDeleted {
        group: 2,
        changes: vec![replacing(3, (0, 7), "")],
        lines: (1, 2),
    }));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(0, vec![block_after(3, "end\n"), two()]));

    assert_eq!(view.context("mode"), Some("insert"));
    press(&mut view, "b");
    let (range, text, group) = edit_and_group_asked(&mut view);
    assert_eq!((range, text.as_str(), group), ((0, 0), "b", None));
}

/// The `j` that begins `j k` closes the question as any key does. It is not typed, and begins nothing.
#[test]
fn a_j_that_begins_j_k_closes_the_question_and_is_not_typed() {
    let mut desk = Desk::with_mapping(WHILE_TYPING, VERSION_A).at(1033);
    desk.press("i ctrl-x");
    assert!(is_asking(&desk.view));
    assert!(!desk.view.takes_typed_text());

    desk.press("j");

    assert!(!is_asking(&desk.view));
    assert_eq!(desk.view.pending_keys(), "");
    assert_eq!(desk.text(), VERSION_A);
    assert_eq!(desk.view.context("mode"), Some("insert"));
    desk.press("a j k");
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_eq!(desk.text(), VERSION_A.replace("self.time", "self.atime"));
}

/// Typing is left with `j k`, and typed again right behind the `y`: no `j` is lost or typed.
#[test]
fn j_k_before_and_after_a_deletion() {
    let mut desk = Desk::with_mapping(WHILE_TYPING, VERSION_A).at(1033);
    desk.press("i x j k space d");
    assert_eq!(desk.view.status(), ABOUT_NOW);

    press(&mut desk.view, "y O j x j k");
    desk.let_the_reply_come();

    let without = VERSION_A.replace(TEXT_OF_NOW, "    jx\n");
    assert_eq!(desk.text(), without);
    assert_eq!(desk.view.context("mode"), Some("normal"));
}

#[test]
fn a_repeat_after_it_makes_the_change_before_it() {
    let mut desk = Desk::on_the_file(TWO);
    desk.press("j w x");
    let recorded = desk.view.recorded_change().cloned();
    assert!(recorded.is_some());

    desk.press("4 j space d y");
    assert_eq!(desk.view.recorded_change(), recorded.as_ref());
    desk.press("g g j w .");

    assert_eq!(desk.text(), ONLY_A.replace("one", "e"));
}

/// The definition is the one at the cursor, whatever else is selected. After it nothing is selected.
#[test]
fn with_a_selection_open_it_is_the_definition_at_the_cursor() {
    for begin in ["v", "V"] {
        let mut desk = Desk::on_the_file(TWO);
        desk.press("j");
        desk.press(begin);
        desk.press("4 j");
        let selected = anchor_and_head(&desk.view);
        assert_ne!(selected.0, selected.1);

        desk.press("space d");
        let about_b = "delete fn b from fixed_clock.rs, lines 5-7? y/n";
        assert_eq!(desk.view.status(), about_b, "{begin}");
        desk.press("n");
        assert_eq!(anchor_and_head(&desk.view), selected, "{begin}");
        assert_ne!(desk.view.context("mode"), Some("normal"), "{begin}");

        desk.press("space d y");
        assert_eq!(desk.text(), ONLY_A, "{begin}");
        let (anchor, head) = anchor_and_head(&desk.view);
        assert_eq!(anchor, head, "{begin}");
        assert_eq!(desk.view.context("mode"), Some("normal"), "{begin}");
    }
}

// --- By hand ---------------------------------------------------------------------------------------

/// A view of blocks 1 and 2, of a file each, whose cursor is at the start of block 1 and that asks about
/// `definition`.
fn view_that_asks_about(definition: WireDefinition) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), two()]);
    press(&mut view, "space d");
    assert!(view.next_request().is_some());
    view.take(found(definition));
    assert!(is_asking(&view));
    view
}

/// The function `one`, all of block 1.
fn one() -> WireDefinition {
    WireDefinition {
        file: "src/a.rs".to_string(),
        node: WireNode {
            position: 1,
            version: version(0),
            hash: version(0),
        },
        name: "one".to_string(),
        word: "fn".to_string(),
        lines: (1, 1),
        lines_hash: Some(version(7)),
    }
}

fn found(definition: WireDefinition) -> Input {
    answered(Answer::Definition {
        found: Some(definition),
    })
}

fn request_to_delete_one() -> Request {
    Request::DeleteDefinition {
        document: "main".to_string(),
        file: "src/a.rs".to_string(),
        node: one().node,
        lines_hash: version(7),
    }
}

fn definition_at(block: &WireBlock, byte: usize) -> Request {
    Request::DefinitionAt {
        document: "main".to_string(),
        block: block.number,
        version: block.version.clone(),
        last_change: block.last_change,
        finding: block.finding,
        byte,
    }
}

/// Block 2, all of `src/b.rs`.
fn two() -> WireBlock {
    other(2)
}

/// A block of a file of its own.
fn other(number: u64) -> WireBlock {
    WireBlock {
        file: format!("src/{number}.rs"),
        ..block(number, "text\n")
    }
}

/// A block of one line of `src/a.rs`, as it is after change `number_of_the_change`.
fn of_the_file(number: u64, line: usize, text: &str, number_of_the_change: u64) -> WireBlock {
    WireBlock {
        lines: (line, line),
        ..WireBlock {
            number,
            ..block_after(number_of_the_change, text)
        }
    }
}

/// A view that has just answered `y`, with `keys` pressed behind that. The cursor is in block 2, line 5 of
/// `src/a.rs`. Block 1 above is of another file, and block 3 below is line 10 of this one.
fn view_that_deletes_the_middle_one(keys: &str) -> View {
    let blocks = vec![
        other(1),
        of_the_file(2, 5, "five\n", 0),
        of_the_file(3, 10, "nine\n", 0),
    ];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);
    press(&mut view, "j space d");
    assert!(view.next_request().is_some());
    view.take(found(one()));
    press(&mut view, "y");
    assert_eq!(view.next_request(), Some(request_to_delete_one()));
    if !keys.is_empty() {
        press(&mut view, keys);
    }
    view
}

/// Line 5 went, and block 2 with it.
fn the_middle_one_is_deleted() -> Answer {
    let in_block = |block: u64, line: usize, edits: Vec<WireEdit>| WireBlockChange {
        block,
        edits,
        lines: (line, line),
        ..change(1, 0, "")
    };
    let all_of_it = WireEdit {
        range: (0, 5),
        text: String::new(),
    };
    Answer::DefinitionDeleted {
        group: 1,
        changes: vec![in_block(2, 5, vec![all_of_it]), in_block(3, 9, Vec::new())],
        lines: (5, 5),
    }
}

fn click(view: &mut View) {
    view.take(Input::Click(Pointer { row: 1, column: 0 }));
}
