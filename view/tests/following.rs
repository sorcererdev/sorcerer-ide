//! Following changes: the copy, the cursor and the window after a change that somebody else made.
//! Unless a test says otherwise the view shows version A of `fixed_clock.rs`, where line 36 is bytes
//! 1020 to 1037 and its `time` is 1033 to 1037.

mod support;

use sorcerer_ide::protocol::commands::send::send;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireEdit, WireMade,
    WireNode, WirePlace, WireRefusal,
};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::copy::{DocumentCopy, Left};
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::selections::following::{TextAtThePlace, byte_after};
use sorcerer_ide_view::view::View;
use support::recording_link::{RecordingLink, WAIT};
use support::{
    A_PATH, Desk, TestCore, VERSION_A, anchor_and_head, block, document, head, lost_block, press,
    run, typed_at, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const RESTS_ANYWHERE: &str = "name = \"test\"\nparent = \"vim\"\n[[layer]]\nrests = \"anywhere\"\n";

// --- What a test does ------------------------------------------------------------------------------

/// `at` of version A renamed to `at_time`, 5 bytes longer, by an agent.
fn agent_renames_at(core: &TestCore) {
    core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        "pub fn at_time(time: SystemTime) -> Self {\n        Self { time }\n    }",
    );
}

/// What the core answers another window that asks `request`.
fn asked_elsewhere(core: &TestCore, request: &Request) -> Answer {
    match send(&core.protocol, request).unwrap() {
        Reply::Ok(answer) => answer,
        Reply::Refused(refusal) => panic!("refused: {}", refusal.text),
    }
}

/// The first block of `main` as the core has it now.
fn block_now(core: &TestCore) -> WireBlock {
    match asked_elsewhere(core, &text_of_main()) {
        Answer::Document(document) => document.blocks[0].clone(),
        other => panic!("not a document: {other:?}"),
    }
}

/// `text` typed in another window, at the byte `at` of the first block.
fn typed_elsewhere(core: &TestCore, at: usize, text: &str) {
    asked_elsewhere(core, &typed_at(&block_now(core), at, text));
}

fn undone_elsewhere(core: &TestCore) {
    let document = "main".to_string();
    asked_elsewhere(core, &Request::Undo { document });
}

fn saved_elsewhere(core: &TestCore) {
    let file = Some(A_PATH.to_string());
    asked_elsewhere(core, &Request::SaveFile { file });
}

fn text_of_main() -> Request {
    Request::DocumentText {
        document: "main".to_string(),
    }
}

/// The block of the function `now` alone, at the bottom of `main`.
fn add_the_block_of_now(core: &TestCore) {
    let add = Request::AddBlock {
        document: "main".to_string(),
        file: A_PATH.to_string(),
        node: node_of_now(core),
        place: WirePlace::Bottom,
    };
    asked_elsewhere(core, &add);
}

fn node_of_now(core: &TestCore) -> WireNode {
    let functions = Request::Nodes {
        file: A_PATH.to_string(),
        kind: Some("function_item".to_string()),
        lines: Some((36, 36)),
    };
    match asked_elsewhere(core, &functions) {
        Answer::Nodes(lines) => lines[0].node.clone(),
        other => panic!("not nodes: {other:?}"),
    }
}

/// Change `number` of the file of `block`, given by hand: `text` in place of the bytes `range`. The
/// version of a text is its change's number, 32 digits long, as [`block`] has 0 for its own.
fn change(number: u64, range: (usize, usize), text: &str) -> WireBlockChange {
    WireBlockChange {
        block: 1,
        number,
        old: version(number - 1),
        new: version(number),
        author: "person".to_string(),
        edits: vec![WireEdit {
            range,
            text: text.to_string(),
        }],
        lines: (1, 1),
    }
}

fn version(number: u64) -> String {
    format!("{number:032}")
}

fn pushed(change: WireBlockChange) -> Input {
    Input::FromCore(Message::Push(Push::BlockChanged {
        document: "main".to_string(),
        change,
    }))
}

fn saved(version: String) -> Input {
    Input::FromCore(Message::Push(Push::FileSaved {
        document: "main".to_string(),
        file: "src/a.rs".to_string(),
        version,
        author: "person".to_string(),
    }))
}

fn behind(number: u64) -> WireBlock {
    WireBlock {
        state: "behind".to_string(),
        text: String::new(),
        ..block(number, "one\n")
    }
}

/// The first row of the window: the number of the line it shows, or `None` for a header.
fn top_line(view: &View) -> Option<usize> {
    match view.frame().rows[0] {
        Row::Header { .. } => None,
        Row::Line { line, .. } => Some(line),
    }
}

// --- A byte through edits --------------------------------------------------------------------------

