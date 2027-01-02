//! The list of a document's blocks changes: a block is added, goes, is lost or is found again. The core tells
//! of each with the next number, and the view takes it with no reading. Unless a test says otherwise the
//! messages are made by hand, and the blocks are of `src/a.rs`.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WireBlock, WireBlockChange, WireMade,
};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::selections::position::Position;
use sorcerer_ide_view::view::View;
use support::asked::{edit_asked, edits_in};
use support::by_hand::{
    answered, block_after, change, list_changed, lost, pushed, refused, replacing, text_of_main,
    turned, typed, version,
};
use support::recording_link::WAIT;
use support::{
    A_PATH, Clipboard, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, anchor_and_head, block, document,
    document_at, head, press, put_the_head_at, run, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";

const FN_NOW: &str = "fn now(&self) -> SystemTime {";

/// A view of `blocks`, read when the list had the number `list`.
fn view_at(list: u64, blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    view.take(document_at(list, blocks));
    view
}

fn first() -> WireBlock {
    block(1, "one\n")
}

fn second() -> WireBlock {
    block(2, "two\n")
}

/// `block` as the core gives it when it has no text of it.
fn with_no_text(state: &str, block: WireBlock) -> WireBlock {
    WireBlock {
        state: state.to_string(),
        text: String::new(),
        ..block
    }
}

fn numbers(view: &View) -> Vec<u64> {
    view.blocks().iter().map(|block| block.number).collect()
}

/// The blocks of `main` as the core gives them to anybody who asks now.
fn blocks_of_the_core(desk: &Desk) -> Vec<WireBlock> {
    match answer(&desk.core.protocol, text_of_main()) {
        Reply::Ok(Answer::Document(document)) => document.blocks,
        other => panic!("not a document: {other:?}"),
    }
}

/// How often the desk's view has read the document.
fn readings(desk: &Desk) -> usize {
    let seen = desk.link.requests_seen();
    let is_a_reading = |request: &&Request| matches!(request, Request::DocumentText { .. });
    seen.iter().filter(is_a_reading).count()
}

// --- The number ------------------------------------------------------------------------------------

#[test]
fn a_list_that_comes_in_turn_is_taken_with_no_reading() {
    let mut view = view_at(0, vec![first()]);

    view.take(list_changed(1, &[2, 1], vec![second()]));

    assert_eq!(view.blocks(), [second(), first()]);
    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "main  2 blocks");
}

/// The lists and the losses are counted together.
#[test]
fn the_next_list_is_taken_after_it() {
    let mut view = view_at(4, vec![first()]);

    view.take(list_changed(5, &[2, 1], vec![second()]));
    view.take(lost(1, 6));
    view.take(list_changed(7, &[1, 2], Vec::new()));

    assert_eq!(numbers(&view), [1, 2]);
    assert_eq!(view.blocks()[0].state, "lost");
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_list_older_than_the_reading_is_passed_over() {
    let read = vec![second(), first()];
    let mut view = view_at(2, read.clone());

    view.take(list_changed(1, &[1], Vec::new()));
    view.take(list_changed(2, &[1, 2], vec![second()]));

    assert_eq!(view.blocks(), read);
    assert_eq!(view.next_request(), None);
}

/// The block was found again before the document was read, and the loss is told of after.
#[test]
fn a_loss_older_than_the_reading_is_passed_over() {
    let mut view = view_at(2, vec![first()]);

    view.take(lost(1, 1));

    assert_eq!(view.blocks(), [first()]);
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_list_two_ahead_has_the_document_read() {
    for ahead in [list_changed(2, &[2, 1], vec![second()]), lost(1, 2)] {
        let mut view = view_at(0, vec![first()]);

        view.take(ahead);

        assert_eq!(view.blocks(), [first()]);
        assert_eq!(view.next_request(), Some(text_of_main()));
        assert_eq!(view.next_request(), None, "once at a time");
        view.take(document_at(2, vec![second(), first()]));
        view.take(list_changed(3, &[1], Vec::new()));
        assert_eq!(view.blocks(), [first()]);
        assert_eq!(view.next_request(), None);
    }
}

/// The first number is 1. A core from before the numbers sends none, which reads as 0.
#[test]
fn a_list_with_no_number_has_the_document_read() {
    for unnumbered in [list_changed(0, &[2, 1], vec![second()]), lost(1, 0)] {
        let mut view = view_at(0, vec![first()]);

        view.take(unnumbered);

        assert_eq!(view.blocks(), [first()]);
        assert_eq!(view.next_request(), Some(text_of_main()));
    }
}

/// A core that was started again counts from 0, and its document is taken whole.
#[test]
fn a_reading_with_a_lower_number_is_taken() {
    let mut view = view_at(7, vec![first()]);

    view.take(document(vec![second()]));
    view.take(list_changed(1, &[2, 1], vec![first()]));

    assert_eq!(view.blocks(), [second(), first()]);
    assert_eq!(view.next_request(), None);
}

// --- The blocks ------------------------------------------------------------------------------------

#[test]
fn a_number_the_copy_cannot_fill_has_the_document_read() {
    let mut view = view_at(0, vec![first()]);

    view.take(list_changed(1, &[1, 3, 2], vec![second()]));

    assert_eq!(view.blocks(), [first()]);
    assert_eq!(view.status(), "main  1 block");
    assert_eq!(view.next_request(), Some(text_of_main()));
}

#[test]
fn a_block_that_went_is_no_longer_shown() {
    let mut view = view_at(0, vec![first(), second()]);
    run(&mut view, "move down");
    assert_eq!(view.selections()[0].head().block, 2);

    view.take(list_changed(1, &[1], Vec::new()));

    assert_eq!(view.blocks(), [first()]);
    assert_eq!(view.status(), "main  1 block");
    assert_eq!((view.selections()[0].head().block, head(&view)), (1, 0));
}

/// It was told before the reading that no longer has the block.
#[test]
fn a_change_to_a_block_that_went_is_passed_over() {
    let mut view = view_at(1, vec![second()]);

    view.take(pushed(change(1, 0, "x")));

    assert_eq!(view.blocks(), [second()]);
    assert_eq!(view.next_request(), None);
}

#[test]
fn the_last_block_can_go() {
    let mut view = view_at(0, vec![first()]);

    view.take(list_changed(1, &[], Vec::new()));

    assert!(view.blocks().is_empty());
    assert!(view.selections().is_empty());
    assert_eq!(view.status(), "main  no blocks");
}

/// The text of a block given in full takes the place of the one shown, and the next change goes on from it.
#[test]
fn a_block_given_again_has_its_new_text() {
    let mut view = view_at(0, vec![first(), second()]);
    let shorter = WireBlock {
        finding: 1,
        ..block_after(3, "o\n")
    };

    view.take(list_changed(1, &[1, 2], vec![shorter.clone()]));
    assert_eq!(view.blocks(), [shorter, second()]);
    view.take(pushed(WireBlockChange {
        finding: 1,
        ..change(4, 1, "h")
    }));

    assert_eq!(view.blocks()[0].text, "oh\n");
    assert_eq!(view.next_request(), None);
}

/// A change that was made before the file went is told of after a reading that has the block with no text.
/// Nothing is to be done: once the file is back the list has the block in full.
#[test]
fn a_block_given_again_with_no_text_keeps_its_own_until_the_list_has_another() {
    for state in ["lost", "unreadable"] {
        let mut view = view_at(0, vec![block_after(2, "one\n")]);

        view.take(list_changed(1, &[1], vec![with_no_text(state, first())]));
        let kept = WireBlock {
            state: state.to_string(),
            ..block_after(2, "one\n")
        };
        assert_eq!(view.blocks(), std::slice::from_ref(&kept));
        view.take(pushed(change(3, 0, "x")));
        assert_eq!(view.blocks(), [kept]);
        assert_eq!(view.next_request(), None, "{state}");

        view.take(list_changed(2, &[1], vec![block_after(4, "back\n")]));
        assert_eq!(view.blocks(), [block_after(4, "back\n")]);
        assert_eq!(view.next_request(), None, "{state}");
    }
}

/// The window has no text of it to keep, also once another list came.
#[test]
fn a_new_block_with_no_text_has_one_once_the_list_gives_it() {
    let mut view = view_at(0, vec![second()]);
    let never_had = with_no_text("lost", first());

    view.take(list_changed(1, &[1, 2], vec![never_had.clone()]));
    view.take(list_changed(2, &[2, 1], Vec::new()));
    assert_eq!(view.blocks(), [second(), never_had]);
    view.take(list_changed(3, &[2, 1], vec![first()]));
    view.take(pushed(change(1, 0, "x")));

    assert_eq!(view.blocks()[1].text, "xone\n");
    assert_eq!(view.next_request(), None);
}

// --- A block given in full that is older than the copy's -------------------------------------------

/// Block 1 given in full as it was at change 1, with a new label.
fn older_with_a_label(finding: u64) -> WireBlock {
    WireBlock {
        finding,
        ..labeled(block_after(1, "on\n"))
    }
}

fn labeled(block: WireBlock) -> WireBlock {
    WireBlock {
        kind: "function_item".to_string(),
        first_line: "fn one() {".to_string(),
        ..block
    }
}

#[test]
fn an_older_text_in_full_gives_its_label_only() {
    let mut view = view_at(0, vec![block_after(2, "one\n")]);

    view.take(list_changed(1, &[1], vec![older_with_a_label(0)]));

    assert_eq!(view.blocks(), [labeled(block_after(2, "one\n"))]);
    assert_eq!(view.next_request(), None);
}

/// The reply to a key had the text of the file that was back, before the loss was told of. Then the list
/// has the block as it was at change 1. The numbers do not say whether the text that was lost is the newer
/// one: it may be of a core before this one. So nothing is taken from them,
/// and the document is read.
#[test]
fn an_older_text_in_full_of_a_lost_block_has_the_document_read() {
    let mut view = view_at(0, vec![block_after(2, "one\n")]);
    view.take(lost(1, 1));

    view.take(list_changed(2, &[1], vec![older_with_a_label(0)]));

    assert_eq!(view.blocks()[0].state, "lost");
    assert_eq!(view.next_request(), Some(text_of_main()));
    let read = labeled(block_after(2, "one\n"));
    view.take(document_at(2, vec![read.clone()]));
    assert_eq!(view.blocks(), [read]);
    assert_eq!(view.next_request(), None);
}

/// The core was started again while the file was gone, and counts its changes from 0. The text that the
/// window kept is of the core before, at change 7, and is not the newer one.
#[test]
fn a_file_that_comes_back_on_another_core_shows_its_text_of_now() {
    let mut view = view_at(0, vec![block_after(7, "old\n")]);
    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    view.take(document(vec![with_no_text("lost", first())]));
    assert_eq!(view.blocks()[0].text, "old\n");

    view.take(list_changed(1, &[1], vec![block_after(1, "new\n")]));
    assert_eq!(view.blocks()[0].state, "lost");
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![block_after(1, "new\n")]));
    assert_eq!(view.blocks(), [block_after(1, "new\n")]);
    view.take(pushed(change(2, 0, "x")));

    assert_eq!(view.blocks()[0].text, "xnew\n");
    assert_eq!(view.next_request(), None);
}

