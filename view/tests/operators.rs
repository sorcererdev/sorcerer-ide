//! The operators that take text out: `delete` and `change`, at once or when a motion gives them their
//! text, and the steps that wait with one. Unless a test says otherwise the view shows version A of
//! `fixed_clock.rs`, where `self` of line 36 is bytes 1028 to 1032 and `time` 1033 to 1037.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireBlock, WireBlockEdit, WirePlace,
};
use sorcerer_ide_view::actions::action::OperatorName;
use sorcerer_ide_view::actions::edits::{OnItsLine, PlannedEdits};
use sorcerer_ide_view::actions::operators::{Taken, edits_of};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::register::RegisterKind::{self, Characters, Lines};
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::selections::selection::Covered;
use sorcerer_ide_view::selections::text::{DocumentText, LineStarts};
use sorcerer_ide_view::view::View;
use support::by_hand::{replacing, typed};
use support::recording_link::WAIT;
use support::{
    A_PATH, Desk, TestCore, anchor_and_head, block, head, lost_block, press, put_the_head_at, run,
    view_of_blocks_with_mapping, whole_file,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

// --- What a test does ------------------------------------------------------------------------------

fn version_of(desk: &Desk) -> String {
    desk.view.blocks()[0].version[..8].to_string()
}

fn line_36(desk: &Desk) -> String {
    desk.text().lines().nth(35).unwrap().to_string()
}

/// What waits, and the mode.
fn waiting_and_mode(view: &View) -> (&str, &str) {
    (
        view.context("waiting").unwrap(),
        view.context("mode").unwrap(),
    )
}

fn register(view: &View) -> Option<(&str, RegisterKind)> {
    let register = view.register()?;
    Some((register.text.as_str(), register.kind))
}

/// The edits of each request to type that the desk's core has seen.
fn edits_sent(desk: &Desk) -> Vec<Vec<WireBlockEdit>> {
    let seen = desk.link.requests_seen();
    seen.into_iter().filter_map(edits_in).collect()
}

fn edits_in(request: Request) -> Option<Vec<WireBlockEdit>> {
    match request {
        Request::TypeInBlocks { edits, .. } => Some(edits),
        _ => None,
    }
}

/// The edits that the view asks for now, each with its block, its bytes and its text.
fn edits_asked(view: &mut View) -> Vec<(u64, (usize, usize), String)> {
    let request = view.next_request().expect("the view asks nothing now");
    let edits = edits_in(request).expect("the view asks for no edit");
    edits
        .into_iter()
        .map(|edit| (edit.block, edit.range, edit.text))
        .collect()
}

/// A desk on `text` with the cursor at `byte`, after `keys`.
fn after(text: &str, byte: usize, keys: &str) -> Desk {
    let mut desk = Desk::on_text(text).at(byte);
    desk.press(keys);
    desk
}

fn view_of_blocks(blocks: Vec<WireBlock>) -> View {
    view_of_blocks_with_mapping(BUILT_IN, blocks)
}

// --- An operator that waits ------------------------------------------------------------------------

#[test]
fn the_example_of_the_design() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("c");
    assert_eq!(version_of(&desk), "5613ed51");
    assert_eq!(head(&desk.view), 1033);
    assert_eq!(waiting_and_mode(&desk.view), ("change", "normal"));

    desk.press("w");
    assert_eq!(line_36(&desk), "        self.");
    assert_eq!(head(&desk.view), 1033);
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "insert"));
    assert_eq!(register(&desk.view), Some(("time", Characters)));

    desk.press("n o w escape");
    assert_eq!(line_36(&desk), "        self.now");
    assert_eq!(head(&desk.view), 1035);
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));

    desk.press("u");
    assert_eq!(version_of(&desk), "5613ed51");
    assert_eq!(head(&desk.view), 1033);

    desk.press("ctrl-r");
    assert_eq!(line_36(&desk), "        self.now");
    assert_eq!(head(&desk.view), 1033);
}

#[test]
fn d_y_deletes_nothing() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("d y");

    assert!(edits_sent(&desk).is_empty());
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));
    assert_eq!(register(&desk.view), None);
}