#[test]
fn a_byte_goes_through_an_edit() {
    let after = |byte, edit: &WireEdit, at_it| byte_after(byte, std::slice::from_ref(edit), at_it);
    let replaced = WireEdit {
        range: (10, 14),
        text: "xy".to_string(),
    };
    for (byte, goes_after, goes_before) in [
        (9, 9, 9),
        (10, 10, 12),
        (12, 10, 12),
        (14, 12, 12),
        (20, 18, 18),
    ] {
        assert_eq!(
            after(byte, &replaced, TextAtThePlace::GoesAfterIt),
            goes_after,
            "{byte}"
        );
        assert_eq!(
            after(byte, &replaced, TextAtThePlace::GoesBeforeIt),
            goes_before,
            "{byte}"
        );
    }

    let inserted = WireEdit {
        range: (10, 10),
        text: "ab".to_string(),
    };
    assert_eq!(after(10, &inserted, TextAtThePlace::GoesAfterIt), 10);
    assert_eq!(after(10, &inserted, TextAtThePlace::GoesBeforeIt), 12);
}

#[test]
fn each_edit_is_measured_in_what_the_one_before_left() {
    let edits = [
        WireEdit {
            range: (0, 0),
            text: "abc".to_string(),
        },
        WireEdit {
            range: (4, 6),
            text: String::new(),
        },
    ];

    // 5 is 8 after the first edit, and 6 after the second.
    assert_eq!(byte_after(5, &edits, TextAtThePlace::GoesAfterIt), 6);
    // 2 is 5 after the first edit, which is inside what the second removes.
    assert_eq!(byte_after(2, &edits, TextAtThePlace::GoesAfterIt), 4);
}

// --- The cursor ------------------------------------------------------------------------------------

#[test]
fn an_agents_edit_above_moves_the_head() {
    let mut desk = Desk::on_version_a().at(1033);

    agent_renames_at(&desk.core);
    desk.take_pushes_up_to(1);

    assert_eq!(anchor_and_head(&desk.view), (1038, 1038));
    assert_eq!(&desk.text()[1038..1042], "time");
    assert_eq!(desk.text(), block_now(&desk.core).text);
}

#[test]
fn text_at_the_head_goes_after_it() {
    let mut desk = Desk::with_mapping(RESTS_ANYWHERE, VERSION_A).at(1037);

    typed_elsewhere(&desk.core, 1037, "(");
    desk.take_pushes_up_to(1);

    assert_eq!(head(&desk.view), 1037);
    assert_eq!(&desk.text()[1033..1038], "time(");
}

#[test]
fn a_selection_stays_on_its_text() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.press("v e");

    typed_elsewhere(&desk.core, 0, "// é\n");
    desk.take_pushes_up_to(1);

    // 6 bytes more above, as `é` has two.
    assert_eq!(anchor_and_head(&desk.view), (1039, 1042));
    assert_eq!(desk.view.context("mode"), Some("visual"));
}

#[test]
fn a_head_on_a_last_line_that_goes_is_on_the_line_before() {
    let mut view = view_of_blocks_with_mapping(RESTS_ANYWHERE, vec![block(1, "ab\ncd\n")]);
    run(&mut view, "move down");
    assert_eq!(head(&view), 3);

    view.take(pushed(change(1, (3, 6), "")));

    assert_eq!(view.blocks()[0].text, "ab\n");
    assert_eq!(anchor_and_head(&view), (2, 2));
}

#[test]
fn the_text_can_go_and_come_back() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "ab\n")]);

    view.take(pushed(change(1, (0, 3), "")));
    assert_eq!(anchor_and_head(&view), (0, 0));
    view.take(pushed(change(2, (0, 0), "cd\n")));

    assert_eq!(view.blocks()[0].text, "cd\n");
    assert_eq!(anchor_and_head(&view), (0, 0));
}

// --- The copy --------------------------------------------------------------------------------------

#[test]
fn a_change_had_already_is_skipped() {
    let mut desk = Desk::on_version_a();
    typed_elsewhere(&desk.core, 0, "// ");
    let push = desk.link.next_soon();

    desk.view.take(Input::FromCore(push.clone()));
    let once = desk.text();
    desk.view.take(Input::FromCore(push));

    assert_eq!(once, format!("// {VERSION_A}"));
    assert_eq!(desk.text(), once);
    assert_eq!(desk.view.next_request(), None);
}

