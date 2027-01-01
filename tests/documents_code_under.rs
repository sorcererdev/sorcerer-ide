//! Code that is shown under a block, as what the agent of a task changed is: new blocks, blocks that go there, and those that
//! stay where they are.

mod support;

use sorcerer_ide::documents::commands::note_cursor::note_cursor;
use sorcerer_ide::documents::commands::open_window::open_window;
use sorcerer_ide::documents::commands::set_role::{SetRoleRequest, set_role};
use sorcerer_ide::documents::commands::show_code_under::{
    CodeToShow, ShowCodeUnderRequest, show_code_under,
};
use sorcerer_ide::documents::queries::every_block::every_block;
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockListed, BlockNumber, CursorOfAWindow, DocumentEvent,
    DocumentName, DocumentsRefusal, Fold, RoleKind, ShownOrAway,
};
use sorcerer_ide::workspace::queries::file_text::file_text;
use std::time::SystemTime;
use support::document_core::{FN_AT, FN_NOW, IMPL_CLOCK, file};
use support::tree_core::TreeCore;
use support::{A_PATH, VERSION_A, held, told};

const FN_AT_RENAMED: &str = "pub fn at(instant: SystemTime) -> Self {";

/// The notes of `tree`, each a file of its own, and version A on the disk.
fn notes(tree: &str) -> TreeCore {
    let notes = TreeCore::of(tree);
    notes.core.disk.write(A_PATH, VERSION_A);
    notes
}

/// Shows the nodes of version A with these first lines under the note `letter`, or the whole file for `file`.
fn shows_under(notes: &TreeCore, letter: char, first_lines: &[&str]) {
    shows_under_block(notes, notes.number(letter), first_lines);
}

fn shows_under_block(notes: &TreeCore, under: BlockNumber, first_lines: &[&str]) {
    let code = first_lines.iter().map(|first_line| CodeToShow {
        file: file(A_PATH),
        node: (*first_line != "file").then(|| held(notes.core.node(A_PATH, first_line).id)),
    });
    try_to_show(notes, under, code.collect()).unwrap();
}

/// Has the note `letter` be something else, as deep as it is.
fn is_now(notes: &TreeCore, letter: char, kind: RoleKind) {
    let request = SetRoleRequest {
        document: DocumentName::main(),
        block: notes.number(letter),
        kind,
    };
    set_role(&notes.core.documents, &request).unwrap();
}

fn asking(state: AskingState) -> Asking {
    Asking {
        state,
        place: None,
        begins: Begins::Anew,
        changed: 0,
        sent: None,
    }
}

fn try_to_show(
    notes: &TreeCore,
    under: BlockNumber,
    code: Vec<CodeToShow>,
) -> Result<(), DocumentsRefusal> {
    let request = ShowCodeUnderRequest {
        document: DocumentName::main(),
        under,
        code,
    };
    show_code_under(&notes.core.documents, &request)
}

fn listed(notes: &TreeCore) -> Vec<BlockListed> {
    let every = every_block(&notes.core.documents, &DocumentName::main()).unwrap();
    let shown = every.into_iter();
    shown
        .filter(|block| block.is == ShownOrAway::Shown)
        .collect()
}

/// Each block, those that are folded away too, as its number, its depth and its file, such as `3 1 a.txt`.
fn all(notes: &TreeCore) -> Vec<String> {
    let blocks = listed(notes).into_iter();
    blocks
        .map(|block| {
            let name = block.file.as_str().rsplit('/').next().unwrap();
            format!("{} {} {name}", block.number, block.role.unwrap().depth)
        })
        .collect()
}

/// The blocks in sight, as their numbers.
fn in_sight(notes: &TreeCore) -> Vec<u64> {
    notes.core.order()
}

fn fold_of(notes: &TreeCore, letter: char) -> Fold {
    let number = notes.number(letter).0;
    notes.core.block(number).fold
}

/// A window whose cursor is in block `number`.
fn has_the_cursor_in(notes: &TreeCore, number: u64) {
    let window = open_window(&notes.core.documents, &DocumentName::main());
    let cursor = CursorOfAWindow::In(BlockNumber(number));
    note_cursor(&notes.core.documents, &DocumentName::main(), window, cursor).unwrap();
}

#[test]
fn two_definitions_are_code_one_deeper_and_folded_away() {
    let notes = notes("a(b) c");

    shows_under(&notes, 'b', &[FN_AT, FN_NOW]);

    assert_eq!(
        all(&notes),
        [
            "1 0 a.txt",
            "2 1 b.txt",
            "4 2 fixed_clock.rs",
            "5 2 fixed_clock.rs",
            "3 0 c.txt"
        ]
    );
    assert_eq!(in_sight(&notes), [1, 2, 3]);
    assert_eq!(fold_of(&notes, 'b'), Fold::Folded);
    let code = listed(&notes).into_iter().skip(2).take(2);
    assert!(
        code.into_iter()
            .all(|it| it.role.unwrap().kind == RoleKind::Code)
    );
}