/// Each of these is an operator and a key that is no motion, or a motion that goes nowhere.
#[test]
fn an_operator_that_is_given_up_drops_the_steps_that_wait_with_it() {
    for keys in [
        "c escape",
        "c z",
        "c y",
        "c d",
        "d c",
        "c x",
        "c u",
        "c i escape",
        "c j",
        "2 C",
        "c ctrl-d",
    ] {
        let mut desk = Desk::on_version_a().at(1044);
        desk.press("y l");

        desk.press(keys);

        assert!(edits_sent(&desk).is_empty(), "{keys}");
        assert_eq!(
            waiting_and_mode(&desk.view),
            ("nothing", "normal"),
            "{keys}"
        );
        assert_eq!(register(&desk.view), Some(("}", Characters)), "{keys}");
        assert_eq!(head(&desk.view), 1044, "{keys}");
    }
}

#[test]
fn c_f_x_with_no_x() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press("y l c f x");

    assert_eq!(version_of(&desk), "5613ed51");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));
    assert_eq!(register(&desk.view), Some(("t", Characters)));
    assert_eq!(head(&desk.view), 1033);
}

#[test]
fn an_empty_object_is_acted_on() {
    for keys in ["c i ( x", "d i ( i x"] {
        let mut desk = Desk::on_text("f()\n");
        desk.press(&format!("y l {keys}"));
        assert_eq!(desk.text(), "f(x)\n", "{keys}");
        assert_eq!(register(&desk.view), Some(("f", Characters)), "{keys}");
    }
}

/// The motion is found where the head is, so the steps that wait run. The register is left alone.
#[test]
fn a_motion_that_goes_over_nothing_is_acted_on() {
    for keys in ["c $ x", "C x", "c 0 x", "c h x", "c l x", "c w x"] {
        let mut desk = Desk::on_text("ab\n\n");
        desk.press(&format!("y l j {keys}"));
        assert_eq!(desk.text(), "ab\nx\n", "{keys}");
        assert_eq!(register(&desk.view), Some(("a", Characters)), "{keys}");
    }
}

#[test]
fn a_row_of_an_operator_and_its_motion() {
    for (keys, line, taken, head_after, mode) in [
        ("x", "        self.ime", "t", 1033, "normal"),
        ("3 x", "        self.e", "tim", 1033, "normal"),
        ("D", "        self.", "time", 1032, "normal"),
        ("C", "        self.", "time", 1033, "insert"),
    ] {
        let mut desk = Desk::on_version_a().at(1033);
        desk.press(keys);
        assert_eq!(line_36(&desk), line, "{keys}");
        assert_eq!(register(&desk.view), Some((taken, Characters)), "{keys}");
        assert_eq!(head(&desk.view), head_after, "{keys}");
        assert_eq!(waiting_and_mode(&desk.view), ("nothing", mode), "{keys}");
    }
}

/// What waited runs before what is left of the row that gave the motion.
#[test]
fn the_steps_that_wait_run_before_the_rest_of_the_motions_row() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nkeys.\"z\" = [\"operator delete\", \"insert_text 1\"]\nkeys.\"Z\" = [\"move right\", \"insert_text 2\"]\n"
    );
    let mut desk = Desk::with_mapping(&toml, "abc\n");

    desk.press("z Z");

    assert_eq!(desk.text(), "12bc\n");
    assert_eq!(edits_sent(&desk).len(), 3);
    desk.press("u");
    assert_eq!(desk.text(), "abc\n");
}

/// A step that waits may be an operator, which then waits in its turn with what is left.
#[test]
fn an_operator_that_waited_with_another_waits_in_its_turn() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nkeys.\"z\" = [\"operator copy\", \"operator change\", \"set mode insert\"]\n"
    );
    let mut desk = Desk::with_mapping(&toml, "one two three\n");

    desk.press("z w");
    assert_eq!(waiting_and_mode(&desk.view), ("change", "normal"));
    assert_eq!(register(&desk.view), Some(("one ", Characters)));

    desk.press("w");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "insert"));
    assert_eq!(desk.text(), " two three\n");
}