#[test]
fn a_gap_is_closed_by_reading_again() {
    let mut desk = Desk::on_version_a();
    for text in ["1", "2", "3"] {
        typed_elsewhere(&desk.core, 0, text);
    }
    let [first, second, third] = [(); 3].map(|()| Input::FromCore(desk.link.next_soon()));

    desk.view.take(first);
    desk.view.take(third);
    assert_eq!(desk.text(), format!("1{VERSION_A}"));
    let asked = desk.view.next_request();
    assert_eq!(asked, Some(text_of_main()));
    assert_eq!(desk.view.next_request(), None, "once at a time");
    desk.link.ask(&text_of_main()).unwrap();
    desk.view.take(Input::FromCore(desk.link.next_soon()));

    let read = desk.view.blocks().to_vec();
    assert_eq!(read, [block_now(&desk.core)]);
    assert!(read[0].text.starts_with("321"));
    desk.view.take(second);
    assert_eq!(desk.view.blocks(), read);
    assert!(desk.view.settled());
}

#[test]
fn a_change_elsewhere_moves_the_version_on() {
    let core = TestCore::with_version_a();
    add_the_block_of_now(&core);
    let link = core.watching_main();
    let mut view = View::opening(None, Box::new(NoColours), default_mapping());
    settle(&mut view, &link, WAIT).unwrap();
    let before = view.blocks()[0].clone();

    agent_renames_at(&core);
    view.take(Input::FromCore(link.next_soon()));

    let after = view.blocks()[0].clone();
    assert_eq!(after.text, before.text);
    assert_ne!(after.version, before.version);
    assert_eq!((before.last_change, after.last_change), (0, 1));
    assert_eq!(after, block_now(&core));
}

#[test]
fn a_change_that_does_not_go_on_from_the_copy_leaves_it() {
    let copy = || {
        view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "é\n")])
            .blocks()
            .to_vec()
    };
    let another_version = WireBlockChange {
        old: version(7),
        ..change(1, (0, 0), "x")
    };
    let past_the_text = change(1, (0, 9), "x");
    let inside_a_character = change(1, (1, 2), "x");

    for unfit in [another_version, past_the_text, inside_a_character] {
        let (after, applied) = copy_of(copy()).after_changes(std::slice::from_ref(&unfit));

        assert_eq!(after.blocks(), copy(), "{unfit:?}");
        assert_eq!(applied.left, Left::ToReadAgain, "{unfit:?}");
        assert!(applied.changes.is_empty(), "{unfit:?}");
    }
}

#[test]
fn only_what_was_applied_is_told() {
    let copy = copy_of(vec![block(1, "a\n")]);

    let (copy, _) = copy.after_changes(&[change(1, (0, 0), "1")]);
    let (copy, applied) = copy.after_changes(&[change(1, (0, 0), "1"), change(2, (0, 0), "2")]);

    assert_eq!(copy.blocks()[0].text, "21a\n");
    assert_eq!(applied.changes, [change(2, (0, 0), "2")]);
    assert_eq!(applied.left, Left::Nothing);
}

/// Reading takes in a move of the disk without keeping it, and gives it the next number. The disk is
/// moved back then, and the core gives that number to another change.
#[test]
fn a_number_given_twice_is_read_again() {
    let core = Desk::on_version_a().core;
    agent_renames_at(&core);
    saved_elsewhere(&core);
    let saved_text = block_now(&core).text;
    core.disk.write(A_PATH, "// another branch\n");
    let link = core.watching_main();
    let mut view = view_settled_on(&link);
    assert_eq!(view.blocks()[0].text, "// another branch\n");
    assert_eq!(view.blocks()[0].last_change, 2);

    core.disk.write(A_PATH, &saved_text);
    core.agent_replaces(
        A_PATH,
        "fn now(&self) -> SystemTime {",
        "fn now(&self) -> SystemTime {\n        self.time // set\n    }",
    );
    take_pushes_up_to(2, &mut view, &link);
    assert!(!view.settled());
    settle(&mut view, &link, WAIT).unwrap();

    assert_eq!(view.blocks(), [block_now(&core)]);
    assert!(view.blocks()[0].text.contains("// set"));
    assert!(!view.wants_a_moment());
}

#[test]
fn the_edits_of_one_change_are_made_in_order() {
    let several = WireBlockChange {
        edits: vec![
            WireEdit {
                range: (0, 3),
                text: "1".to_string(),
            },
            WireEdit {
                range: (2, 5),
                text: "é2".to_string(),
            },
            WireEdit {
                range: (5, 5),
                text: "!".to_string(),
            },
        ],
        ..change(1, (0, 0), "")
    };

    let (copy, applied) = copy_of(vec![block(1, "one two\n")]).after_changes(&[several]);

    assert_eq!(copy.blocks()[0].text, "1 é2!\n");
    assert_eq!(applied.left, Left::Nothing);
}