/// A finding moved the edges of the block, and nobody here can say where they are in the newer text.
#[test]
fn an_older_text_after_another_finding_has_the_document_read() {
    let mut view = view_at(0, vec![block_after(2, "one\n")]);

    view.take(list_changed(1, &[1], vec![older_with_a_label(1)]));

    assert_eq!(view.blocks(), [block_after(2, "one\n")]);
    assert_eq!(view.next_request(), Some(text_of_main()));
}

// --- What else is known of a block -----------------------------------------------------------------

/// The version on the disk is known from the block given in full, so a person's change leaves no doubt.
#[test]
fn a_block_given_as_saved_says_which_version_is_on_the_disk() {
    let mut view = view_at(0, Vec::new());
    view.take(list_changed(1, &[1], vec![first()]));

    view.take(pushed(change(1, 0, "x")));

    assert!(view.blocks()[0].unsaved);
    assert!(!view.wants_a_moment());
}

#[test]
fn a_refusal_on_the_status_row_stays() {
    let mut view = view_at(0, vec![first()]);
    view.take(refused("no_such_file"));
    assert_eq!(view.status(), "no.");

    view.take(list_changed(1, &[2, 1], vec![second()]));

    assert_eq!(numbers(&view), [2, 1]);
    assert_eq!(view.status(), "no.");
}

/// `o` gave the new line two blanks, and nobody has typed after them. A block goes in above, and `escape`
/// still takes them out.
#[test]
fn an_indent_that_was_given_goes_out_after_the_list_changed() {
    let mut view = view_at(0, vec![block(1, "  one\nend\n")]);
    press(&mut view, "o");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, 5, "\n  ")]));
    assert_eq!(view.blocks()[0].text, "  one\n  \nend\n");

    view.take(list_changed(1, &[2, 1], vec![second()]));
    press(&mut view, "escape");

    assert_eq!(edit_asked(&mut view), ((6, 8), String::new()));
}

// --- On a core -------------------------------------------------------------------------------------

#[test]
fn a_block_added_from_another_link_is_shown_with_no_reading() {
    let mut desk = Desk::on_version_a();
    let first_line = SYSTEM_CLOCK.lines().next().unwrap();

    desk.core.add_at_the_bottom(SYSTEM_CLOCK_PATH, first_line);
    desk.take_pushes_until_blocks(2);

    assert_eq!(desk.view.blocks()[1].file, SYSTEM_CLOCK_PATH);
    assert_eq!(desk.view.blocks()[1].text, SYSTEM_CLOCK);
    assert_eq!(desk.view.status(), "main  2 blocks");
    assert!(desk.view.settled());
    assert_eq!(readings(&desk), 0);
}

#[test]
fn a_function_that_an_agent_divides_is_shown_as_two_blocks_with_no_reading() {
    let mut desk = Desk::on_nodes(&[FN_NOW, FN_AT]);
    assert_eq!(numbers(&desk.view), [1, 2]);
    let two = "fn now(&self) -> SystemTime {\n        self.time\n    }\n\n    fn later(&self) {}";

    desk.core.agent_replaces(A_PATH, FN_NOW, two);
    desk.take_all_that_is_told();

    let blocks = desk.view.blocks();
    let first_lines: Vec<&str> = blocks
        .iter()
        .map(|block| block.first_line.as_str())
        .collect();
    assert_eq!(first_lines, [FN_NOW, "fn later(&self) {}", FN_AT]);
    assert_eq!(blocks, blocks_of_the_core(&desk));
    assert_eq!(readings(&desk), 0);
}

/// The core tells of the block that the window added before the window reads the document once more. The
/// window stands on the new block all the same, with its header.
#[test]
fn a_window_that_opens_with_a_file_above_another_shows_the_top() {
    let core = Desk::on_version_a().core;
    let link = core.watching_main();
    let show = Some(SYSTEM_CLOCK_PATH.to_string());
    let mut view = View::opening(show, Box::new(NoColors), default_mapping());
    view.take(Input::Resize { rows: 20 });

    settle(&mut view, &link, WAIT).unwrap();

    let top = &view.blocks()[0];
    assert_eq!(top.file, SYSTEM_CLOCK_PATH);
    let at = view.selections()[0].head();
    assert_eq!((at.block, at.byte), (top.number, 0));
    assert!(matches!(view.frame().rows[0], Row::Header { .. }));
}

// --- Every place goes with its line, by hand -------------------------------------------------------

/// `j k` is bound where a person types, as the maintainer has it.
const J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

const FOUR_LINES: &str = "one\ntwo\nthree\nfour\n";

/// Where `three` starts in it.
const THREE: usize = 8;

/// A view of block 1, which is `text`, with the cursor at the byte `byte`.
fn view_with_the_head_at(text: &str, byte: usize) -> View {
    let mut view = view_at(0, vec![block(1, text)]);
    put_the_head_at(&mut view, byte);
    view
}

/// The first list: the core has divided block 1 of `view` below its second line, at the version it has.
/// Block 1 keeps lines 1 and 2, and block 2 has the lines from 3 on.
fn divided(view: &View) -> Input {
    let whole = view.blocks()[0].clone();
    let below = whole.text.match_indices('\n').nth(1).unwrap().0 + 1;
    let part = |number: u64, text: &str, lines: (usize, usize)| WireBlock {
        number,
        text: text.to_string(),
        lines,
        finding: 1,
        ..whole.clone()
    };
    let upper = part(1, &whole.text[..below], (1, 2));
    let lower = part(2, &whole.text[below..], (3, whole.text.lines().count()));
    list_changed(1, &[1, 2], vec![upper, lower])
}

