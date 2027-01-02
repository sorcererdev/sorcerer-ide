//! Code that the agent of a task changed, shown behind the task: new blocks, blocks of an earlier task that go there, and those
//! that stay where they are.

mod support;

use sorcerer_ide::documents::commands::add_block::AddBlockRequest;
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::commands::note_cursor::note_cursor;
use sorcerer_ide::documents::commands::open_window::open_window;
use sorcerer_ide::documents::commands::show_code_of::{
    CodeToShow, ShowCodeOfRequest, show_code_of,
};
use sorcerer_ide::documents::{
    BlockNumber, BlocksInside, CursorOfAWindow, Direction, DocumentName, DocumentsRefusal, Place,
    Shut,
};
use sorcerer_ide::workspace::queries::file_text::file_text;
use support::document_core::{FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, file};
use support::flat_core::{FlatCore, role_of};
use support::{A_PATH, VERSION_A, held, told};

const FN_AT_RENAMED: &str = "pub fn at(instant: SystemTime) -> Self {";

/// The notes `blocks`, each a file of its own, and version A on the disk.
fn notes(blocks: &str) -> FlatCore {
    let notes = FlatCore::of(blocks);
    notes.core.disk.write(A_PATH, VERSION_A);
    notes
}

/// Shows the nodes of version A with these first lines as what `of` changed, or the whole file for `file`.
fn shows_as_of(notes: &FlatCore, of: u64, first_lines: &[&str]) {
    let code = first_lines.iter().map(|first_line| CodeToShow {
        file: file(A_PATH),
        node: (*first_line != "file").then(|| held(notes.core.node(A_PATH, first_line).id)),
    });
    try_to_show(notes, of, code.collect()).unwrap();
}

fn try_to_show(notes: &FlatCore, of: u64, code: Vec<CodeToShow>) -> Result<(), DocumentsRefusal> {
    let request = ShowCodeOfRequest {
        document: DocumentName::main(),
        of: BlockNumber(of),
        code,
    };
    show_code_of(&notes.core.documents, &request)
}

/// A person puts the node of version A with this first line below `behind`.
fn a_person_puts(notes: &FlatCore, behind: u64, first_line: &str) {
    let request = MakeBlockRequest {
        add: AddBlockRequest {
            document: DocumentName::main(),
            file: file(A_PATH),
            node: Some(held(notes.core.node(A_PATH, first_line).id)),
            at: None,
            place: Place::Behind(BlockNumber(behind)),
        },
        role: role_of("code"),
        made_by: MadeBy::ThePerson,
        inside: BlocksInside::AreInTheWay,
    };
    make_block(&notes.core.documents, &request).unwrap();
}

/// A window whose cursor is in block `number`.
fn has_the_cursor_in(notes: &FlatCore, number: u64) {
    let window = open_window(&notes.core.documents, &DocumentName::main());
    let cursor = CursorOfAWindow::In(BlockNumber(number));
    note_cursor(&notes.core.documents, &DocumentName::main(), window, cursor).unwrap();
}

#[test]
fn two_definitions_are_closed_behind_the_answer() {
    let notes = notes("text task answer/2 text");

    shows_as_of(&notes, 2, &[FN_AT, FN_NOW]);

    let shown = [
        "1 text",
        "2 task",
        "3 answer/2",
        "5 code/2 -",
        "6 code/2 -",
        "4 text",
    ];
    assert_eq!(notes.words(), shown);
    assert_eq!(
        notes.lists_told(),
        [(vec![1, 2, 3, 5, 6, 4], vec![5, 6])],
        "one list, with both in full"
    );
    let text = &notes.core.block(6).text;
    assert!(text.trim_start().starts_with(FN_NOW), "{text}");
}

#[test]
fn with_no_answer_it_is_behind_the_task() {
    let notes = notes("task text");

    shows_as_of(&notes, 1, &[FN_NOW]);

    assert_eq!(notes.words(), ["1 task", "3 code/1 -", "2 text"]);
}

#[test]
fn what_an_earlier_task_changed_too_goes_to_the_later_one() {
    let notes = notes("task answer/1 task");
    shows_as_of(&notes, 1, &[FN_AT, FN_NOW]);

    shows_as_of(&notes, 3, &[FN_NOW]);

    let shown = ["1 task", "2 answer/1", "4 code/1 -", "3 task", "5 code/3 -"];
    assert_eq!(notes.words(), shown);
}

/// It goes behind what came there before it, and is closed again.
#[test]
fn new_ones_and_those_that_go_there_are_in_the_order_given() {
    let notes = notes("task task");
    shows_as_of(&notes, 1, &[FN_NOW]);
    notes.shuts(3, Shut::Open).unwrap();

    shows_as_of(&notes, 2, &[FN_AT, FN_NOW]);

    assert_eq!(
        notes.words(),
        ["1 task", "2 task", "4 code/2 -", "3 code/2 -"]
    );
}