#[test]
fn a_line_end_of_two_bytes_is_text_like_any_other() {
    let copy = copy_of(vec![block(1, "a\r\nb\r\n")]);

    let (copy, _) = copy.after_changes(&[change(1, (1, 3), "\r\nx\r\n"), change(2, (4, 6), "")]);

    assert_eq!(copy.blocks()[0].text, "a\r\nxb\r\n");
}

#[test]
fn each_block_of_a_file_follows_its_own_changes() {
    let below = WireBlock {
        lines: (2, 2),
        ..block(2, "two\n")
    };
    let copy = copy_of(vec![block(1, "one\n"), below]);
    let first = change(1, (0, 0), "x\n");
    let second = WireBlockChange {
        block: 2,
        edits: Vec::new(),
        lines: (3, 3),
        ..first.clone()
    };

    let (copy, applied) = copy.after_changes(&[first, second]);

    let blocks = copy.blocks();
    assert_eq!((&*blocks[0].text, &*blocks[1].text), ("x\none\n", "two\n"));
    assert_eq!(blocks[1].lines, (3, 3));
    assert!(blocks.iter().all(|block| block.last_change == 1));
    assert!(blocks.iter().all(|block| block.version == version(1)));
    assert_eq!(applied.changes.len(), 2);
}

#[test]
fn a_lost_block_and_one_that_is_not_there_change_nothing() {
    let blocks = vec![lost_block(1), block(2, "two\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());
    let elsewhere = WireBlockChange {
        block: 9,
        ..change(1, (0, 0), "x")
    };

    view.take(pushed(change(1, (0, 0), "x")));
    view.take(pushed(elsewhere));

    assert_eq!(view.blocks(), blocks);
    assert_eq!(view.next_request(), None);
}

fn lost(block: u64) -> Input {
    Input::FromCore(Message::Push(Push::BlockLost {
        document: "main".to_string(),
        block,
    }))
}

#[test]
fn a_lost_block_shows_its_header_and_no_lines() {
    let blocks = vec![block(1, "one\n"), block(2, "two\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks);

    view.take(lost(2));

    let headers: Vec<String> = view
        .frame()
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Header { text } => Some(text.clone()),
            Row::Line { .. } => None,
        })
        .collect();
    let lines = view.frame().rows.len() - headers.len();
    assert!(headers[1].ends_with("  lost"), "{headers:?}");
    assert_eq!(lines, 1);
    assert_eq!(view.blocks()[1].state, "lost");
    assert_eq!(view.blocks()[1].text, "");
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_block_lost_that_the_copy_does_not_have_changes_nothing() {
    let blocks = vec![block(1, "one\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks.clone());

    view.take(lost(9));

    assert_eq!(view.blocks(), blocks);
}

/// The only block is lost, with the cursor in it: no block shows text, so there is no cursor, and a key
/// pressed after it is no more than that key with no text.
#[test]
fn a_cursor_in_a_block_that_is_lost_goes_and_a_key_after_it_is_sound() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\ntwo\n")]);
    assert!(!view.selections().is_empty());

    view.take(lost(1));
    press(&mut view, "j");
    press(&mut view, "l");

    assert!(view.selections().is_empty());
    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.next_request(), None);
}

/// An operator that waits when its block is lost goes on waiting for no text: the next key ends it.
#[test]
fn an_operator_that_waits_is_sound_when_its_block_is_lost() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\ntwo\n")]);
    press(&mut view, "d");

    view.take(lost(1));
    press(&mut view, "w");
    press(&mut view, "escape");

    assert!(view.selections().is_empty());
    assert_eq!(view.next_request(), None);
}

/// A block lost while an edit made in it is in flight: the core refuses the edit, and the view shows
/// the block as lost, with no cursor.
#[test]
fn an_edit_in_flight_when_its_block_is_lost_is_refused_without_harm() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
    press(&mut view, "i");
    press(&mut view, "x");
    assert!(view.next_request().is_some());

    view.take(lost(1));
    view.take(Input::FromCore(Message::Reply(Reply::Refused(refusal()))));

    assert_eq!(view.blocks()[0].state, "lost");
    assert!(view.selections().is_empty());
}

// --- A block lost with the cursor in it, and another file shown ------------------------------------

/// Two blocks of two files, the cursor in the second at the start of the text, and the first one's
/// text as it was kept.
const FIRST_TEXT: &str = "one\n";

fn two_files_with_the_cursor_in_the_second() -> View {
    let second = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, FIRST_TEXT), second]);
    run(&mut view, "move down");
    assert_eq!(view.selections()[0].head().block, 2);
    view
}

/// What a letter meant for the lost file must never do to the other: nothing is sent, and its text and
/// the view's mode are those of a view that has gone back to the start.
fn assert_nothing_went_to_the_first_file(view: &mut View) {
    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, FIRST_TEXT);
    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.selections()[0].head().block, 1);
}