/// `at` gets a name 5 bytes longer above the cursor.
#[test]
fn an_agent_edits_above_while_an_operator_waits() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("d");
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
    desk.take_pushes_up_to(1);
    assert_eq!(waiting_and_mode(&desk.view), ("delete", "normal"));

    desk.press("w");

    assert_eq!(line_36(&desk), "        self.");
    assert_eq!(register(&desk.view), Some(("time", Characters)));
    assert!(desk.text().contains("pub fn at_time("));
}

/// The word is longer by the time the key comes, and all of it goes.
#[test]
fn an_operator_takes_the_text_there_is_when_the_motion_comes() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("d");
    desk.core.agent_replaces(
        A_PATH,
        "fn now(&self) -> SystemTime {",
        "fn now(&self) -> SystemTime {\n        self.times_ten\n    }",
    );
    desk.take_pushes_up_to(1);

    desk.press("i w");

    let register = register(&desk.view).unwrap().0;
    assert!(!register.is_empty() && !register.contains(char::is_whitespace));
    assert!(!desk.text().contains(register));
}

/// While the edit is in flight the text and the mode are as they were, and a key waits.
#[test]
fn the_steps_that_wait_run_after_the_reply() {
    let mut desk = Desk::on_version_a().at(1033);

    desk.press_with_the_reply_held("c w x");
    assert_eq!(version_of(&desk), "5613ed51");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));
    assert_eq!(register(&desk.view), Some(("time", Characters)));

    desk.let_the_reply_come();
    assert_eq!(line_36(&desk), "        self.x");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "insert"));
}

#[test]
fn a_refused_edit_drops_the_steps_that_wait() {
    let mut desk = Desk::on_version_a().at(1033);

    press(&mut desk.view, "c w");
    desk.refuse_what_is_asked("outside_the_block", "no.");

    assert_eq!(desk.view.status(), "no.");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));
    assert_eq!(anchor_and_head(&desk.view), (1033, 1033));
}

/// The gap in the reply has the document read, and the wheel turns meanwhile. What is typed after it
/// is still the change of `c w`.
#[test]
fn a_change_and_what_is_typed_after_it_are_one_undo_whatever_the_wheel_does() {
    let mut view = view_of_blocks(vec![block(1, "one two\n")]);
    press(&mut view, "c w");
    assert_eq!(edits_asked(&mut view), [(1, (0, 3), String::new())]);
    view.take(typed(vec![replacing(3, (0, 3), "")]));
    view.next_request();

    view.take(Input::Wheel { rows: 1 });
    view.take(support::document(vec![support::by_hand::block_after(
        3, " two\n",
    )]));
    press(&mut view, "x");

    assert!(matches!(
        view.next_request(),
        Some(Request::TypeInBlocks { group: Some(1), .. })
    ));
}

// --- What they take out ----------------------------------------------------------------------------

#[test]
fn whole_lines_with_their_line_ends() {
    for (text, byte, keys, left, taken, head_after) in [
        ("a\r\nb\r\nc", 3, "d d", "a\r\nc", "b\r\n", 3),
        ("a\r\nb\r\nc", 6, "d d", "a\r\nb", "c\r\n", 3),
        ("a\r\nb\r\nc", 3, "d j", "a", "b\r\nc\r\n", 0),
        ("a\nb\nc\n", 4, "d d", "a\nb\n", "c\n", 2),
        ("only", 1, "d d", "", "only\n", 0),
        ("a\r\n  b\r\nc", 5, "c c", "a\r\n  \r\nc", "  b\r\n", 5),
        ("a\r\n  b\r\nc", 5, "c j", "a\r\n  ", "  b\r\nc\r\n", 5),
        ("a\r\nb\r\nc", 0, "V j c", "\r\nc", "a\r\nb\r\n", 0),
        ("a\r\nb\r\nc", 0, "v $ d", "b\r\nc", "a\r\n", 0),
    ] {
        let desk = after(text, byte, keys);
        assert_eq!(desk.text(), left, "{keys} on {text:?}");
        let kind = if keys.starts_with('v') {
            Characters
        } else {
            Lines
        };
        assert_eq!(register(&desk.view), Some((taken, kind)), "{keys}");
        assert_eq!(head(&desk.view), head_after, "{keys} on {text:?}");
        assert!(desk.view.frame().cursor.is_some(), "{keys} on {text:?}");
    }
}