/// Block `number`, which is the lines `lines` of `file`.
fn part_of(file: &str, number: u64, lines: (usize, usize), text: &str) -> WireBlock {
    WireBlock {
        file: file.to_string(),
        lines,
        ..block(number, text)
    }
}

fn at(block: u64, byte: usize) -> Position {
    Position { block, byte }
}

fn head_of(view: &View) -> Position {
    view.selections()[0].head()
}

/// The block, the bytes and the text of the one edit that the view asks for now.
fn edit_in_a_block_asked(view: &mut View) -> (u64, (usize, usize), String) {
    let edits = view.next_request().and_then(edits_in).expect("no edit");
    assert_eq!(edits.len(), 1, "{edits:?}");
    (edits[0].block, edits[0].range, edits[0].text.clone())
}

#[test]
fn a_selection_over_the_division_keeps_both_ends() {
    let mut view = view_with_the_head_at(FOUR_LINES, 5);
    press(&mut view, "v j");
    assert_eq!(anchor_and_head(&view), (5, THREE + 1));

    let list = divided(&view);
    view.take(list);

    assert_eq!(view.selections()[0].anchor(), at(1, 5));
    assert_eq!(head_of(&view), at(2, 1));
    assert_eq!(view.context("mode"), Some("visual"));
}

/// `$` has the cursor go to the end of each line it comes to, also after the division.
#[test]
fn the_column_that_is_wanted_is_wanted_still() {
    let mut view = view_with_the_head_at("one\ntwo\nyes\nthree\n", THREE);
    press(&mut view, "$");

    let list = divided(&view);
    view.take(list);
    press(&mut view, "j");

    assert_eq!(head_of(&view), at(2, "yes\nthre".len()));
}

/// The core divides the block while the edit of `x` is in flight, and tells of that first. The click behind
/// the `x` is on the last `e` of `three`.
#[test]
fn a_click_in_line_goes_with_its_line() {
    let mut view = view_with_the_head_at(FOUR_LINES, 0);
    press(&mut view, "x");
    view.next_request().unwrap();
    view.take(Input::Click(Pointer { row: 3, column: 4 }));

    let list = divided(&view);
    view.take(list);
    view.take(typed(vec![WireBlockChange {
        finding: 1,
        ..replacing(1, (0, 1), "")
    }]));

    assert_eq!(view.blocks()[0].text, "ne\ntwo\n");
    assert_eq!(head_of(&view), at(2, 4));
    assert_eq!(view.next_request(), None);
}

#[test]
fn a_begun_j_holds_and_k_ends_it() {
    let mut view = view_of_blocks_with_mapping(J_K, vec![block(1, FOUR_LINES)]);
    put_the_head_at(&mut view, THREE + 1);
    press(&mut view, "i j");
    assert_eq!(view.frame().typed_so_far.as_deref(), Some("j"));

    let list = divided(&view);
    view.take(list);
    assert_eq!(view.frame().typed_so_far.as_deref(), Some("j"));
    assert_eq!(head_of(&view), at(2, 1));
    press(&mut view, "k");

    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.frame().typed_so_far, None);
    assert_eq!(head_of(&view), at(2, 0));
    assert_eq!(view.next_request(), None);
}

/// Another letter makes the `j` text, in the block that has the cursor now.
#[test]
fn a_begun_j_is_typed_where_the_cursor_is_now() {
    let mut view = view_of_blocks_with_mapping(J_K, vec![block(1, FOUR_LINES)]);
    put_the_head_at(&mut view, THREE + 1);
    press(&mut view, "i j");

    let list = divided(&view);
    view.take(list);
    press(&mut view, "b");

    let typed = (2, (1, 1), "j".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), typed);
}

#[test]
fn an_operator_that_waits_takes_its_word() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE);
    press(&mut view, "d");

    let list = divided(&view);
    view.take(list);
    press(&mut view, "w");

    let taken_out = (2, (0, "three".len()), String::new());
    assert_eq!(edit_in_a_block_asked(&mut view), taken_out);
}

#[test]
fn the_record_of_the_last_change_holds() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE);
    press(&mut view, "i a");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, THREE, "a")]));
    press(&mut view, "escape");
    let recorded = view.recorded_change().cloned();
    assert!(recorded.is_some());

    let list = divided(&view);
    view.take(list);
    assert_eq!(view.recorded_change().cloned(), recorded);
    press(&mut view, ".");

    let typed = (2, (0, 0), "a".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), typed);
}

#[test]
fn an_open_composition_stays_at_the_cursor() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE + 1);
    press(&mut view, "i");
    view.take(Input::Composing("´".to_string()));

    let list = divided(&view);
    view.take(list);
    let frame = view.frame();
    let cursor = frame.cursor.unwrap();
    assert_eq!(frame.composition.unwrap().text, "´");
    // Two headers, two lines and the gap between the blocks are above it.

    assert_eq!((cursor.row, cursor.column), (5, 1));
    view.take(Input::Composed("é".to_string()));

    let typed = (2, (1, 1), "é".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), typed);
}

/// The node of the block has one more line above, at the same version of the file.
#[test]
fn a_block_found_again_has_its_text_and_the_cursor_keeps_its_line() {
    let was = part_of("src/a.rs", 1, (3, 4), "three\nfour\n");
    let is = WireBlock {
        finding: 1,
        ..part_of("src/a.rs", 1, (2, 4), "two\nthree\nfour\n")
    };
    let mut view = view_at(0, vec![was]);
    put_the_head_at(&mut view, "three\nfo".len());

    view.take(list_changed(1, &[1], vec![is.clone()]));

    assert_eq!(view.blocks(), [is]);
    assert_eq!(head_of(&view), at(1, "two\nthree\nfo".len()));
}

/// The document that is read after a push was missed divides the block too.
#[test]
fn a_document_that_is_read_keeps_the_line_too() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE + 2);
    view.take(list_changed(2, &[1], Vec::new()));
    assert_eq!(view.next_request(), Some(text_of_main()));

    let upper = part_of("src/a.rs", 1, (1, 2), "one\ntwo\n");
    let lower = part_of("src/a.rs", 2, (3, 4), "three\nfour\n");
    view.take(document_at(2, vec![upper, lower]));

    assert_eq!(head_of(&view), at(2, 2));
}

/// Of three blocks the cursor's goes, and no other shows its file. The one that is second then has the
/// cursor, or the last one where none is.
#[test]
fn a_cursor_whose_file_has_no_block_left_goes_to_the_block_in_its_place() {
    for (gone, order, now) in [(2, [1, 3], 3), (3, [1, 2], 2)] {
        let block_of = |(number, file)| part_of(file, number, (1, 2), "one\ntwo\n");
        let blocks = [(1, "src/a.rs"), (2, "src/b.rs"), (3, "src/c.rs")].map(block_of);
        let mut view = view_at(0, blocks.to_vec());
        while head_of(&view).block != gone {
            run(&mut view, "move down");
        }
        run(&mut view, "move right");

        view.take(list_changed(1, &order, Vec::new()));

        assert_eq!(head_of(&view), at(now, 0), "block {gone} went");
    }
}

/// The lines 10 to 12 went. Line 11 is nearer to 13 than to 5, and as far from 9 as from 13.
#[test]
fn a_cursor_whose_line_is_not_shown_goes_to_the_nearest_that_is() {
    let gone = || part_of("src/a.rs", 2, (10, 12), "ten\neleven\ntwelve\n");
    let below = || part_of("src/a.rs", 3, (13, 14), "13\n14\n");
    for (lines, now) in [((4, 5), at(3, 0)), ((8, 9), at(1, 3))] {
        let above = part_of("src/a.rs", 1, lines, "up\nup\n");
        let mut view = view_at(0, vec![above, gone(), below()]);
        for _ in 0..3 {
            run(&mut view, "move down");
        }
        assert_eq!(head_of(&view), at(2, "ten\n".len()));

        view.take(list_changed(1, &[1, 3], Vec::new()));

        assert_eq!(head_of(&view), now, "{lines:?}");
    }
}