#[test]
fn typing_meant_for_a_lost_block_does_not_go_into_another_file() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "i");

    view.take(lost(2));
    press(&mut view, "q");

    assert_nothing_went_to_the_first_file(&mut view);
}

#[test]
fn an_operator_that_waits_does_not_act_on_another_file_when_its_block_is_lost() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "d");

    view.take(lost(2));
    press(&mut view, "w");

    assert_nothing_went_to_the_first_file(&mut view);
}

#[test]
fn a_selection_in_a_lost_block_is_not_deleted_in_another_file() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "v");

    view.take(lost(2));
    press(&mut view, "d");

    assert_eq!(view.selections()[0].head().block, 1);
    assert!(view.selections()[0].is_empty());
    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, FIRST_TEXT);
}

#[test]
fn keys_in_line_behind_an_edit_in_flight_do_not_run_when_its_block_is_lost() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "i");
    press(&mut view, "x");
    assert!(view.next_request().is_some(), "the edit is in flight");
    press(&mut view, "y");
    press(&mut view, "z");

    view.take(lost(2));
    view.take(Input::FromCore(Message::Reply(Reply::Refused(refusal()))));

    assert_nothing_went_to_the_first_file(&mut view);
}

#[test]
fn a_composition_open_in_a_lost_block_types_nothing_in_another_file() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "i");
    view.take(Input::Composing("´".to_string()));
    assert!(view.frame().composition.is_some());

    view.take(lost(2));
    assert!(view.frame().composition.is_none());
    view.take(Input::Composed("é".to_string()));

    assert_nothing_went_to_the_first_file(&mut view);
}

#[test]
fn a_begun_sequence_of_keys_ends_with_its_lost_block() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "g");

    view.take(lost(2));
    press(&mut view, "g");

    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, FIRST_TEXT);
}

/// The cursor is in the first block: typing there goes on, as the second block is lost.
#[test]
fn typing_in_another_block_goes_on_when_a_block_is_lost() {
    let second = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, FIRST_TEXT), second]);
    press(&mut view, "i");

    view.take(lost(2));
    press(&mut view, "q");

    assert!(
        matches!(view.next_request(), Some(Request::TypeInBlocks { .. })),
        "what is typed in the first block is sent"
    );
    assert_eq!(view.context("mode"), Some("insert"));
}

/// A click was made on the lost block while an edit was in flight: it runs once the edit is answered,
/// and finds no place, so the cursor stays on its text.
#[test]
fn a_click_in_line_on_a_lost_block_finds_no_place() {
    let second = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "two\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, FIRST_TEXT), second]);
    press(&mut view, "i");
    press(&mut view, "x");
    assert!(view.next_request().is_some(), "the edit is in flight");
    view.take(Input::Click(Pointer { row: 3, column: 0 }));

    view.take(lost(2));
    view.take(Input::FromCore(Message::Reply(Reply::Refused(refusal()))));

    assert_eq!(view.selections()[0].head().block, 1);
    assert_eq!(view.next_request(), None);
}

/// A reply to an edit made in the block before it was lost, and a change told of it after, bring no
/// text back.
#[test]
fn a_reply_and_a_change_after_the_loss_bring_no_text_back() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "i");
    press(&mut view, "x");
    assert!(view.next_request().is_some(), "the edit is in flight");
    let in_the_second = WireBlockChange {
        block: 2,
        ..change(1, (0, 0), "x")
    };

    view.take(lost(2));
    view.take(Input::FromCore(Message::Reply(Reply::Ok(Answer::Typed {
        group: 1,
        made: vec![WireMade {
            block: 2,
            number: 1,
        }],
        changes: vec![in_the_second.clone()],
    }))));
    view.take(pushed(WireBlockChange {
        number: 2,
        old: version(1),
        new: version(2),
        ..in_the_second
    }));
    view.take(Input::AMomentPassed);

    assert_eq!(view.blocks()[1].state, "lost");
    assert_eq!(view.blocks()[1].text, "");
    assert_eq!(view.next_request(), None);
}

// --- The row that runs when its block is lost -------------------------------------------------------

/// The core's reply to an edit made in the second block: change `number` puts `text` in place of `range`.
fn made_in_the_second(number: u64, range: (usize, usize), text: &str) -> Input {
    let made = WireMade { block: 2, number };
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Typed {
        group: 1,
        made: vec![made],
        changes: vec![WireBlockChange {
            block: 2,
            ..change(number, range, text)
        }],
    })))
}

/// The same in the first block.
fn made_in_the_first(number: u64, range: (usize, usize), text: &str) -> Input {
    let made = WireMade { block: 1, number };
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Typed {
        group: 1,
        made: vec![made],
        changes: vec![change(number, range, text)],
    })))
}