/// A last line that has no line end is copied with the one of the line above it in its own block, and
/// with `\n` where that block has none.
#[test]
fn a_copied_last_line_gets_the_line_end_of_its_block() {
    for (first, second, keys, taken) in [
        ("a\r\nb", "c\nd", "V G y", "a\r\nb\r\nc\nd\n"),
        ("a\nb", "c\r\nd", "V G y", "a\nb\nc\r\nd\r\n"),
        ("a\r\nb", "c\nd", "v G y", "a\r\nb\r\nc\nd"),
        ("a", "b\r\nc", "V G y", "a\nb\r\nc\r\n"),
        ("a\r\nb", "c", "V G y", "a\r\nb\r\nc\n"),
        ("a\r\nb", "c", "j y y", "b\r\n"),
    ] {
        let mut view = view_of_blocks(vec![block(1, first), block(2, second)]);
        press(&mut view, keys);

        let copied = register(&view).map(|(text, _)| text);
        assert_eq!(copied, Some(taken), "{keys} on {first:?} and {second:?}");
    }
}

#[test]
fn a_text_with_nothing_left_can_be_typed_in() {
    let desk = after("only", 0, "d d i x");
    assert_eq!(desk.text(), "x");
}

/// A last line that is emptied and has no line end would be no line here, and what is typed next would
/// go into the line above. So it gets the line end that the line above has.
#[test]
fn a_last_line_that_is_emptied_gets_a_line_end() {
    for keys in [
        "c c", "c l", "c w", "C", "V c", "v c", "d l", "x", "D", "v d",
    ] {
        for line_end in ["\n", "\r\n"] {
            let above = format!("a{line_end}");
            let desk = after(&format!("{above}b"), above.len(), keys);
            assert_eq!(desk.text(), format!("{above}{line_end}"), "{keys}");
            assert_eq!(head(&desk.view), above.len(), "{keys}");
        }
    }

    let typed = after("a\nb", 2, "c c X escape");
    assert_eq!((typed.text().as_str(), head(&typed.view)), ("a\nX\n", 2));
    let undone = after("a\nb", 2, "D u");
    assert_eq!((undone.text().as_str(), head(&undone.view)), ("a\nb", 2));
    assert_eq!(after("b", 0, "c c").text(), "");
}

/// The line end before the lines goes with them only where the line above has text. An empty line has
/// nothing but its line end.
#[test]
fn an_empty_line_above_the_last_lines_stays() {
    for (text, byte, keys, left, head_after) in [
        ("a\r\n\r\nb", 5, "d d", "a\r\n\r\n", 3),
        ("a\r\n\r\nb\r\nc", 5, "d j", "a\r\n\r\n", 3),
        ("a\n\nb\nc", 3, "d G", "a\n\n", 2),
        ("a\n\nb", 3, "V d", "a\n\n", 2),
        ("\nb", 1, "d d", "\n", 0),
        ("a\n\nb", 2, "d j", "a", 0),
    ] {
        let desk = after(text, byte, keys);
        assert_eq!(desk.text(), left, "{keys} on {text:?}");
        assert_eq!(head(&desk.view), head_after, "{keys} on {text:?}");
    }
}

/// There is nothing to take out of a line of blanks that is changed, but it is in the register, and the
/// cursor goes behind them.
#[test]
fn a_change_of_a_line_of_blanks_keeps_them() {
    let desk = after("    a\n    \nb\n", 7, "c c x");

    assert_eq!(desk.text(), "    a\n    x\nb\n");
    assert_eq!(register(&desk.view), Some(("    \n", Lines)));
    assert_eq!(edits_sent(&desk).len(), 1);
}