/// `o` gave the new line two blanks, and nobody has typed after them. `escape` takes them out where they
/// are now.
#[test]
fn an_indent_that_was_given_goes_with_its_line() {
    let mut view = view_with_the_head_at("one\ntwo\n  three\nfour\n", THREE);
    press(&mut view, "o");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, THREE + "  three".len(), "\n  ")]));
    assert_eq!(view.blocks()[0].text, "one\ntwo\n  three\n  \nfour\n");

    let list = divided(&view);
    view.take(list);
    press(&mut view, "escape");

    let start = "  three\n".len();
    let taken_out = (2, (start, start + 2), String::new());
    assert_eq!(edit_in_a_block_asked(&mut view), taken_out);
}

/// The block of the new line goes, and another block of the file has a line of blanks where the cursor comes
/// to. Nobody gave that line its blanks, and they stay.
#[test]
fn an_indent_whose_block_went_is_given_no_longer() {
    let above = part_of("src/a.rs", 2, (1, 1), "  \n");
    let mut view = view_at(0, vec![above, part_of("src/a.rs", 1, (2, 2), "  one\n")]);
    run(&mut view, "move down");
    press(&mut view, "o");
    view.next_request().unwrap();
    view.take(typed(vec![WireBlockChange {
        lines: (2, 3),
        ..change(1, 5, "\n  ")
    }]));

    view.take(list_changed(1, &[2], Vec::new()));
    press(&mut view, "escape");

    assert_eq!(head_of(&view).block, 2);
    assert_eq!(view.next_request(), None);
}

/// The window reads the clipboard to paste it over the line `three`.
#[test]
fn a_text_that_is_pasted_over_goes_with_its_line() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE);
    press(&mut view, "V \" + p");

    let list = divided(&view);
    view.take(list);
    view.take(Input::Clipboard(Some("new\n".to_string())));

    let over_the_line = (2, (0, "three\n".len()), "new\n".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), over_the_line);
}

/// The block between two others goes. What is between the places its ends come to was never chosen.
#[test]
fn a_text_to_paste_over_that_went_with_its_block_is_not_another() {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 2), "one\ntwo\n"),
        part_of("src/a.rs", 2, (3, 6), "3\n4\n5\n6\n"),
        part_of("src/a.rs", 3, (7, 8), "seven\neight\n"),
    ];
    let mut view = view_at(0, blocks);
    run(&mut view, "move down");
    run(&mut view, "move down");
    press(&mut view, "V 3 j \" + p");

    view.take(list_changed(1, &[1, 3], Vec::new()));
    view.take(Input::Clipboard(Some("new\n".to_string())));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.status(), "the text to paste over is gone");
}

/// The cursor is in another file then, which the text was not meant for.
#[test]
fn a_paste_whose_block_went_is_not_made_in_another() {
    for keys in ["cmd-v", "i cmd-v", "p"] {
        let blocks = vec![
            part_of("src/a.rs", 1, (1, 1), "one\n"),
            part_of("src/b.rs", 2, (1, 1), "two\n"),
        ];
        let mut view = view_at(0, blocks);
        press(&mut view, keys);

        view.take(list_changed(1, &[2], Vec::new()));
        view.take(Input::Clipboard(Some("new\n".to_string())));

        assert_eq!(view.next_request(), None, "{keys}");
        assert_eq!(view.blocks()[0].text, "two\n", "{keys}");
    }
}

/// The reply to an `x` has a gap, so the head waits for the document. The block is divided before that comes.
#[test]
fn a_head_that_waits_for_the_document_goes_with_its_line() {
    let mut view = view_with_the_head_at(FOUR_LINES, THREE + 2);
    press(&mut view, "i x");
    view.next_request().unwrap();
    view.take(typed(vec![change(5, THREE + 2, "x")]));
    assert_eq!(view.next_request(), Some(text_of_main()));

    let list = divided(&view);
    view.take(list);
    let read = |number, lines, text| WireBlock {
        version: version(5),
        last_change: 5,
        finding: 1,
        ..part_of("src/a.rs", number, lines, text)
    };
    let upper = read(1, (1, 2), "one\ntwo\n");
    let lower = read(2, (3, 4), "thxree\nfour\n");
    view.take(document_at(1, vec![upper, lower]));

    assert_eq!(head_of(&view), at(2, 3));
}

/// Two lines are pasted, and the reply has a gap. The document that is read has the block divided between
/// them. The cursor is on the first of the two, which the end of the paste is no longer in a block with.
#[test]
fn a_head_on_a_paste_that_was_divided_is_on_its_first_line() {
    let mut view = view_with_the_head_at(FOUR_LINES, 0);
    Clipboard::default().press(&mut view, "V j y j p");
    let (_, range, text) = edit_in_a_block_asked(&mut view);
    assert_eq!((range, text.as_str()), ((THREE, THREE), "one\ntwo\n"));

    view.take(typed(vec![change(5, THREE, "one\ntwo\n")]));
    let read = |number, lines, text| WireBlock {
        version: version(5),
        last_change: 5,
        finding: 1,
        ..part_of("src/a.rs", number, lines, text)
    };
    let upper = read(1, (1, 3), "one\ntwo\none\n");
    let lower = read(2, (4, 6), "two\nthree\nfour\n");
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![upper, lower]));

    assert_eq!(head_of(&view), at(1, THREE));
}

/// The text that was selected has gone with its block. What is between the places its ends come to was never
/// chosen, so nothing is selected.
#[test]
fn a_selection_whose_block_went_is_not_spread_over_others() {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 2), "one\ntwo\n"),
        part_of("src/a.rs", 2, (3, 6), "3\n4\n5\n6\n"),
        part_of("src/a.rs", 3, (7, 8), "seven\neight\n"),
    ];
    let mut view = view_at(0, blocks);
    run(&mut view, "move down");
    run(&mut view, "move down");
    press(&mut view, "V 3 j");
    assert_eq!(anchor_and_head(&view), (0, 6));

    view.take(list_changed(1, &[1, 3], Vec::new()));

    assert_eq!(head_of(&view), at(3, 0));
    assert_eq!(view.selections()[0].anchor(), at(3, 0));
}

// --- Every place goes with its line, on a core -----------------------------------------------------

/// `fn later(&self) {}` as it is typed after `o`, which gives the four blanks before it.
const LATER: &str = "f n space l a t e r ( & s e l f ) space { }";

/// Where the `}` of line 37, the last of `now`, is in the block of `now`.
const END_OF_NOW: usize = 56;

/// The block and the text of the line that the head is on, and how far into it the head is.
fn line_of_the_head(view: &View) -> (u64, String, usize) {
    let head = head_of(view);
    let mut blocks = view.blocks().iter();
    let text = &blocks.find(|one| one.number == head.block).unwrap().text;
    let start = text[..head.byte].rfind('\n').map_or(0, |at| at + 1);
    let line = text[start..].lines().next().unwrap_or("");
    (head.block, line.to_string(), head.byte - start)
}

fn headers(view: &View) -> Vec<String> {
    let rows = view.frame().rows.into_iter();
    rows.filter_map(|row| match row {
        Row::Header { text, .. } => Some(text),
        Row::Gap | Row::Doing { .. } | Row::Line { .. } => None,
    })
    .collect()
}

/// A desk on the block of `now`, with [`LATER`] typed below it and the block divided.
fn desk_with_later_typed() -> Desk {
    let mut desk = Desk::on_nodes(&[FN_NOW]).at(END_OF_NOW);
    desk.press("o");
    desk.press(LATER);
    desk.take_pushes_until_blocks(2);
    desk
}

#[test]
fn typing_a_function_below_puts_the_cursor_in_its_block() {
    let mut desk = desk_with_later_typed();

    let later = "    fn later(&self) {}";
    let new = desk.view.blocks()[1].number;
    let at_its_end = (new, later.to_string(), later.len());
    assert_eq!(line_of_the_head(&desk.view), at_its_end);
    let headers = headers(&desk.view);
    assert!(headers[0].contains("lines 35-37"), "{headers:?}");
    assert!(headers[1].contains("lines 38-38"), "{headers:?}");
    assert_eq!(desk.view.context("mode"), Some("insert"));

    desk.press("x");
    assert_eq!(line_of_the_head(&desk.view).1, format!("{later}x"));
    assert_eq!(readings(&desk), 0);
}