/// What a row that went on after its block was lost must not have done: nothing is sent, the first file
/// is as it was and the view is in the mode it starts in.
fn assert_the_row_did_not_go_on(view: &mut View) {
    assert_eq!(view.blocks()[1].state, "lost");
    assert_nothing_went_to_the_first_file(view);
}

#[test]
fn what_is_left_of_a_change_in_flight_does_not_type_in_another_file() {
    for keys in ["c w", "o"] {
        let mut view = two_files_with_the_cursor_in_the_second();
        press(&mut view, keys);
        assert!(view.next_request().is_some(), "the edit is in flight");

        view.take(lost(2));
        view.take(made_in_the_second(1, (0, 0), "\n"));
        press(&mut view, "q");

        assert_the_row_did_not_go_on(&mut view);
    }
}

#[test]
fn a_repeat_in_flight_when_its_block_is_lost_types_nothing_in_another_file() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "c w");
    view.next_request();
    view.take(made_in_the_second(1, (0, 3), ""));
    press(&mut view, "n");
    view.next_request();
    view.take(made_in_the_second(2, (0, 0), "n"));
    press(&mut view, "escape");
    assert_eq!(view.next_request(), None);
    press(&mut view, ".");
    assert!(view.next_request().is_some(), "the repeat is in flight");

    view.take(lost(2));
    view.take(made_in_the_second(3, (0, 1), ""));

    assert_the_row_did_not_go_on(&mut view);
}

#[test]
fn a_refused_edit_in_flight_when_its_block_is_lost_runs_nothing() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "c w");
    assert!(view.next_request().is_some(), "the edit is in flight");

    view.take(lost(2));
    view.take(Input::FromCore(Message::Reply(Reply::Refused(refusal()))));
    press(&mut view, "q");

    assert_the_row_did_not_go_on(&mut view);
}

#[test]
fn a_paste_waiting_for_the_clipboard_is_not_made_in_another_file() {
    for keys in ["\" + p", "v \" + p"] {
        let mut view = two_files_with_the_cursor_in_the_second();
        press(&mut view, keys);
        assert_eq!(view.next_effect(), Some(Effect::ReadClipboard));

        view.take(lost(2));
        view.take(Input::Clipboard(Some("CLIP".to_string())));

        assert_nothing_went_to_the_first_file(&mut view);
    }
}

/// The change that was open when its block was lost is closed: the next row is a change of its own, and
/// a repeat of it does only what it did.
#[test]
fn the_open_change_is_closed_when_its_block_is_lost() {
    let mut view = two_files_with_the_cursor_in_the_second();
    press(&mut view, "i q");
    view.next_request();
    view.take(made_in_the_second(1, (0, 0), "q"));
    view.take(lost(2));
    press(&mut view, "x");
    view.next_request();
    view.take(made_in_the_first(1, (0, 1), ""));

    press(&mut view, ".");

    let Some(Request::TypeInBlocks { edits, .. }) = view.next_request() else {
        panic!("the repeat sends an edit");
    };
    assert!(edits.iter().all(|edit| edit.text.is_empty()), "{edits:?}");
    view.take(made_in_the_first(2, (0, 1), ""));
    assert_eq!(view.next_request(), None);
}

fn copy_of(blocks: Vec<WireBlock>) -> DocumentCopy {
    let document = sorcerer_ide::protocol::messages::WireDocument {
        name: "main".to_string(),
        blocks,
    };
    DocumentCopy::of(document)
}

// --- The mark of what is not saved -----------------------------------------------------------------

#[test]
fn an_undo_back_to_the_saved_text_clears_the_mark() {
    let mut desk = Desk::on_version_a();

    typed_elsewhere(&desk.core, 1037, "(");
    desk.take_pushes_up_to(1);
    assert!(desk.view.blocks()[0].unsaved);
    undone_elsewhere(&desk.core);
    desk.take_pushes_up_to(2);

    assert_eq!(desk.text(), VERSION_A);
    assert!(!desk.view.blocks()[0].unsaved);
    assert_eq!(desk.view.next_request(), None);
}

#[test]
fn a_save_elsewhere_clears_the_mark() {
    let mut desk = Desk::on_version_a();
    typed_elsewhere(&desk.core, 0, "// ");
    saved_elsewhere(&desk.core);

    desk.take_pushes_up_to(1);
    assert!(desk.view.blocks()[0].unsaved);
    desk.take_pushes_up_to_save(1);
    assert!(!desk.view.blocks()[0].unsaved);

    // The saved text is the new one from now on, and version A is not.
    undone_elsewhere(&desk.core);
    desk.take_pushes_up_to(2);
    assert_eq!(desk.text(), VERSION_A);
    assert!(desk.view.blocks()[0].unsaved);
}