/// The cursor goes to its column on the line that takes the place of whole lines, but where a motion
/// by words went to the line's start, to that line's first character that is no blank.
#[test]
fn after_whole_lines_the_cursor_keeps_its_column() {
    for (text, byte, keys, head_after) in [
        ("one two\n    four\n", 5, "d d", 5),
        ("one two\n    four\n", 0, "d d", 0),
        ("one two\n    four\n", 5, "$ d d", 7),
        ("one two\n    four\n", 5, "V d", 5),
        ("one\n\n    four\n", 4, "d w", 8),
        ("one\n\n    four\n", 0, "d 2 i w", 4),
    ] {
        let desk = after(text, byte, keys);
        assert_eq!(head(&desk.view), head_after, "{keys} at {byte} of {text:?}");
    }
}

#[test]
fn what_is_taken_out_is_copied_before_the_request_is_sent() {
    for keys in ["d i w", "c i w", "v e d", "v e cmd-x"] {
        let mut desk = Desk::on_version_a().at(1033);

        press(&mut desk.view, keys);

        assert_eq!(register(&desk.view), Some(("time", Characters)));
        assert_eq!(
            desk.view.next_effect(),
            Some(Effect::ToClipboard("time".to_string())),
            "{keys}"
        );
        assert_eq!(desk.view.next_effect(), None, "{keys}");
        assert!(edits_sent(&desk).is_empty());
    }
}

#[test]
fn in_the_visual_modes_they_act_at_once() {
    for (keys, line, taken, kind, mode) in [
        ("v e d", "        self.", "time", Characters, "normal"),
        ("v e x", "        self.", "time", Characters, "normal"),
        ("v e c", "        self.", "time", Characters, "insert"),
        ("V d", "    }", "        self.time\n", Lines, "normal"),
        ("V x", "    }", "        self.time\n", Lines, "normal"),
        ("V c", "        ", "        self.time\n", Lines, "insert"),
    ] {
        let mut desk = Desk::on_version_a().at(1033);
        desk.press(keys);
        assert_eq!(line_36(&desk), line, "{keys}");
        assert_eq!(register(&desk.view), Some((taken, kind)), "{keys}");
        assert_eq!(waiting_and_mode(&desk.view), ("nothing", mode), "{keys}");
        assert_eq!(edits_sent(&desk).len(), 1, "{keys}");
        assert!(desk.view.selections()[0].is_empty(), "{keys}");
    }
}

/// An empty last line has no character and no line end to take, and a lost block shows no text.
#[test]
fn a_visual_mode_with_nothing_selected_is_left_by_them() {
    for (keys, mode) in [
        ("v d", "normal"),
        ("v x", "normal"),
        ("v c", "insert"),
        ("V d", "normal"),
        ("V x", "normal"),
        ("V c", "insert"),
    ] {
        let mut view = view_of_blocks(vec![lost_block(1)]);
        press(&mut view, keys);
        assert_eq!(waiting_and_mode(&view), ("nothing", mode), "{keys}");
        assert_eq!(view.next_request(), None, "{keys}");
    }
    let mut desk = after("", 0, "v d");
    assert_eq!(waiting_and_mode(&desk.view), ("nothing", "normal"));
    desk.press("v c x");
    assert_eq!(desk.text(), "x");
}

#[test]
fn a_selection_across_two_blocks() {
    let two_blocks = || vec![block(1, "one\ntwo"), block(2, "three\nfour\n")];
    for (keys, edits) in [
        ("j v j d", [(1, (4, 7), "\n"), (2, (0, 1), "")]),
        ("j V j d", [(1, (3, 7), ""), (2, (0, 6), "")]),
        ("j V j c", [(1, (4, 7), "\n"), (2, (0, 6), "")]),
    ] {
        let mut view = view_of_blocks(two_blocks());
        press(&mut view, keys);
        let asked = edits.map(|(block, range, text)| (block, range, text.to_string()));
        assert_eq!(edits_asked(&mut view), asked, "{keys}");
    }
}