#[test]
fn one_list_is_told_with_the_folded_block_in_full() {
    let notes = notes("a b");

    shows_under(&notes, 'a', &[FN_AT, FN_NOW]);

    assert_eq!(notes.lists_told(), [("ab".to_string(), "a".to_string())]);
}

/// The first is opened, so that it can be seen what it has.
#[test]
fn the_text_is_that_of_the_definition() {
    let notes = notes("a");
    shows_under(&notes, 'a', &[FN_NOW]);

    notes.folds('a', Fold::Open).unwrap();

    let text = &notes.core.block(2).text;
    assert!(text.trim_start().starts_with(FN_NOW), "{text}");
}

#[test]
fn what_an_earlier_task_changed_too_goes_to_the_later_one() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &[FN_AT, FN_NOW]);

    shows_under(&notes, 'b', &[FN_NOW]);

    assert_eq!(
        all(&notes),
        [
            "1 0 a.txt",
            "3 1 fixed_clock.rs",
            "2 0 b.txt",
            "4 1 fixed_clock.rs"
        ]
    );
    assert_eq!(in_sight(&notes), [1, 2]);
}

/// It goes behind what came there before it.
#[test]
fn new_ones_and_those_that_go_there_are_in_the_order_given() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &[FN_NOW]);

    shows_under(&notes, 'b', &[FN_AT, FN_NOW]);

    let under_b = ["2 0 b.txt", "4 1 fixed_clock.rs", "3 1 fixed_clock.rs"];
    assert_eq!(all(&notes)[1..], under_b);
}

#[test]
fn it_stays_where_it_is_while_a_cursor_is_in_it() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &[FN_NOW]);
    notes.folds('a', Fold::Open).unwrap();
    has_the_cursor_in(&notes, 3);
    told(&notes.core.documents);

    shows_under(&notes, 'b', &[FN_NOW]);

    assert_eq!(in_sight(&notes), [1, 3, 2]);
    assert_eq!(fold_of(&notes, 'b'), Fold::Open, "nothing came there");
    assert_eq!(told(&notes.core.documents), []);
}

#[test]
fn it_stays_while_a_window_has_not_told_where_its_cursor_is() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &[FN_NOW]);
    open_window(&notes.core.documents, &DocumentName::main());

    shows_under(&notes, 'b', &[FN_NOW]);

    assert_eq!(all(&notes)[1], "3 1 fixed_clock.rs");
}

/// The one with the cursor was under it before, so no fold closes over the cursor.
#[test]
fn a_block_stays_open_while_a_cursor_is_under_it() {
    let notes = notes("a(b) c");
    has_the_cursor_in(&notes, 2);

    shows_under(&notes, 'a', &[FN_NOW]);

    assert_eq!(in_sight(&notes), [1, 2, 4, 3]);
}

#[test]
fn a_cursor_in_the_block_itself_or_elsewhere_keeps_no_fold_open() {
    for cursor_in in [1, 2] {
        let notes = notes("a b");
        has_the_cursor_in(&notes, cursor_in);

        shows_under(&notes, 'a', &[FN_NOW]);

        assert_eq!(in_sight(&notes), [1, 2]);
    }
}

/// A task without an answer has the code under itself, and the person may have notes there.
#[test]
fn a_note_that_was_under_the_block_stays_in_sight() {
    let notes = notes("a(b) c");

    shows_under(&notes, 'a', &[FN_NOW]);

    assert_eq!(in_sight(&notes), [1, 2, 4, 3]);
    assert_eq!(fold_of(&notes, 'a'), Fold::Open);
}

#[test]
fn a_block_with_code_alone_is_folded_again_as_more_comes() {
    let notes = notes("a b");
    shows_under(&notes, 'a', &[FN_NOW]);
    notes.folds('a', Fold::Open).unwrap();

    shows_under(&notes, 'a', &[FN_AT]);

    assert_eq!(all(&notes).len(), 4);
    assert_eq!(in_sight(&notes), [1, 2]);
}

/// A file or an `impl` around the `fn` of an earlier task takes nothing away, and no line is shown twice.
#[test]
fn one_around_the_code_of_an_earlier_task_is_not_shown() {
    for around in [IMPL_CLOCK, "file"] {
        let notes = notes("a b");
        shows_under(&notes, 'a', &[FN_NOW]);
        let before = all(&notes);

        shows_under(&notes, 'b', &[around]);

        assert_eq!(all(&notes), before);
        assert_eq!(fold_of(&notes, 'b'), Fold::Open);
    }
}

#[test]
fn one_inside_the_code_of_an_earlier_task_leaves_that_there() {
    let notes = notes("a b");
    shows_under(&notes, 'a', &[IMPL_CLOCK]);
    let before = all(&notes);

    shows_under(&notes, 'b', &[FN_NOW]);

    assert_eq!(all(&notes), before);
}

#[test]
fn a_whole_file_that_two_tasks_changed_goes_to_the_later_one() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &["file"]);

    shows_under(&notes, 'b', &["file"]);

    assert_eq!(all(&notes)[2], "3 1 fixed_clock.rs");
}

