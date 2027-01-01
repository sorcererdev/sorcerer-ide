//! Keeping and taking back what an agent changed where the cursor is, with no panel.

mod support;

use sorcerer_ide::review::queries::to_review::to_review;
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide_view::buffers::Buffer;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::sorcerer_ide;
use sorcerer_ide_view::to_review::Margin;
use std::sync::Arc;
use support::two_buffers::TwoBuffers;
use support::{A_PATH, TestCore, VERSION_A};

const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FN_NOW: &str = "fn now(&self) -> SystemTime {";

fn changed_by_an_agent(first_line: &str, text: &str) -> TwoBuffers {
    let mut two = TwoBuffers::over_version_a();
    two.core.agent_replaces(A_PATH, first_line, text);
    two.core.wait_until_all_is_told_of(A_PATH);
    two.take_what_has_come();
    two.take_until(Buffer::Code, |code| {
        code.frame().status.contains("to review")
    });
    two
}

fn text(two: &TwoBuffers) -> String {
    two.view(Buffer::Code).blocks()[0].text.clone()
}

fn status(two: &TwoBuffers) -> String {
    two.buffers.view().status().into_owned()
}

/// The numbers of the lines with a mark, among those in the window.
fn marked_lines(two: &TwoBuffers) -> Vec<usize> {
    let marked = |row: &Row| match row {
        Row::Line { line, margin, .. } if *margin != Margin::Nothing => Some(*line),
        _ => None,
    };
    two.buffers.frame().rows.iter().filter_map(marked).collect()
}

/// How many changes the core has to review.
fn changes_left(two: &TwoBuffers) -> usize {
    let groups = to_review(&two.core.review).groups;
    let rows = groups.iter().flat_map(|group| &group.rows);
    rows.map(|row| row.hunks.len()).sum()
}

const NOW_WITH_A_NOTE: &str =
    "fn now(&self) -> SystemTime {\n        // A note.\n        self.time\n    }";

#[test]
fn space_k_accepts_the_change_under_the_cursor_and_its_bar_goes() {
    let mut two = changed_by_an_agent(FN_NOW, NOW_WITH_A_NOTE);
    two.press("] c");
    assert_eq!(marked_lines(&two).len(), 1);

    two.press("space k");
    two.take_until(Buffer::Code, |code| {
        !code.frame().status.contains("to review")
    });

    assert_eq!(marked_lines(&two), Vec::<usize>::new());
    assert!(text(&two).contains("// A note."));
    assert_eq!(changes_left(&two), 0);
}

#[test]
fn space_b_rejects_it_and_u_brings_it_back() {
    let mut two = changed_by_an_agent(FN_NOW, NOW_WITH_A_NOTE);
    let with_the_note = text(&two);
    two.press("] c");

    two.press("space b");
    assert_eq!(text(&two), VERSION_A);
    assert_eq!(changes_left(&two), 0);

    two.press("u");
    assert_eq!(text(&two), with_the_note);
    assert_eq!(status(&two), "undid a reject in fixed_clock.rs");
}

/// The panel has a row for the whole definition. Here only the change that the person points at goes.
#[test]
fn of_two_changes_in_one_function_the_other_stays() {
    let mut two = changed_by_an_agent(
        FN_NOW,
        "fn now(&self) -> SystemTime {\n        // A note.\n        self.time\n        // Another.\n    }",
    );
    assert_eq!(changes_left(&two), 2);
    two.press("] c space b");

    assert!(!text(&two).contains("// A note."));
    assert!(text(&two).contains("// Another."));
    assert_eq!(changes_left(&two), 1);
}

#[test]
fn a_selection_takes_all_that_is_marked_in_it() {
    let mut two = changed_by_an_agent(
        FN_NOW,
        "fn now(&self) -> SystemTime {\n        // A note.\n        self.time\n        // Another.\n    }",
    );
    two.press("] c V j j space b");

    assert_eq!(text(&two), VERSION_A);
    assert_eq!(two.mode(), Some("normal"));
}

#[test]
fn on_a_line_of_the_persons_it_says_so_and_sends_nothing() {
    let mut two = changed_by_an_agent(FN_NOW, NOW_WITH_A_NOTE);
    let sent = two.code.requests_seen().len();

    for keys in ["space k", "space b"] {
        two.press(keys);
        assert_eq!(status(&two), "nothing of an agent here", "{keys}");
    }

    assert_eq!(two.code.requests_seen().len(), sent);
    assert_eq!(changes_left(&two), 1);
}

/// The key was pressed for the text that the person had read, and the agent has written another one there meanwhile.
#[test]
fn a_change_that_became_another_meanwhile_is_left() {
    for keys in ["space k", "space b"] {
        let mut two = changed_by_an_agent(FN_NOW, NOW_WITH_A_NOTE);
        two.press("] c");

        two.press_at_once(keys);
        two.core.agent_replaces(
            A_PATH,
            FN_NOW,
            &NOW_WITH_A_NOTE.replace("A note", "A second note"),
        );
        two.settle();

        assert_eq!(
            status(&two),
            "it changed just now: look again, and press the keys once more",
            "{keys}"
        );
        assert!(text(&two).contains("A second note"), "{keys}");
        assert_eq!(changes_left(&two), 1, "{keys}");
    }
}

#[test]
fn lines_that_were_taken_out_come_back_at_their_mark() {
    let mut two = changed_by_an_agent(FN_AT, "pub fn at(time: SystemTime) -> Self {\n    }");
    assert!(!text(&two).contains("Self { time }"));

    two.press("] c space b");

    assert_eq!(text(&two), VERSION_A);
}