#[test]
fn an_undo_is_read_again_where_the_saved_text_is_not_known() {
    let first = Desk::on_version_a();
    typed_elsewhere(&first.core, 1037, "(");
    let link = first.core.watching_main();
    let mut view = view_settled_on(&link);
    assert!(view.blocks()[0].unsaved);

    undone_elsewhere(&first.core);
    take_pushes_up_to(2, &mut view, &link);
    assert_eq!(view.blocks()[0].text, VERSION_A);
    assert!(view.blocks()[0].unsaved, "it cannot be told yet");
    assert_eq!(view.next_request(), None);
    assert!(view.wants_a_moment());
    view.take(Input::AMomentPassed);
    settle(&mut view, &link, WAIT).unwrap();

    assert!(!view.blocks()[0].unsaved);
    assert!(!view.wants_a_moment());
}

fn view_settled_on(link: &RecordingLink) -> View {
    let mut view = View::opening(None, Box::new(NoColours), default_mapping());
    settle(&mut view, link, WAIT).unwrap();
    view
}

/// Gives `view` the pushes on `link`, up to the one that tells block 1 of change `number`.
fn take_pushes_up_to(number: u64, view: &mut View, link: &RecordingLink) {
    while !link.has_told_of_change(number, &[1]) {
        view.take(Input::FromCore(link.next_soon()));
    }
}

#[test]
fn a_change_from_the_disk_is_the_saved_text() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "a\n")]);
    let from_the_disk = WireBlockChange {
        author: "disk".to_string(),
        ..change(1, (0, 1), "b")
    };

    view.take(pushed(from_the_disk));
    assert_eq!(view.blocks()[0].text, "b\n");
    assert!(!view.blocks()[0].unsaved);

    view.take(pushed(change(2, (0, 1), "c")));
    assert!(view.blocks()[0].unsaved);
    let back = WireBlockChange {
        new: version(1),
        ..change(3, (0, 1), "b")
    };
    view.take(pushed(back));
    assert!(!view.blocks()[0].unsaved);

    assert_eq!(view.next_request(), None);
    assert!(!view.wants_a_moment());
}

/// `one two` with the cursor on `two`, already unsaved when the view read it.
fn unsaved_when_it_was_read() -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![unsaved_block()]);
    press(&mut view, "w");
    assert_eq!(head(&view), 4);
    view
}

fn unsaved_block() -> WireBlock {
    WireBlock {
        unsaved: true,
        ..block(1, "one two\n")
    }
}

#[test]
fn an_agents_changes_to_an_unsaved_file_ask_for_nothing() {
    let mut view = unsaved_when_it_was_read();

    for number in 1..=10 {
        view.take(pushed(WireBlockChange {
            author: "session 1".to_string(),
            ..change(number, (0, 0), "ab ")
        }));
        assert_eq!(view.next_request(), None);
        assert!(!view.wants_a_moment());
        assert_eq!(head(&view), 4 + 3 * number as usize, "the head is on `two`");
    }

    assert!(view.blocks()[0].unsaved);
}

