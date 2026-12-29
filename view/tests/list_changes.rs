//! The list of a document's blocks changes: a block is added, goes, is lost or is found again. The core tells
//! of each with the next number, and the view takes it with no reading. Unless a test says otherwise the
//! messages are made by hand, and the blocks are of `src/a.rs`.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireBlock, WireBlockChange};
use sorcerer_ide_view::colour::colours::NoColours;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::asked::edit_asked;
use support::by_hand::{
    block_after, change, list_changed, lost, pushed, refused, text_of_main, typed,
};
use support::recording_link::WAIT;
use support::{
    A_PATH, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, block, document, document_at, head, press, run,
    view_of_blocks_with_mapping,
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
        ..labelled(block_after(1, "on\n"))
    }
}

fn labelled(block: WireBlock) -> WireBlock {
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

    assert_eq!(view.blocks(), [labelled(block_after(2, "one\n"))]);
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
    let read = labelled(block_after(2, "one\n"));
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
    let mut view = view_at(0, vec![block(1, "  one\n")]);
    press(&mut view, "o");
    view.next_request().unwrap();
    view.take(typed(vec![change(1, 5, "\n  ")]));
    assert_eq!(view.blocks()[0].text, "  one\n  \n");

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
    desk.take_pushes_until_blocks(3);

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
    let mut view = View::opening(show, Box::new(NoColours), default_mapping());
    view.take(Input::Resize { rows: 20 });

    settle(&mut view, &link, WAIT).unwrap();

    let top = &view.blocks()[0];
    assert_eq!(top.file, SYSTEM_CLOCK_PATH);
    let at = view.selections()[0].head();
    assert_eq!((at.block, at.byte), (top.number, 0));
    assert!(matches!(view.frame().rows[0], Row::Header { .. }));
}