#[test]
fn undo_takes_the_block_away_and_redo_brings_one_back() {
    let mut desk = desk_with_later_typed();
    let (now, first) = (desk.view.blocks()[0].number, desk.view.blocks()[1].number);
    let on_the_brace = (now, "    }".to_string(), 4);

    // The line end of line 37 is all that is left of the new block, until that goes.
    desk.press("escape u");
    desk.take_pushes_until_blocks(1);
    assert_eq!(line_of_the_head(&desk.view), on_the_brace);

    desk.press("ctrl-r");
    desk.take_pushes_until_blocks(2);
    assert_ne!(desk.view.blocks()[1].number, first);
    assert_eq!(desk.view.blocks()[1].text, "    fn later(&self) {}\n");
    // The change begins with the line end that `o` put behind line 37, and a redo leaves the cursor where
    // the change begins.
    assert_eq!(line_of_the_head(&desk.view), on_the_brace);
    desk.press("j");
    let (block, line, _) = line_of_the_head(&desk.view);
    let second = desk.view.blocks()[1].number;
    assert_eq!((block, line.as_str()), (second, "    fn later(&self) {}"));
    assert_eq!(readings(&desk), 0);
}

/// Until the core has told that the two blocks are one again, all of the second is the line end of line 37. A key
/// pressed before that goes where it goes after it.
#[test]
fn a_key_pressed_at_once_after_an_undo_goes_where_it_goes_later() {
    let each = [
        ("O x", "        x\n    }\n"),
        ("o x", "    }\n    x\n"),
        ("A enter x", "    }\n    x\n"),
        ("i x", "    x}\n"),
        ("a x", "    }x\n"),
        ("A x", "    }x\n"),
    ];
    for (keys, lines) in each {
        let as_it_ends = format!("        self.time\n{lines}");

        let mut told_first = desk_with_later_typed();
        told_first.press("escape u");
        told_first.take_pushes_until_blocks(1);
        told_first.press(keys);
        let text = text_of_the_blocks(&told_first.view);
        assert!(text.ends_with(&as_it_ends), "{keys}, told first: {text}");

        let mut keys_first = desk_with_later_typed();
        press(&mut keys_first.view, &format!("escape u {keys}"));
        keys_first.let_the_reply_come();
        let text = text_of_the_blocks(&keys_first.view);
        assert!(text.ends_with(&as_it_ends), "{keys}, keys first: {text}");
    }
}

/// The same where the undo leaves nothing at all in the block of the cursor. Its line is then in the block below,
/// or begins in the one above.
#[test]
fn a_key_pressed_at_once_goes_there_from_an_empty_block_too() {
    let just = "f n space j u s t ( & s e l f ) space { }";
    let each = [
        (
            format!("escape O {just}"),
            "o x",
            "    }\n    fn later(&self) {}\n    x\n",
        ),
        (
            format!("escape O {just}"),
            "A x",
            "    }\n    fn later(&self) {}x\n",
        ),
        (format!("enter {just}"), "O x", "        x\n    }\n"),
    ];
    for (first, keys, lines) in each {
        let mut desk = desk_with_later_typed();
        desk.press(&first);
        desk.take_pushes_until_blocks(3);

        press(&mut desk.view, &format!("escape u {keys}"));
        desk.let_the_reply_come();

        let text = text_of_the_blocks(&desk.view);
        let as_it_ends = format!("        self.time\n{lines}");
        assert!(text.ends_with(&as_it_ends), "{first}, {keys}: {text}");
    }
}

/// An undo leaves the cursor at one place of the file, whether the core has told by then that what it
/// brings back was divided off or not: on the empty line below the `}`, and behind the `}`, where the line is then in
/// two blocks.
#[test]
fn a_key_after_an_undo_goes_to_one_place_whatever_was_told() {
    let each = [
        (format!("o escape o {LATER}"), "A x", "    }\n    x\n"),
        (
            format!("A {LATER} escape 0 l i enter"),
            "O x",
            "        x\n    }fn later(&self) {}\n",
        ),
        (
            format!("A {LATER} escape 0 l i enter"),
            "i x",
            "    }xfn later(&self) {}\n",
        ),
    ];
    for (typed, keys, lines) in each {
        let as_it_ends = format!("        self.time\n{lines}");

        let mut divided_first = Desk::on_nodes(&[FN_NOW]).at(END_OF_NOW);
        divided_first.press(&typed);
        divided_first.take_pushes_until_blocks(2);
        divided_first.press(&format!("escape u {keys}"));
        let text = text_of_the_blocks(&divided_first.view);
        assert!(text.ends_with(&as_it_ends), "{typed}, divided: {text}");

        let mut never_told = Desk::on_nodes(&[FN_NOW]).at(END_OF_NOW);
        press(&mut never_told.view, &format!("{typed} escape u {keys}"));
        never_told.let_the_reply_come();
        let text = text_of_the_blocks(&never_told.view);
        assert!(text.ends_with(&as_it_ends), "{typed}, not told: {text}");
    }
}

/// The line end behind the `}` is deleted with it, and block 2 begins inside line 37, behind a `(` that is typed so
/// that something is left there. Without the `}` the file does not parse, so the core keeps the blocks so. The
/// cursor is at the front of text that block 2 has itself, and the next key is for that.
#[test]
fn keys_at_the_front_of_a_block_that_begins_inside_a_line_stay_in_it() {
    let each = [
        ("0 x x x", "later(&self) {}\n"),
        ("0 d w d w", "(&self) {}\n"),
        ("0 a backspace z", "zn later(&self) {}\n"),
    ];
    for (keys, left) in each {
        let mut desk = desk_with_later_typed();
        desk.press("escape k 0 i ( escape l v $ d j");
        let above = desk.view.blocks()[0].text.clone();
        assert!(above.ends_with("        self.time\n    ("), "{above}");

        desk.press(keys);

        assert_eq!(desk.view.blocks()[0].text, above, "{keys}");
        assert_eq!(desk.view.blocks()[1].text, left, "{keys}");
    }
}

/// The texts of all the blocks, one behind the other.
fn text_of_the_blocks(view: &View) -> String {
    let texts = view.blocks().iter().map(|block| block.text.as_str());
    texts.collect()
}

#[test]
fn a_block_removed_by_somebody_else_leaves_the_cursor_where_it_was() {
    let mut desk = Desk::on_nodes(&[FN_NOW, FN_AT]);
    let numbers = numbers(&desk.view);
    for _ in 0..4 {
        run(&mut desk.view, "move down");
    }
    run(&mut desk.view, "move right");
    let before = head_of(&desk.view);
    assert_eq!(before.block, numbers[1]);

    desk.core.remove_elsewhere(numbers[0]);
    desk.take_pushes_until_blocks(1);

    assert_eq!(head_of(&desk.view), before);
}

/// `later` is below `now` in the file too, so its first line is the nearest that is left.
#[test]
fn the_cursors_block_removed_by_somebody_else_goes_to_the_one_in_its_place() {
    let mut desk = desk_with_later_typed();
    let numbers = numbers(&desk.view);
    desk.press("escape k");
    assert_eq!(head_of(&desk.view).block, numbers[0]);

    desk.core.remove_elsewhere(numbers[0]);
    desk.take_pushes_until_blocks(1);

    // Its first four blanks are hidden, so its byte 4 is the first place where the cursor can rest.
    assert_eq!(head_of(&desk.view), at(numbers[1], 4));
}

/// The block has gone when the core gets the `x`, and the window has not heard of it.
#[test]
fn an_edit_in_a_block_that_somebody_removed_is_refused_and_said() {
    let mut desk = Desk::on_nodes(&[FN_NOW, FN_AT]);
    let numbers = numbers(&desk.view);
    desk.core.remove_elsewhere(numbers[0]);

    desk.press_with_the_reply_held("x");
    let asked = desk.link.requests_seen().pop().unwrap();
    assert!(matches!(
        answer(&desk.core.protocol, asked),
        Reply::Refused(_)
    ));
    desk.let_the_reply_come();
    desk.take_pushes_until_blocks(1);

    assert_eq!(
        desk.view.status(),
        "the block is gone, and so are the keys typed after that"
    );
    assert_eq!(head_of(&desk.view).block, numbers[1]);
}

// --- A key in flight, by hand -----------------------------------------------------------------------