/// The last line of a block goes with its line end where another block is below it, and what is typed
/// next goes on a line of its own all the same.
#[test]
fn a_change_of_the_last_line_of_a_block_that_is_not_the_last() {
    let mut view = view_of_blocks(vec![block(1, "one\ntwo\n"), block(2, "three\n")]);
    press(&mut view, "j v $ c");
    assert_eq!(edits_asked(&mut view), [(1, (4, 8), "\n".to_string())]);
}

/// Where the last line end of a block is deleted, none is put in its place: the text goes on in the
/// block below, and an empty line between them would be a line that nobody asked for.
#[test]
fn a_delete_at_the_end_of_a_block_leaves_no_line_that_was_not_there() {
    for (keys, edits) in [
        ("j v $ d", vec![(1, (2, 4))]),
        ("j v j d", vec![(1, (2, 4)), (2, (0, 1))]),
    ] {
        let mut view = view_of_blocks(vec![block(1, "a\nb\n"), block(2, "c\nd\n")]);
        press(&mut view, keys);
        let asked = edits
            .into_iter()
            .map(|(at, range)| (at, range, String::new()));
        assert_eq!(edits_asked(&mut view), asked.collect::<Vec<_>>(), "{keys}");
    }
    let mut view = view_of_blocks(vec![block(1, "a\r\nb\r\n"), block(2, "c\r\nd\r\n")]);
    press(&mut view, "j v $ d");
    assert_eq!(edits_asked(&mut view), [(1, (3, 6), String::new())]);
}

/// The same in a core, where the two blocks are the two tables of one file.
#[test]
fn a_delete_at_the_end_of_a_block_in_the_middle_of_a_file() {
    for (keys, left) in [
        ("j v $ d", "[a]\n[c]\nd = 1\n"),
        ("j v j d", "[a]\nc]\nd = 1\n"),
    ] {
        for line_end in ["\n", "\r\n"] {
            let with_line_ends = |text: &str| text.replace('\n', line_end);
            let mut desk = desk_on_two_tables(&with_line_ends("[a]\nb = 1\n[c]\nd = 1\n"));

            desk.press(keys);

            let blocks = desk.view.blocks().iter();
            let text: String = blocks.map(|block| block.text.as_str()).collect();
            assert_eq!(text, with_line_ends(left), "{keys}, {line_end:?}");
        }
    }
}

/// A desk on the two tables of a file that holds `text`, each a block of its own.
fn desk_on_two_tables(text: &str) -> Desk {
    let core = TestCore::with_version_a();
    core.disk.write("two.toml", text);
    let asked = |request| match send(&core.protocol, &request).unwrap() {
        Reply::Ok(answer) => answer,
        Reply::Refused(refusal) => panic!("refused: {}", refusal.text),
    };
    let tables = asked(Request::Nodes {
        file: "two.toml".to_string(),
        kind: Some("table".to_string()),
        lines: None,
    });
    let Answer::Nodes(tables) = tables else {
        panic!("not nodes: {tables:?}");
    };
    for table in tables {
        asked(Request::AddBlock {
            document: "main".to_string(),
            file: "two.toml".to_string(),
            node: Some(table.node),
            at: None,
            place: WirePlace::Bottom,
        });
    }
    let link = core.watching_main();
    let mapping = built_in("vim").unwrap();
    let mut view = View::opening(None, Box::new(NoColors), mapping);
    settle(&mut view, &link, WAIT).unwrap();
    view.take(Input::Resize { rows: 20 });
    Desk::of(view, link, core)
}

/// Of `abcdef` the first two of them touch, so their edits are made one.
#[test]
fn three_selections_are_one_request() {
    let blocks = [block(1, "abcdef\n")];
    let line_starts = LineStarts::of(&blocks[0].text);
    let text = DocumentText::of([whole_file(1, &blocks[0].text, &line_starts)].into_iter());

    let taken = [(0, 1), (1, 3), (4, 5)].map(|(start, end)| characters_taken(start, end));
    let planned = edits_of(OperatorName::Delete, &taken, &text, &blocks);

    let ranges: Vec<(usize, usize)> = planned.edits.iter().map(|edit| edit.range).collect();
    assert_eq!(ranges, [(0, 3), (4, 5)]);
    assert_eq!(planned.landings.len(), 3);

    let desk = after("abcdef\n", 0, "d 3 l");
    assert_eq!(edits_sent(&desk).len(), 1);
}