/// No agent brought it there: it is what the person has to read beside their note, or sends with their task.
#[test]
fn code_that_a_person_put_there_stays() {
    let open = RoleKind::Task(asking(AskingState::Open));
    for under in [RoleKind::Note, open] {
        let notes = notes("a b");
        is_now(&notes, 'a', under);
        shows_under(&notes, 'a', &[FN_NOW]);
        let before = all(&notes);
        told(&notes.core.documents);

        shows_under(&notes, 'b', &[FN_NOW]);

        assert_eq!(all(&notes), before);
        assert_eq!(fold_of(&notes, 'b'), Fold::Open, "nothing came there");
        assert_eq!(told(&notes.core.documents), []);
    }
}

/// Code that stands under other code is under what that code is under only by way of it.
#[test]
fn code_under_other_code_stays_there() {
    let notes = notes("a b");
    is_now(&notes, 'a', RoleKind::Answer);
    shows_under(&notes, 'a', &[FN_AT]);
    shows_under_block(&notes, BlockNumber(3), &[FN_NOW]);
    let before = all(&notes);

    shows_under(&notes, 'b', &[FN_NOW]);

    assert_eq!(all(&notes), before);
}

/// Where a task said nothing, what it changed is under the task itself.
#[test]
fn what_is_under_a_task_that_was_given_goes_to_the_later_one() {
    let since = SystemTime::UNIX_EPOCH;
    let done = AskingState::Done {
        at: None,
        conversation: None,
    };
    let failed = AskingState::Failed {
        at: None,
        why: "the agent ended".to_string(),
    };
    for state in [AskingState::AtWork { since }, done, failed] {
        let notes = notes("a b");
        is_now(&notes, 'a', RoleKind::Task(asking(state)));
        shows_under(&notes, 'a', &[FN_NOW]);

        shows_under(&notes, 'b', &[FN_NOW]);

        assert_eq!(all(&notes)[1..], ["2 0 b.txt", "3 1 fixed_clock.rs"]);
    }
}

/// The person had it open, and its agent was given the task once more.
#[test]
fn code_that_is_there_already_changes_nothing() {
    let notes = notes("a b");
    shows_under(&notes, 'a', &[FN_NOW]);
    notes.folds('a', Fold::Open).unwrap();
    told(&notes.core.documents);

    shows_under(&notes, 'a', &[FN_NOW]);

    assert_eq!(in_sight(&notes), [1, 3, 2]);
    assert_eq!(told(&notes.core.documents), []);
}

/// The file changed since the node was read, or it is gone.
#[test]
fn what_cannot_be_shown_is_left_out() {
    let notes = notes("a");
    let at = notes.core.node(A_PATH, FN_AT).id;
    let now = notes.core.node(A_PATH, FN_NOW).id;
    notes.core.agent_replaces(
        A_PATH,
        FN_AT,
        &format!("{FN_AT_RENAMED}\n        todo!()\n    }}"),
    );
    let code = vec![
        CodeToShow {
            file: file("src/not_there.rs"),
            node: None,
        },
        CodeToShow {
            file: file(A_PATH),
            node: Some(held(at)),
        },
        CodeToShow {
            file: file(A_PATH),
            node: Some(held(now)),
        },
    ];

    try_to_show(&notes, BlockNumber(1), code.clone()).unwrap();
    assert_eq!(all(&notes), ["1 0 a.txt", "2 1 fixed_clock.rs"]);

    try_to_show(&notes, BlockNumber(1), code[..2].to_vec()).unwrap();
    assert_eq!(all(&notes).len(), 2);
}

#[test]
fn under_a_block_that_is_not_there_it_is_refused() {
    let block = BlockNumber(9);
    let refused = try_to_show(&notes("a"), block, Vec::new());
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchBlock { block }));
}

/// The next undo is about what the person typed, and no file is changed.
#[test]
fn it_is_no_step_of_the_history() {
    let notes = notes("a b");
    notes.core.type_in(2, 0..0, "typed ");

    shows_under(&notes, 'a', &[FN_NOW]);
    notes.core.undo();

    assert_eq!(notes.core.block(2).text, "b\n");
    assert_eq!(all(&notes).len(), 3);
    let text = file_text(&notes.core.workspace, &file(A_PATH))
        .unwrap()
        .text;
    assert_eq!(text, VERSION_A);
}

/// Opened later, a window is given what came there in full.
#[test]
fn a_fold_that_opens_gives_what_came_there() {
    let notes = notes("a b");
    shows_under(&notes, 'a', &[FN_NOW]);
    told(&notes.core.documents);

    notes.folds('a', Fold::Open).unwrap();

    let events = told(&notes.core.documents);
    let [DocumentEvent::BlocksChanged { blocks, .. }] = &events[..] else {
        panic!("{events:?}");
    };
    let in_full: Vec<u64> = blocks.iter().map(|block| block.number.0).collect();
    assert_eq!(in_full, [1, 3]);
}