/// Block 1 is `a\nb\n`, and an `x` typed behind the `b` is in flight. The core has found the nodes again
/// before it made that: `b` is block 2 now.
fn view_with_an_x_in_flight() -> View {
    let mut view = view_with_the_head_at("a\nb\n", 2);
    press(&mut view, "a x");
    let x = view.next_request().and_then(edits_in).unwrap();
    assert_eq!((x[0].block, x[0].range, x[0].finding), (1, (3, 3), 0));
    view
}

/// The first list, with the two parts as they are after change `number`, and `lower` in block 2.
fn divided_after(number: u64, lower: &str) -> Input {
    let part = |block, lines, text| WireBlock {
        version: version(number),
        last_change: number,
        finding: 1,
        ..part_of("src/a.rs", block, lines, text)
    };
    let parts = vec![part(1, (1, 1), "a\n"), part(2, (2, 2), lower)];
    list_changed(1, &[1, 2], parts)
}

/// Change `number`, after the first finding, as each part has it: `text` at the byte `at` of block 2.
fn in_the_lower_part(number: u64, at: usize, text: &str) -> Vec<WireBlockChange> {
    let above = WireBlockChange {
        finding: 1,
        edits: Vec::new(),
        ..change(number, 0, "")
    };
    let below = WireBlockChange {
        block: 2,
        finding: 1,
        lines: (2, 2),
        ..change(number, at, text)
    };
    vec![above, below]
}

#[test]
fn a_key_answered_before_the_division_is_told_lands_in_the_new_block() {
    let mut view = view_with_an_x_in_flight();

    view.take(typed(in_the_lower_part(1, 1, "x")));
    assert_eq!(view.next_request(), None);
    assert!(!view.settled());
    view.take(divided_after(0, "b\n"));
    for told in in_the_lower_part(1, 1, "x") {
        view.take(pushed(told));
    }

    assert_eq!(view.blocks()[1].text, "bx\n");
    assert_eq!(head_of(&view), at(2, 2));
    // Nothing was read for it.
    assert!(view.settled());
    press(&mut view, "y");
    let y = (2, (2, 2), "y".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), y);
}

#[test]
fn a_key_answered_after_the_division_is_told_lands_there_too() {
    let mut view = view_with_an_x_in_flight();

    view.take(divided_after(0, "b\n"));
    view.take(typed(in_the_lower_part(1, 1, "x")));

    assert_eq!(view.blocks()[1].text, "bx\n");
    assert_eq!(head_of(&view), at(2, 2));
    assert!(view.settled());
}

/// The core made the `x` in block 1, and divided that before anybody was told of the `x`. The list then has
/// a text that the view never had whole.
#[test]
fn a_key_made_before_the_division_lands_in_the_new_block_in_both_orders() {
    for list_first in [true, false] {
        let mut view = view_with_an_x_in_flight();
        let messages = [divided_after(1, "bx\n"), typed(vec![change(1, 3, "x")])];

        let mut messages = Vec::from(messages);
        if !list_first {
            messages.reverse();
        }
        for message in messages {
            view.take(message);
        }

        assert_eq!(view.blocks()[1].text, "bx\n", "{list_first}");
        assert_eq!(head_of(&view), at(2, 2), "{list_first}");
        assert!(view.settled(), "{list_first}");
    }
}

#[test]
fn a_key_in_line_behind_it_is_typed_after_it() {
    for list_first in [true, false] {
        let mut view = view_with_an_x_in_flight();
        press(&mut view, "y");
        let mut messages = vec![divided_after(0, "b\n"), typed(in_the_lower_part(1, 1, "x"))];

        if !list_first {
            messages.reverse();
        }
        for message in messages {
            view.take(message);
        }

        let y = (2, (2, 2), "y".to_string());
        assert_eq!(edit_in_a_block_asked(&mut view), y, "{list_first}");
    }
}

/// Another window types `z` behind the `x`, which the reply has too. The cursor stays between the two.
#[test]
fn what_others_typed_behind_it_goes_after_the_cursor() {
    let mut view = view_with_an_x_in_flight();
    let mut changes = in_the_lower_part(1, 1, "x");
    changes.extend(in_the_lower_part(2, 2, "z"));

    view.take(answered(Answer::Typed {
        group: 1,
        made: vec![WireMade {
            block: 1,
            number: 1,
        }],
        changes,
    }));
    view.take(divided_after(0, "b\n"));

    assert_eq!(view.blocks()[1].text, "bxz\n");
    assert_eq!(head_of(&view), at(2, 2));
}

/// The core knows what the edit was measured in, and makes it in the block that has the bytes now.
#[test]
fn an_edit_not_yet_sent_keeps_what_it_named() {
    let mut view = view_with_the_head_at("a\nb\n", 2);
    press(&mut view, "a x");

    view.take(divided_after(0, "b\n"));

    let x = view.next_request().and_then(edits_in).unwrap();
    let named = (x[0].block, x[0].range, x[0].last_change, x[0].finding);
    assert_eq!(named, (1, (3, 3), 0, 0));
    view.take(typed(in_the_lower_part(1, 1, "x")));
    assert_eq!(head_of(&view), at(2, 2));
}

/// A push is missing, so the list that the reply was made after does not come: the document is read.
#[test]
fn a_reply_whose_list_is_missing_has_the_document_read() {
    let mut view = view_with_an_x_in_flight();
    view.take(typed(in_the_lower_part(1, 1, "x")));
    assert_eq!(view.next_request(), None);

    view.take(list_changed(3, &[1, 2], Vec::new()));

    assert_eq!(view.next_request(), Some(text_of_main()));
}

/// Nothing more comes from the core, though it should. A moment later the document is read, and the `y` that
/// waits in line is typed behind the `x`.
#[test]
fn a_reply_whose_list_never_comes_has_the_document_read_in_a_moment() {
    let mut view = view_with_an_x_in_flight();
    press(&mut view, "y");
    view.take(typed(in_the_lower_part(1, 1, "x")));
    assert_eq!(view.next_request(), None);

    assert!(view.wants_a_moment());
    view.take(Input::AMomentPassed);
    assert!(!view.wants_a_moment());
    assert_eq!(view.next_request(), Some(text_of_main()));
    let part = |block, lines, text| WireBlock {
        version: version(1),
        last_change: 1,
        finding: 1,
        ..part_of("src/a.rs", block, lines, text)
    };
    let parts = vec![part(1, (1, 1), "a\n"), part(2, (2, 2), "bx\n")];
    view.take(document_at(1, parts));

    let y = (2, (2, 2), "y".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), y);
}

/// The list comes within the moment: the document is not read.
#[test]
fn a_moment_after_the_list_has_come_reads_nothing() {
    let mut view = view_with_an_x_in_flight();
    view.take(typed(in_the_lower_part(1, 1, "x")));

    view.take(divided_after(0, "b\n"));

    assert!(!view.wants_a_moment());
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), None);
}

/// The connection closes while the reply waits for the list. With another one the view goes on as ever.
#[test]
fn a_reply_that_waits_is_forgotten_with_the_connection() {
    let mut view = view_with_an_x_in_flight();
    view.take(typed(in_the_lower_part(1, 1, "x")));

    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    view.take(document_at(0, vec![block(1, "a\nbx\n")]));

    assert!(view.settled());
    assert_eq!(view.blocks()[0].text, "a\nbx\n");
}

/// The changes of an undo are of the blocks after the division too, so its reply waits for the list as well.
#[test]
fn an_undo_answered_before_the_division_is_told_waits_for_it() {
    let mut view = view_with_the_head_at("a\nb\n", 0);
    press(&mut view, "u");
    assert!(view.next_request().is_some());

    view.take(answered(turned(in_the_lower_part(1, 1, "x"), &[], &[])));
    assert_eq!(view.next_request(), None);
    view.take(divided_after(0, "b\n"));

    assert_eq!(view.blocks()[1].text, "bx\n");
    assert_eq!(head_of(&view), at(2, 1));
    assert!(view.settled());
}

/// Block 2 with an `u` in flight, once `space x` has taken block 1 out.
fn view_with_an_undo_in_flight() -> View {
    let mut view = view_at(0, vec![first(), second_file()]);
    press(&mut view, "space x");
    assert!(view.next_request().is_some());
    view.take(answered(Answer::BlockRemoved {
        document: "main".to_string(),
        block: 1,
    }));
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(1, vec![second_file()]));
    press(&mut view, "l u");
    assert!(view.next_request().is_some());
    assert_eq!(head_of(&view), at(2, 1));
    view
}