/// The characters from byte `start` of block 1 up to byte `end`.
fn characters_taken(start: usize, end: usize) -> Taken {
    let at = |byte| Position { block: 1, byte };
    Taken {
        covered: Covered {
            start: at(start),
            end: at(end),
            whole_lines: false,
        },
        cursor: at(start),
        once_lines_are_gone: OnItsLine::Stays,
    }
}

/// The last line goes with the line end before it where the line above has text, or would have it but
/// for the other lines that go.
#[test]
fn lines_of_several_selections() {
    for (text, lines, edits) in [
        ("a\n\nb", [(2, 3), (3, 4)], vec![((1, 4), "")]),
        (
            "a\nb\nc",
            [(0, 2), (4, 5)],
            vec![((0, 2), ""), ((3, 5), "")],
        ),
        (
            "a\nb\n\nc",
            [(2, 4), (5, 6)],
            vec![((2, 4), ""), ((5, 6), "")],
        ),
    ] {
        let planned = planned_deletes(text, &lines.map(|(start, end)| lines_taken(start, end)));
        assert_eq!(edits_planned(&planned), edits, "{text:?}");
    }
}

/// Characters and whole lines that go in one step. Each landing is its place in the text before the
/// edits, and how many bytes it then goes back, past the line end that the last line got.
#[test]
fn characters_and_lines_of_several_selections() {
    let characters = characters_taken;
    let lines = lines_taken;
    for (text, taken, edits, landings) in [
        // The line above the last is emptied, so its line end stays.
        (
            "a\nb\nc",
            [characters(2, 3), lines(4, 5)],
            vec![((2, 3), ""), ((4, 5), "")],
            [(2, 0), (4, 0)],
        ),
        // The last line is emptied, and stays: both heads are on it, or only its own.
        (
            "a\nb\nc",
            [lines(2, 4), characters(4, 5)],
            vec![((2, 5), "\n")],
            [(2, 1), (4, 1)],
        ),
        (
            "a\nb\nc\nd",
            [lines(2, 4), characters(6, 7)],
            vec![((2, 4), ""), ((6, 7), "\n")],
            [(2, 0), (6, 1)],
        ),
        // The text ends in a line end, which goes, and none is put in its place.
        (
            "a\nb\nc\n",
            [lines(2, 4), characters(4, 6)],
            vec![((2, 6), "")],
            [(2, 0), (4, 0)],
        ),
        // The characters are in the last line, which goes: none is left of it.
        (
            "a\nbcd",
            [lines(2, 5), characters(3, 4)],
            vec![((1, 5), "")],
            [(2, 0), (3, 0)],
        ),
        (
            "a\nbcd",
            [lines(2, 5), characters(4, 5)],
            vec![((1, 5), "")],
            [(2, 0), (4, 0)],
        ),
        (
            "a\nb",
            [characters(2, 3), lines(2, 3)],
            vec![((1, 3), "")],
            [(2, 0), (2, 0)],
        ),
    ] {
        let planned = planned_deletes(text, &taken);

        let heads: Vec<(usize, usize)> = planned
            .landings
            .iter()
            .map(|landing| (landing.at.byte, landing.back))
            .collect();
        assert_eq!(edits_planned(&planned), edits, "{text:?}, {taken:?}");
        assert_eq!(heads, landings, "{text:?}, {taken:?}");
    }
}

/// The whole lines from byte `start` of block 1 up to byte `end`.
fn lines_taken(start: usize, end: usize) -> Taken {
    let mut taken = characters_taken(start, end);
    taken.covered.whole_lines = true;
    taken
}

