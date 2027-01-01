//! Exchanges: a question or a task, its answer and the code that it changed are always in one piece, and go as one (part 4 of
//! the design "Flat notes").

mod support;

use sorcerer_ide::documents::commands::make_block::MadeBy;
use sorcerer_ide::documents::{BlockNumber, Place};
use support::document_core::{Core, FN_AT, FN_NOW, file};
use support::flat_core::{FlatCore, path_of};
use support::{A_PATH, VERSION_A};

#[track_caller]
fn assert_shows(blocks: &str, order: &[u64]) {
    assert_eq!(FlatCore::of(blocks).shows(), order, "{blocks}");
}

// --- In one piece ---

#[test]
fn an_answer_comes_right_behind_its_question() {
    assert_shows("text question text answer/2", &[1, 2, 4, 3]);
}

#[test]
fn the_code_comes_behind_the_answer() {
    assert_shows("task code/1 text code/1 answer/1", &[1, 5, 2, 4, 3]);
}

#[test]
fn two_exchanges_that_were_mixed_come_apart() {
    assert_shows("question task answer/1 code/2 answer/2", &[1, 3, 2, 5, 4]);
}

#[test]
fn what_is_in_one_piece_stays_as_it_is() {
    assert_shows(
        "text question answer/2 text task code/5",
        &[1, 2, 3, 4, 5, 6],
    );
}

#[test]
fn a_block_whose_question_is_not_there_stays_where_it_is() {
    assert_shows("text answer question answer/9 text", &[1, 2, 3, 4, 5]);
}

/// No core writes that. No block is lost by it.
#[test]
fn a_block_that_is_of_no_question_stays_where_it_is() {
    assert_shows("answer/1 text code/2 answer/3", &[1, 2, 3, 4]);
}

// --- What goes as one ---

const NOTES: &str = "text question answer/2 task answer/4 code/4 code/4 text";

#[test]
fn a_question_a_task_and_an_answer_go_with_the_whole_exchange() {
    for (taken_out, left) in [
        (1, &[2, 3, 4, 5, 6, 7, 8][..]),
        (2, &[1, 4, 5, 6, 7, 8]),
        (3, &[1, 4, 5, 6, 7, 8]),
        (4, &[1, 2, 3, 8]),
        (5, &[1, 2, 3, 8]),
        (6, &[1, 2, 3, 4, 5, 7, 8]),
    ] {
        let notes = FlatCore::of(NOTES);

        notes.core.take_out(taken_out);

        assert_eq!(notes.shows(), left, "{taken_out}");
        assert_eq!(notes.lists_told().len(), 1, "one list is told");
        notes.core.undo();
        assert_eq!(notes.shows(), [1, 2, 3, 4, 5, 6, 7, 8]);
        notes.core.redo();
        assert_eq!(notes.shows(), left, "{taken_out}");
        notes.core.undo();
        assert!(notes.core.try_to_undo().is_err(), "it is one step");
    }
}

/// One that was taken out by itself before is not brought back by the undo of the other.
#[test]
fn what_was_away_before_stays_away() {
    let notes = FlatCore::of("task code/1 code/1");
    notes.core.take_out(2);
    notes.core.take_out(1);

    notes.core.undo();
    assert_eq!(notes.shows(), [1, 3]);
    notes.core.undo();
    assert_eq!(notes.shows(), [1, 2, 3]);
}

/// An answer comes by itself to the question that a person made. Left alone it would be an answer to nothing.
#[test]
fn the_undo_of_a_made_question_takes_its_answer_too() {
    let notes = FlatCore::of("text text");
    let behind_the_first = Place::Behind(BlockNumber(1));
    let asked = notes.makes("question", behind_the_first, MadeBy::ThePerson);
    notes.is_answered(asked);
    assert_eq!(notes.shows(), [1, 3, 4, 2]);

    for _ in 0..2 {
        notes.core.undo();
        assert_eq!(notes.shows(), [1, 2]);
        notes.core.redo();
        assert_eq!(notes.shows(), [1, 3, 4, 2]);
    }
}

#[test]
fn a_redo_takes_out_what_came_meanwhile_too() {
    let notes = FlatCore::of("question text");
    notes.core.take_out(1);
    notes.core.undo();
    notes.is_answered(1);

    notes.core.redo();
    assert_eq!(notes.shows(), [2]);
    notes.core.undo();
    assert_eq!(notes.shows(), [1, 3, 2]);
}

/// Its text is there, and is saved.
#[test]
fn what_went_with_it_is_saved_with_the_rest() {
    let notes = FlatCore::of("question answer text");
    notes.core.type_in(1, 0..0, "more ");
    notes.core.take_out(1);

    assert_eq!(notes.core.space_w(), [path_of(1)]);
    assert_eq!(notes.core.text(&path_of(1)), "more 1\n");
}

#[test]
fn what_an_agent_is_at_work_on_stays_as_all_goes() {
    let notes = FlatCore::of("text question~ task~ code/3 question answer/5");

    notes.core.take_all_out();

    assert_eq!(notes.shows(), [2, 3, 4]);
    notes.core.undo();
    assert_eq!(notes.shows(), [1, 2, 3, 4, 5, 6]);
}

/// The blocks of the code buffer have no role, and each stands alone.
#[test]
fn a_block_of_the_code_goes_alone() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_AT);
    core.add(A_PATH, FN_NOW);

    core.take_out(1);

    assert_eq!(core.order(), [2]);
    assert!(core.text(file(A_PATH).as_str()).contains("fn at"));
}