/// Block 2, all of `src/b.rs`.
fn second_file() -> WireBlock {
    part_of("src/b.rs", 2, (1, 1), "two\n")
}

fn first_is_shown_again() -> Input {
    list_changed(2, &[1, 2], vec![first()])
}

#[test]
fn an_undo_of_space_x_goes_to_the_block_it_shows_again_whatever_comes_first() {
    for list_first in [true, false] {
        let mut view = view_with_an_undo_in_flight();
        press(&mut view, "x");

        if list_first {
            view.take(first_is_shown_again());
            view.take(answered(turned(Vec::new(), &[1], &[])));
        } else {
            view.take(answered(turned(Vec::new(), &[1], &[])));
            assert_eq!(view.next_request(), None);
            view.take(first_is_shown_again());
        }

        assert_eq!(numbers(&view), [1, 2], "{list_first}");
        assert_eq!(head_of(&view), at(1, 0), "{list_first}");
        // The `x` was pressed behind the `u`, so it is for the block that the undo shows.
        let x = (1, (0, 1), String::new());
        assert_eq!(edit_in_a_block_asked(&mut view), x, "{list_first}");
    }
}

/// The push that shows the block is missing. A moment later the document is read, and the cursor goes there.
#[test]
fn an_undo_whose_list_never_comes_lands_in_the_document_that_is_read() {
    let mut view = view_with_an_undo_in_flight();
    view.take(answered(turned(Vec::new(), &[1], &[])));

    assert!(view.wants_a_moment());
    view.take(Input::AMomentPassed);
    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document_at(2, vec![first(), second_file()]));

    assert_eq!(head_of(&view), at(1, 0));
    assert!(view.settled());
}

#[test]
fn an_undo_that_shows_the_only_block_again_puts_the_cursor_in_it() {
    let mut view = view_at(1, Vec::new());
    press(&mut view, "u");
    assert!(view.next_request().is_some());

    view.take(answered(turned(Vec::new(), &[1], &[])));
    view.take(first_is_shown_again_alone());

    assert_eq!(head_of(&view), at(1, 0));
}

fn first_is_shown_again_alone() -> Input {
    list_changed(2, &[1], vec![first()])
}

#[test]
fn a_block_that_stayed_away_is_said() {
    let mut view = view_with_an_undo_in_flight();

    view.take(answered(turned(Vec::new(), &[], &[1])));

    assert_eq!(view.status(), "some of what came back is not shown");
    assert_eq!(head_of(&view), at(2, 1));
    assert!(view.settled());
}

/// The person took block 1 out and has it back. Now somebody else takes it out, with an `x` in flight in it: the
/// `y` in line was for its text, and is not typed in block 2.
#[test]
fn a_block_that_came_back_and_went_by_another_hand_takes_its_keys_along() {
    let mut view = view_with_an_undo_in_flight();
    view.take(answered(turned(Vec::new(), &[1], &[])));
    view.take(first_is_shown_again());
    press(&mut view, "i x");
    assert!(view.next_request().is_some());
    press(&mut view, "y");

    view.take(list_changed(3, &[2], Vec::new()));
    view.take(refused("no_such_block"));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.blocks()[0].text, "two\n");
}

/// Blocks 1 and 2 of two files, with `x` in flight in block 1 and `y` in line behind it.
fn view_with_a_key_in_line_in_the_first_of_two_files() -> View {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 1), "one\n"),
        part_of("src/b.rs", 2, (1, 1), "two\n"),
    ];
    let mut view = view_at(0, blocks);
    press(&mut view, "i x");
    assert!(view.next_request().is_some());
    press(&mut view, "y");
    view
}

/// Somebody has removed the block before the core got the `x`. The `y` was meant for that text too, and is
/// not typed in the other file, where the cursor goes.
#[test]
fn a_key_in_line_is_not_typed_in_another_block_when_its_own_went() {
    let mut view = view_with_a_key_in_line_in_the_first_of_two_files();

    view.take(list_changed(1, &[2], Vec::new()));
    view.take(refused("no_such_block"));

    assert_eq!(view.next_request(), None);
    assert_eq!(
        view.status(),
        "the block is gone, and so are the keys typed after that"
    );
    assert_eq!(head_of(&view), at(2, 0));
    // What is pressed from now on is meant for what the window shows.
    press(&mut view, "z");
    let z = (2, (0, 0), "z".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), z);
}

/// The core made the `x`, and the block was removed after it. No refusal comes, so the view says it.
#[test]
fn a_key_in_line_that_is_let_go_is_said() {
    let mut view = view_with_a_key_in_line_in_the_first_of_two_files();

    view.take(list_changed(1, &[2], Vec::new()));
    view.take(typed(vec![change(1, 0, "x")]));

    assert_eq!(view.next_request(), None);
    assert_eq!(
        view.status(),
        "the block is gone, and so are the keys typed after that"
    );
    assert_eq!(view.blocks()[0].text, "two\n");
}

/// An empty block has no text to lose, but the letters behind the `a` were on their way into it all the same. They
/// are not typed in the block that is there now, of another file or of the same.
#[test]
fn letters_for_an_empty_block_that_somebody_removed_are_typed_nowhere() {
    for next_file in ["src/b.rs", "src/a.rs"] {
        let mut view = view_at(0, an_empty_block_and_one_of(next_file));
        press(&mut view, "i a");
        let a = (1, (0, 0), "a".to_string());
        assert_eq!(edit_in_a_block_asked(&mut view), a, "{next_file}");
        press(&mut view, "b c");

        view.take(list_changed(1, &[2], Vec::new()));
        view.take(refused("no_such_block"));

        assert_eq!(view.next_request(), None, "{next_file}");
        let let_go = "the block is gone, and so are the keys typed after that";
        assert_eq!(view.status(), let_go, "{next_file}");
        assert_eq!(view.blocks()[0].text, "two\n");
    }
}

/// An operator that waits in an empty block goes on only where the next line is of the same file.
#[test]
fn an_operator_that_waits_in_an_empty_block_does_not_go_on_in_another_file() {
    for (next_file, waiting) in [("src/b.rs", "nothing"), ("src/a.rs", "delete")] {
        let mut view = view_at(0, an_empty_block_and_one_of(next_file));
        press(&mut view, "d");

        view.take(list_changed(1, &[2], Vec::new()));

        assert_eq!(view.context("waiting"), Some(waiting), "{next_file}");
    }
}

/// Block 1, which has no text, on line 1 of `src/a.rs`, and block 2, line 3 of `file`.
fn an_empty_block_and_one_of(file: &str) -> Vec<WireBlock> {
    vec![
        part_of("src/a.rs", 1, (1, 1), ""),
        part_of(file, 2, (3, 3), "two\n"),
    ]
}

/// The block goes while `x` is in flight and `keys` are in line, in a mapping with `j k`.
fn view_whose_block_went_with_in_line(keys: &str) -> View {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 1), "one\n"),
        part_of("src/b.rs", 2, (1, 1), "two three\n"),
    ];
    let mut view = view_of_blocks_with_mapping(J_K, blocks);
    press(&mut view, "i x");
    assert!(view.next_request().is_some());
    press(&mut view, keys);
    view.take(list_changed(1, &[2], Vec::new()));
    view.take(refused("no_such_block"));
    view
}

/// All that the keys in line do is done, but for their edits. So an `escape` among them leaves typing, and what
/// is pressed next is no text.
#[test]
fn the_keys_in_line_change_the_mode_and_no_text() {
    for keys in ["y escape", "y j k", "enter backspace escape"] {
        let mut view = view_whose_block_went_with_in_line(keys);

        assert_eq!(view.next_request(), None, "{keys}");
        assert_eq!(view.context("mode"), Some("normal"), "{keys}");
        press(&mut view, "j");
        assert_eq!(view.next_request(), None, "{keys}");
    }
}

/// The same for the commands that edit, and for one that has only begun in line.
#[test]
fn a_command_in_line_changes_no_other_block() {
    for keys in ["x", "d w", "d d", "c w y", "v e d", "u", ".", "o y", "p"] {
        let mut view = view_whose_block_went_with_in_line(&format!("escape {keys}"));
        assert_eq!(view.next_request(), None, "{keys}");
        assert_eq!(view.register(), None, "{keys}");
    }
    let mut view = view_whose_block_went_with_in_line("escape d");
    press(&mut view, "w");
    assert_eq!(view.next_request(), None);
}