#[test]
fn many_changes_by_a_person_to_an_unsaved_file_make_one_reading() {
    let mut view = unsaved_when_it_was_read();

    for number in 1..=10 {
        view.take(pushed(change(number, (0, 0), "ab ")));
        assert_eq!(view.next_request(), None);
        assert!(view.settled() && view.wants_a_moment());
        assert!(view.blocks()[0].unsaved);
    }
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), Some(text_of_main()));
    assert_eq!(view.next_request(), None);

    // It is unsaved still, and that is no reason to ask once more.
    view.take(document(vec![unsaved_block()]));
    assert!(view.settled() && !view.wants_a_moment());
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_save_told_of_after_a_newer_text_was_read_is_passed_over() {
    let read_since = WireBlock {
        version: version(2),
        last_change: 2,
        ..block(1, "b\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![read_since]);

    view.take(saved(version(1)));

    assert!(!view.blocks()[0].unsaved);
}

// --- What a push leaves alone ----------------------------------------------------------------------

#[test]
fn a_push_moves_no_window() {
    let mut desk = Desk::on_version_a().at(1033);
    desk.view.take(Input::Wheel { rows: -100 });
    assert_eq!(top_line(&desk.view), None);

    typed_elsewhere(&desk.core, 0, "// a\n");
    desk.take_pushes_up_to(1);
    assert_eq!(top_line(&desk.view), None);
    assert_eq!(desk.view.frame().cursor, None);

    desk.view.take(Input::Wheel { rows: 5 });
    typed_elsewhere(&desk.core, 0, "// b\n");
    desk.take_pushes_up_to(2);
    assert_eq!(top_line(&desk.view), Some(5));
    assert_eq!(desk.view.frame().cursor, None);
    assert!(desk.text().starts_with("// b\n// a\n"));
}

#[test]
fn a_head_in_the_window_stays_in_it() {
    // Line 36 is the last of the 20 rows.
    let mut desk = Desk::on_version_a().at(1033);
    assert_eq!(top_line(&desk.view), Some(17));

    typed_elsewhere(&desk.core, 0, "// a\n// b\n");
    desk.take_pushes_up_to(1);

    assert_eq!(top_line(&desk.view), Some(19));
    assert_eq!(desk.view.frame().cursor.map(|cursor| cursor.row), Some(19));
}

#[test]
fn a_head_on_the_first_line_does_not_call_the_header_back() {
    let mut desk = Desk::on_version_a();
    desk.view.take(Input::Wheel { rows: 1 });
    assert_eq!(top_line(&desk.view), Some(1));

    typed_elsewhere(&desk.core, 1037, "(");
    desk.take_pushes_up_to(1);

    assert_eq!(top_line(&desk.view), Some(1));

    assert!(desk.text().contains("time(\n"));
}

#[test]
fn a_push_leaves_what_waits() {
    let mut desk = Desk::on_version_a().at(0);

    desk.press("3 y");
    typed_elsewhere(&desk.core, 1037, "(");
    desk.take_pushes_up_to(1);
    assert!(desk.text().contains("time(\n"));
    desk.press("j");

    let copied = &desk.view.register().unwrap().text;
    assert_eq!(copied.lines().count(), 4);
}

#[test]
fn a_push_leaves_the_keys_so_far_and_the_notice() {
    let blocks = vec![block(1, "a\nb\n")];
    let mut view = view_of_blocks_with_mapping(BUILT_IN, blocks).with_notice("look".to_string());
    view.take(pushed(change(1, (0, 0), "x")));
    assert_eq!(view.status(), "look");

    press(&mut view, "j g");
    view.take(pushed(change(2, (0, 0), "y")));

    assert_eq!(view.keys_so_far(), "g");
    press(&mut view, "g");
    assert_eq!(head(&view), 0);
    assert_eq!(view.blocks()[0].text, "yxa\nb\n");
}

// --- Reading again ---------------------------------------------------------------------------------

#[test]
fn a_block_that_is_behind_is_read_again_after_a_moment() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![behind(1)]);
    assert!(view.settled());
    assert!(view.wants_a_moment());
    assert_eq!(view.next_request(), None);

    view.take(Input::AMomentPassed);
    assert!(!view.wants_a_moment(), "it asks already");
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), None, "one is in flight");

    view.take(document(vec![behind(1)]));
    assert!(view.settled());
    assert!(view.wants_a_moment(), "it is behind still");
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block(1, "one\n")]));

    assert!(!view.wants_a_moment());
    assert!(view.settled());
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_push_for_a_block_that_is_behind_has_it_read_again() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![behind(1)]);

    view.take(pushed(change(1, (0, 0), "x")));

    assert_eq!(view.blocks(), [behind(1)]);
    assert_eq!(view.next_request(), Some(text_of_main()));
}

#[test]
fn nothing_is_read_again_while_the_view_opens() {
    let show = Some("src/b.rs".to_string());
    let mut view = View::opening(show, Box::new(NoColours), default_mapping());
    view.take(document(vec![block(1, "a\n")]));
    let asked = view.next_request();
    assert!(matches!(asked, Some(Request::Nodes { .. })), "{asked:?}");

    view.take(pushed(change(2, (0, 0), "x")));
    assert_eq!(view.next_request(), None);
    view.take(Input::FromCore(Message::Reply(Reply::Refused(refusal()))));

    assert!(!view.settled());
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block(1, "xa\n")]));
    assert!(view.settled());
    assert_eq!(
        view.status(),
        "no.",
        "what the status says is not about this"
    );
}

fn refusal() -> WireRefusal {
    WireRefusal {
        reason: "no_such_file".to_string(),
        text: "no.".to_string(),
        now: None,
        files: Vec::new(),
    }
}

#[test]
fn what_is_read_again_keeps_the_head_at_the_nearest_place() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "abc\ndef\n")]);
    press(&mut view, "j $");
    assert_eq!(head(&view), 6);
    view.take(pushed(change(2, (0, 0), "x")));
    assert_eq!(view.next_request(), Some(text_of_main()));

    view.take(document(vec![block(1, "abc\nd\n")]));

    assert_eq!(anchor_and_head(&view), (4, 4));
}