/// To reject all of a new file is to delete it, and no undo brings it back.
#[test]
fn a_file_that_an_agent_made_is_deleted_after_a_question() {
    let mut two = with_a_file_by_an_agent("fn made() {}\n", "fn made() {}");

    two.press("G");
    two.press_at_once("space b y");
    two.settle();
    assert_eq!(
        status(&two),
        "delete made.rs, 1 line? y/n",
        "the y came too soon"
    );
    two.press("n");
    assert_eq!(changes_left(&two), 1);

    two.press("space b y");

    // The review hears of the deletion on another thread than the one that answers, and is told of once it has.
    let review = Arc::clone(&two.core.review);
    two.take_until(Buffer::Code, |_| to_review(&review).groups.is_empty());
    let made = FilePath::new("made.rs").unwrap();
    assert!(file_text(&two.core.workspace, &made).is_err());
}

#[test]
fn a_file_that_an_agent_made_is_kept_where_all_of_it_is_shown() {
    let mut two = with_a_file_by_an_agent("fn made() {}\n", "fn made() {}");
    two.press("G space k");
    assert_eq!(changes_left(&two), 0);
    assert_eq!(two.view(Buffer::Code).blocks()[1].text, "fn made() {}\n");
}

/// Nobody decides on what they cannot see.
#[test]
fn a_new_file_that_is_shown_in_part_is_for_the_panel() {
    for keys in ["space k", "space b"] {
        let mut two = with_a_file_by_an_agent("fn made() {}\n\nfn more() {}\n", "fn more() {}");
        two.press("G");
        two.press(keys);
        assert_eq!(status(&two), "the whole file is new: space r decides on it");
        assert_eq!(changes_left(&two), 1, "{keys}");
    }
}

/// An agent has made `made.rs` with `text`, and its node that begins with `first_line` is below version A.
fn with_a_file_by_an_agent(text: &str, first_line: &str) -> TwoBuffers {
    let mut two = TwoBuffers::over_version_a();
    two.core.agent_makes_a_file("made.rs", text);
    two.core.add_at_the_bottom("made.rs", first_line);
    two.take_until(Buffer::Code, |code| code.blocks().len() == 2);
    two.take_until(Buffer::Code, |code| {
        code.frame().status.contains("to review")
    });
    two
}

/// Three functions on touching lines, below version A in the code: a block for each of those that begin as in `shown`.
/// An agent has changed `one` and `two`, which is one hunk, and the cursor is in the last block.
fn with_a_change_over_two_functions(shown: &[&str]) -> TwoBuffers {
    let core = TestCore::with_version_a();
    core.disk.write("b.rs", THREE_FUNCTIONS);
    let mut two = TwoBuffers::over(core);
    for first_line in shown {
        two.core.add_at_the_bottom("b.rs", first_line);
    }
    two.core
        .agent_replaces("b.rs", ONE, "fn one() -> u8 { 10 }");
    two.core
        .agent_replaces("b.rs", TWO, "fn two() -> u8 { 20 }");
    two.core.wait_until_all_is_told_of("b.rs");
    two.take_until(Buffer::Code, |code| {
        let one = code.blocks().get(1);
        one.is_some_and(|one| one.to_review == [(3, 4)])
    });
    assert_eq!(changes_left(&two), 1);
    two.press("G");
    two
}

const THREE_FUNCTIONS: &str =
    "// Three.\n\nfn one() -> u8 { 1 }\nfn two() -> u8 { 2 }\nfn three() -> u8 { 3 }\n";
const ONE: &str = "fn one() -> u8 { 1 }";
const TWO: &str = "fn two() -> u8 { 2 }";

fn text_of_b(two: &TwoBuffers) -> String {
    let file = FilePath::new("b.rs").unwrap();
    file_text(&two.core.workspace, &file).unwrap().text
}

const BOTH_CHANGED: &str =
    "// Three.\n\nfn one() -> u8 { 10 }\nfn two() -> u8 { 20 }\nfn three() -> u8 { 3 }\n";

#[test]
fn a_change_that_goes_on_where_no_block_shows_it_is_not_kept() {
    let mut two = with_a_change_over_two_functions(&[ONE]);

    two.press("space k");

    assert_eq!(
        status(&two),
        "the change goes on where no block shows it: space r decides on it"
    );
    assert_eq!(changes_left(&two), 1);
    assert_eq!(text_of_b(&two), BOTH_CHANGED);
}

#[test]
fn nor_is_it_taken_back() {
    let mut two = with_a_change_over_two_functions(&[ONE]);

    two.press("space b");

    assert_eq!(
        status(&two),
        "the change goes on where no block shows it: space r decides on it"
    );
    assert_eq!(changes_left(&two), 1);
    assert_eq!(text_of_b(&two), BOTH_CHANGED);
}

#[test]
fn a_change_over_two_blocks_that_are_both_shown_is_decided_on() {
    let mut two = with_a_change_over_two_functions(&[ONE, TWO]);
    two.press("space k");
    assert_eq!(changes_left(&two), 0);
    assert_eq!(text_of_b(&two), BOTH_CHANGED);

    let mut two = with_a_change_over_two_functions(&[ONE, TWO]);
    two.press("space b");
    assert_eq!(changes_left(&two), 0);
    assert_eq!(text_of_b(&two), THREE_FUNCTIONS);
}