/// The code left the earlier exchange after that was moved. The undo of the move takes no code back.
#[test]
fn the_undo_of_an_earlier_move_leaves_the_code_with_the_later_task() {
    for cursor_was_in in [1, 2, 5, 6] {
        let notes = notes("task answer/1 text task");
        shows_as_of(&notes, 1, &[FN_AT, FN_NOW]);
        notes
            .core
            .try_to_move(cursor_was_in, Direction::Down)
            .unwrap();

        shows_as_of(&notes, 4, &[FN_NOW]);
        let goes_to = if cursor_was_in == 6 { 1 } else { cursor_was_in };
        assert_turned(&notes.core.undo(), &[goes_to], &[]);

        let shown = [
            "1 task",
            "2 answer/1",
            "5 code/1 -",
            "3 text",
            "4 task",
            "6 code/4 -",
        ];
        assert_eq!(notes.words(), shown, "{cursor_was_in}");
        notes.core.redo();
        let moved = [
            "3 text",
            "1 task",
            "2 answer/1",
            "5 code/1 -",
            "4 task",
            "6 code/4 -",
        ];
        assert_eq!(notes.words(), moved, "{cursor_was_in}");
    }
}

#[test]
fn it_stays_where_it_is_while_a_cursor_is_in_it() {
    let notes = notes("task task");
    shows_as_of(&notes, 1, &[FN_NOW]);
    notes.shuts(3, Shut::Open).unwrap();
    has_the_cursor_in(&notes, 3);
    told(&notes.core.documents);

    shows_as_of(&notes, 2, &[FN_NOW]);

    assert_eq!(notes.words(), ["1 task", "3 code/1", "2 task"]);
    assert_eq!(told(&notes.core.documents), []);
}

#[test]
fn it_stays_while_a_window_has_not_told_where_its_cursor_is() {
    let notes = notes("task task");
    shows_as_of(&notes, 1, &[FN_NOW]);
    open_window(&notes.core.documents, &DocumentName::main());

    shows_as_of(&notes, 2, &[FN_NOW]);

    assert_eq!(notes.words()[1], "3 code/1 -");
}

/// A file or an `impl` around the `fn` of an earlier task takes nothing away, and no line is shown twice.
#[test]
fn one_around_the_code_of_an_earlier_task_is_not_shown() {
    for around in [IMPL_CLOCK, "file"] {
        let notes = notes("task task");
        shows_as_of(&notes, 1, &[FN_NOW]);
        let before = notes.words();

        shows_as_of(&notes, 2, &[around]);

        assert_eq!(notes.words(), before);
    }
}

#[test]
fn one_inside_the_code_of_an_earlier_task_leaves_that_there() {
    let notes = notes("task task");
    shows_as_of(&notes, 1, &[IMPL_CLOCK]);
    let before = notes.words();

    shows_as_of(&notes, 2, &[FN_NOW]);

    assert_eq!(notes.words(), before);
}

#[test]
fn a_whole_file_that_two_tasks_changed_goes_to_the_later_one() {
    let notes = notes("task task");
    shows_as_of(&notes, 1, &["file"]);

    shows_as_of(&notes, 2, &["file"]);

    assert_eq!(notes.words(), ["1 task", "2 task", "3 code/2 -"]);
}

/// No agent brought it there: it is what the person wants to read beside their text.
#[test]
fn code_that_a_person_put_there_stays() {
    let notes = notes("text task");
    a_person_puts(&notes, 1, FN_NOW);
    told(&notes.core.documents);

    shows_as_of(&notes, 2, &[FN_NOW]);

    assert_eq!(notes.words(), ["1 text", "3 code", "2 task"]);
    assert_eq!(told(&notes.core.documents), []);
}

/// The person had it open, and its agent was given the task once more.
#[test]
fn code_that_is_there_already_changes_nothing() {
    let notes = notes("task text");
    shows_as_of(&notes, 1, &[FN_NOW]);
    notes.shuts(3, Shut::Open).unwrap();
    told(&notes.core.documents);

    shows_as_of(&notes, 1, &[FN_NOW]);

    assert_eq!(notes.words(), ["1 task", "3 code/1", "2 text"]);
    assert_eq!(told(&notes.core.documents), []);
}

/// The file changed since the node was read, or it is gone.
#[test]
fn what_cannot_be_shown_is_left_out() {
    let notes = notes("task");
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

    try_to_show(&notes, 1, code.clone()).unwrap();
    assert_eq!(notes.words(), ["1 task", "2 code/1 -"]);

    try_to_show(&notes, 1, code[..2].to_vec()).unwrap();
    assert_eq!(notes.words().len(), 2);
}

#[test]
fn for_a_task_that_is_not_there_it_is_refused() {
    let block = BlockNumber(9);
    let refused = try_to_show(&notes("task"), 9, Vec::new());
    assert_eq!(refused, Err(DocumentsRefusal::NoSuchBlock { block }));
}

/// The next undo is about what the person typed, and no file is changed.
#[test]
fn it_is_no_step_of_the_history() {
    let notes = notes("task text");
    notes.core.type_in(2, 0..0, "typed ");

    shows_as_of(&notes, 1, &[FN_NOW]);
    notes.core.undo();

    assert_eq!(notes.core.block(2).text, "2\n");
    assert_eq!(notes.words().len(), 3);
    let text = file_text(&notes.core.workspace, &file(A_PATH))
        .unwrap()
        .text;
    assert_eq!(text, VERSION_A);
}