/// What `delete` of `taken` does to `text`, which is block 1.
fn planned_deletes(text: &str, taken: &[Taken]) -> PlannedEdits {
    let line_starts = LineStarts::of(text);
    let document = DocumentText::of([whole_file(1, text, &line_starts)].into_iter());
    edits_of(OperatorName::Delete, taken, &document, &[block(1, text)])
}

/// The bytes that each edit of `planned` replaces, and its text.
fn edits_planned(planned: &PlannedEdits) -> Vec<((usize, usize), &str)> {
    let edits = planned.edits.iter();
    edits.map(|edit| (edit.range, edit.text.as_str())).collect()
}

/// The wheel is not kept waiting, so what it asks of the core meanwhile is not done.
#[test]
fn a_wheel_that_deletes_does_nothing_while_a_row_waits() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"mode == visual\"\nwheel = \"operator delete\"\nkeys.\"z\" = \"insert_text z\"\n"
    );
    let mut desk = Desk::with_mapping(&toml, "abc\n");
    desk.press_with_the_reply_held("v l z");

    desk.view.take(Input::Wheel { rows: 1 });
    desk.let_the_reply_come();

    assert_eq!(desk.text(), "zc\n");
    assert_eq!(edits_sent(&desk).len(), 1);
}

#[test]
fn delete_and_change_with_nothing_covered_cannot_run() {
    let mut view = view_of_blocks(vec![block(1, "ab\n")]);
    put_the_head_at(&mut view, 1);
    for action in ["delete", "change"] {
        run(&mut view, action);
        assert_eq!(view.status(), format!("{action} cannot run now"));
        assert_eq!(view.next_request(), None);
    }
}

// --- The run the head is in ------------------------------------------------------------------------

/// On a word or on marks it is the last character of them, and with a count that of the last of so many
/// words. On blanks it is the last of them on the line, and on an empty line it stays.
#[test]
fn the_end_of_the_run() {
    for (text, byte, count, head_after) in [
        ("one two\n", 0, "", 2),
        ("one two\n", 2, "", 2),
        ("one two three\n", 1, "2 ", 6),
        ("a == b\n", 2, "", 3),
        ("one.two\n", 0, "2 ", 3),
        ("one   two\n", 3, "", 5),
        ("one  \ntwo\n", 3, "", 4),
        ("one\n\ntwo\n", 4, "", 4),
        ("one two\nthree\n", 4, "2 ", 12),
        ("one\n", 0, "9 ", 2),
    ] {
        let toml = format!("{BUILT_IN}[[layer]]\nkeys.\"z\" = \"move end_of_the_run\"\n");
        let mut desk = Desk::with_mapping(&toml, text).at(byte);
        desk.press(&format!("{count}z"));
        assert_eq!(
            head(&desk.view),
            head_after,
            "{count}z at {byte} of {text:?}"
        );
    }
}

/// From blanks and from an empty line the target goes to the next word, and an operator takes just what a
/// selection that goes there covers.
#[test]
fn the_end_of_the_run_or_the_next_word() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nselection = \"between\"\nkeys.\"z\" = \"move end_of_the_run_or_next_word_start\"\nkeys.\"q\" = [\"operator delete\", \"move end_of_the_run_or_next_word_start\"]\nkeys.\"s\" = [\"extend end_of_the_run_or_next_word_start\", \"delete\"]\n"
    );
    for (text, byte, count, gone_to, left) in [
        ("one   two three\n", 3, "", 6, "onetwo three\n"),
        ("one   two three\n", 3, "2 ", 10, "onethree\n"),
        ("one\n\ntwo\n", 4, "", 5, "one\ntwo\n"),
    ] {
        let after = |key: &str| {
            let mut desk = Desk::with_mapping(&toml, text).at(byte);
            desk.press(&format!("{count}{key}"));
            desk
        };
        assert_eq!(head(&after("z").view), gone_to, "{count}z on {text:?}");
        assert_eq!(after("q").text(), left, "{count}q on {text:?}");
        assert_eq!(after("s").text(), left, "{count}s on {text:?}");
    }
}