/// A `j` that has begun `j k` was typed for the text that is gone as well. A `k` still ends it, and any other
/// key is typed without it.
#[test]
fn a_begun_j_is_not_typed_in_another_block() {
    let with_a_j = || {
        let blocks = vec![
            part_of("src/a.rs", 1, (1, 1), "one\n"),
            part_of("src/b.rs", 2, (1, 1), "two\n"),
        ];
        let mut view = view_of_blocks_with_mapping(J_K, blocks);
        press(&mut view, "i j");
        view.take(list_changed(1, &[2], Vec::new()));
        view
    };

    let mut view = with_a_j();
    assert_eq!(view.frame().typed_so_far, None);
    press(&mut view, "a");
    let a = (2, (0, 0), "a".to_string());
    assert_eq!(edit_in_a_block_asked(&mut view), a);

    let mut view = with_a_j();
    press(&mut view, "k");
    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.next_request(), None);

    for keys in ["y j", "j"] {
        let mut view = view_whose_block_went_with_in_line(keys);
        press(&mut view, "a");
        assert_eq!(edit_in_a_block_asked(&mut view), a, "{keys}");
    }
}

/// A row with more to do than the edit in flight does no more of it in another block: here a `.` that types
/// what was typed before in two edits.
#[test]
fn a_repeat_does_not_go_on_in_another_block() {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 1), "one\n"),
        part_of("src/b.rs", 2, (1, 1), "two\n"),
    ];
    let mut view = view_at(0, blocks);
    for (key, answer) in [("o", change(1, 3, "\n")), ("x", change(2, 4, "x"))] {
        press(&mut view, key);
        assert!(view.next_request().is_some());
        view.take(typed(vec![answer]));
    }
    press(&mut view, "escape .");
    assert!(view.next_request().is_some());

    view.take(list_changed(1, &[2], Vec::new()));
    view.take(typed(vec![change(3, 5, "\n")]));

    assert_eq!(view.next_request(), None);
    assert_eq!(view.context("mode"), Some("normal"));
}

/// An operator that was pressed for the text that is gone takes no motion any more, whichever keys of it are
/// still to come. The cursor is in another block now.
#[test]
fn an_operator_that_waits_gives_up_when_its_line_goes() {
    for (begun, last) in [
        ("d", "w"),
        ("d", "d"),
        ("c", "w"),
        ("d 2", "w"),
        ("2 d", "j"),
        ("d i", "w"),
        ("d f", "e"),
        ("\" + d", "w"),
    ] {
        let blocks = vec![
            part_of("src/a.rs", 1, (1, 1), "one\n"),
            part_of("src/b.rs", 2, (1, 1), "two three\n"),
        ];
        let mut view = view_at(0, blocks);
        press(&mut view, begun);

        view.take(list_changed(1, &[2], Vec::new()));
        assert_eq!(view.context("waiting"), Some("nothing"), "{begun}");
        press(&mut view, last);

        assert_eq!(view.next_request(), None, "{begun} {last}");
        assert_eq!(view.register(), None, "{begun} {last}");
        assert_eq!(view.context("mode"), Some("normal"), "{begun} {last}");
    }
}

/// Nothing else says it: the cursor has moved, and the delete is no more.
#[test]
fn an_operator_that_gives_up_is_said() {
    let blocks = vec![
        part_of("src/a.rs", 1, (1, 1), "one\n"),
        part_of("src/b.rs", 2, (1, 1), "two three\n"),
    ];
    let mut view = view_at(0, blocks);
    press(&mut view, "d");

    view.take(list_changed(1, &[2], Vec::new()));

    let said = "the block is gone, and so is what waited for a motion";
    assert_eq!(view.status(), said);
}

/// The first `d d` empties the block of the cursor, and the core takes that out a moment later. No text went from
/// under the cursor then, so the second `d` still waits: whenever the list comes, `d d` is for the next line.
#[test]
fn an_operator_goes_on_waiting_when_the_block_that_goes_was_emptied() {
    let texts = [("d d", "d d k"), ("d d d", "d k")].map(|(before_the_list, after_it)| {
        let mut desk = desk_with_later_typed();
        desk.press("escape o f n space j ( ) space { }");
        desk.take_pushes_until_blocks(3);
        desk.press("escape");

        // The list comes behind the reply to the first `d d`, and waits on the link until it is taken.
        desk.press(before_the_list);
        assert_eq!(desk.view.blocks().len(), 3);
        desk.take_pushes_until_blocks(2);
        desk.press(after_it);
        text_of_the_blocks(&desk.view)
    });

    let only_now = "        self.time\n    }\n";
    assert!(texts[0].ends_with(only_now), "{}", texts[0]);
    assert_eq!(texts[0], texts[1]);
}

/// The block may also have gone while there was no connection.
#[test]
fn an_operator_that_waits_gives_up_when_its_block_is_not_there_after_the_close() {
    let first = part_of("src/a.rs", 1, (1, 1), "one\n");
    let second = part_of("src/b.rs", 2, (1, 1), "two three\n");
    let mut view = view_at(0, vec![first, second.clone()]);
    press(&mut view, "d");

    view.take(Input::LinkClosed);
    view.take(Input::LinkOpened);
    view.take(document_at(0, vec![second]));
    press(&mut view, "w");

    assert_eq!(view.next_request(), None);
}

/// The document is read, and brings a line that an agent put above. The edit planned before that is sent
/// after it, and its reply has the agent's change too.
#[test]
fn an_edit_planned_before_a_reading_lands_beside_its_text() {
    let mut view = view_with_the_head_at("a\nb\n", 2);
    view.take(list_changed(2, &[1], Vec::new()));
    assert_eq!(view.next_request(), Some(text_of_main()));
    press(&mut view, "a x");

    let read = WireBlock {
        text: "top\na\nb\n".to_string(),
        version: version(1),
        last_change: 1,
        lines: (1, 3),
        ..block(1, "")
    };
    view.take(document_at(2, vec![read]));
    let x = view.next_request().and_then(edits_in).unwrap();
    assert_eq!((x[0].range, x[0].last_change), ((3, 3), 0));
    view.take(typed(vec![change(1, 0, "top\n"), change(2, 7, "x")]));

    assert_eq!(view.blocks()[0].text, "top\na\nbx\n");
    assert_eq!(head_of(&view), at(1, 8));
}

// --- A key in flight, on a core --------------------------------------------------------------------

/// All the keys are pressed before the core has answered one. The file parses from the `}` on, but for a
/// moment at the first `/`, so the block is divided with keys in flight.
#[test]
fn fast_typing_through_the_division_keeps_its_order() {
    let mut desk = Desk::on_nodes(&[FN_NOW]).at(END_OF_NOW);

    press(&mut desk.view, "o");
    press(&mut desk.view, LATER);
    press(&mut desk.view, "space / / space a b");
    desk.let_the_reply_come();
    desk.take_pushes_until_blocks(2);

    let typed = "    fn later(&self) {} // ab".to_string();
    let new = desk.view.blocks()[1].number;
    let at_its_end = (new, typed.clone(), typed.len());
    assert_eq!(line_of_the_head(&desk.view), at_its_end);
}

/// The core has divided the block, which waits on the link, when the first of the keys is pressed. So that
/// key names the block as it was before.
#[test]
fn keys_pressed_before_the_division_is_told_go_on_in_the_new_block() {
    let mut desk = Desk::on_nodes(&[FN_NOW]).at(END_OF_NOW);
    let other = desk.core.watching_main();
    desk.press("o");
    desk.press(LATER);
    while !matches!(other.next_soon(), Message::Push(Push::BlocksChanged { .. })) {}

    press(&mut desk.view, "space / / space a b");
    desk.let_the_reply_come();
    desk.take_pushes_until_blocks(2);

    let typed = "    fn later(&self) {} // ab".to_string();
    let new = desk.view.blocks()[1].number;
    let at_its_end = (new, typed.clone(), typed.len());
    assert_eq!(line_of_the_head(&desk.view), at_its_end);
    assert_eq!(readings(&desk), 0);
}
