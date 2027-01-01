//! What was asked and answered in the notes is kept as it is, and goes as one. All of the notes can be cleared.

mod support;

use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_all_blocks::remove_all_blocks;
use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::notes::ToMake::{self, AQuestion, AText};
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::tasks::TaskNumber;
use sorcerer_ide::tasks::commands::stop_task::stop_task;
use sorcerer_ide::workspace::Author;
use support::blocks_core::{BlocksCore, notes_document};
use support::task_core::answers;

/// The text `above` and the question `first?`, as the blocks 1 and 2.
fn with_a_question() -> BlocksCore {
    let core = BlocksCore::with_old_notes("above\n- [?] first?\n");
    core.opens();
    core
}

/// The same with the answer `It is fixed.` to it, as block 3. It came from program 0.
fn with_an_answer() -> BlocksCore {
    let core = with_a_question();
    gives(&core, 2);
    is_answered(&core, 0, "It is fixed.");
    core
}

fn gives(core: &BlocksCore, block: u64) -> TaskNumber {
    let task = give_block(&core.notes, BlockNumber(block)).unwrap();
    task.number
}

/// The agent of `program` connects, answers with `words` and is gone, and the notes say so.
fn is_answered(core: &BlocksCore, program: usize, words: &str) {
    core.tasks.connects(program).expect("its ticket is good");
    core.tasks.programs.prints(program, answers(words));
    ends(core, program);
}

fn ends(core: &BlocksCore, program: usize) {
    core.tasks.programs.ends(program);
    core.follows();
    write_answers(&core.notes);
}

/// Makes a block with the cursor in `at`, and types `text` in it.
fn makes(core: &BlocksCore, what: ToMake, at: u64, text: &str) -> u64 {
    let at = Some(BlockNumber(at));
    let made = make_here(&core.notes, &MakeHereRequest { at, what }).unwrap();
    let number = made.block.number.0;
    core.types(number, text);
    number
}

fn clears(core: &BlocksCore) {
    remove_all_blocks(core.documents(), &notes_document()).unwrap();
}

/// What the core says to an edit in block `block`.
fn why_not_typed(core: &BlocksCore, block: u64) -> Option<DocumentsRefusal> {
    core.try_to_type(block, "x").err()
}

fn kept(block: u64) -> Option<DocumentsRefusal> {
    let block = BlockNumber(block);
    Some(DocumentsRefusal::KeptAsItIs { block })
}

// --- What is kept as it is ---

#[test]
fn nobody_types_in_what_was_sent_nor_in_an_answer() {
    let core = with_a_question();
    assert_eq!(why_not_typed(&core, 2), None);

    gives(&core, 2);
    assert_eq!(why_not_typed(&core, 2), kept(2), "an agent is at work");

    is_answered(&core, 0, "It is fixed.");
    assert_eq!(why_not_typed(&core, 2), kept(2), "it is answered");
    assert_eq!(why_not_typed(&core, 3), kept(3), "it is an answer");
    assert_eq!(why_not_typed(&core, 1), None, "a text is the person's");
    let expected = [
        "text xabove\n",
        "question xfirst?\n",
        "answer/2 It is fixed.\n",
    ];
    assert_eq!(core.shows(), expected);
}

#[test]
fn what_failed_or_was_stopped_can_be_changed_and_sent_again() {
    let core = with_a_question();
    gives(&core, 2);
    ends(&core, 0);
    assert_eq!(why_not_typed(&core, 2), None, "it failed");

    let task = gives(&core, 2);
    assert_eq!(why_not_typed(&core, 2), kept(2));
    stop_task(&core.tasks.tasks, task).unwrap();
    ends(&core, 1);
    assert_eq!(why_not_typed(&core, 2), None, "it was stopped");
}

/// The newest step is what was typed in the question, and the one before is its making.
#[test]
fn an_undo_leaves_what_was_sent_and_takes_back_what_was_before_it() {
    let core = with_a_question();
    core.types(1, "far ");
    let asked = makes(&core, AQuestion, 1, "which clock?");
    gives(&core, asked);
    let shown = core.shows();
    let expected = [
        "text far above\n",
        "question which clock?",
        "question first?\n",
    ];
    assert_eq!(shown, expected);

    core.undoes().unwrap();

    let expected = ["text above\n", "question which clock?", "question first?\n"];
    assert_eq!(core.shows(), expected);
    assert_eq!(core.undoes(), Err(DocumentsRefusal::NothingToUndo));
    redo(core.documents(), &notes_document(), Author::Person).unwrap();
    assert_eq!(core.shows(), shown);
}

/// What was undone in the question before it was sent is in no step any more, also once its agent was stopped.
#[test]
fn no_undo_types_in_it_what_was_undone_before_it_was_sent() {
    let core = with_a_question();
    core.types(2, "now ");
    core.types(1, "far ");
    core.undoes().unwrap();
    core.undoes().unwrap();
    let task = gives(&core, 2);
    redo(core.documents(), &notes_document(), Author::Person).unwrap();
    assert_eq!(core.shows(), ["text far above\n", "question first?\n"]);
    stop_task(&core.tasks.tasks, task).unwrap();
    ends(&core, 0);

    core.undoes().unwrap();
    assert_eq!(core.shows(), ["text above\n", "question first?\n"]);
    assert_eq!(core.undoes(), Err(DocumentsRefusal::NothingToUndo));
}

// --- What goes as one ---

#[test]
fn a_question_and_its_answer_go_as_one() {
    for taken_out in [2, 3] {
        let core = with_an_answer();
        let before = core.shows();

        core.takes_out(taken_out);
        assert_eq!(core.shows(), ["text above\n"], "{taken_out}");

        core.undoes().unwrap();
        assert_eq!(core.shows(), before, "{taken_out}");
    }
}

/// A follow-up is an exchange of its own, and a text is the person's.
#[test]
fn what_goes_on_from_it_stays_and_so_does_a_text() {
    let core = with_an_answer();
    let second = makes(&core, AQuestion, 3, "second?");
    gives(&core, second);
    is_answered(&core, 1, "Yes.");
    makes(&core, AText, 3, "my own words");
    let before = core.shows();
    let second_answer = format!("answer/{second} Yes.\n");
    let expected = [
        "text above\n",
        "question first?\n",
        "answer/2 It is fixed.\n",
        "text my own words",
        "question second?",
        &second_answer,
    ];
    assert_eq!(before, expected);

    core.takes_out(3);
    let left = [
        "text above\n",
        "text my own words",
        "question second?",
        &second_answer,
    ];
    assert_eq!(core.shows(), left);
    core.undoes().unwrap();
    assert_eq!(core.shows(), before);

    core.takes_out(second);
    assert_eq!(core.shows(), before[..4], "what was before it stays");
}

#[test]
fn a_follow_up_that_an_agent_is_at_work_on_stays() {
    let core = with_an_answer();
    let second = makes(&core, AQuestion, 3, "second?");
    gives(&core, second);
    let before = core.shows();

    core.takes_out(2);
    assert_eq!(core.shows(), ["text above\n", "question second?"]);

    core.undoes().unwrap();
    assert_eq!(core.shows(), before);
}

// --- All of it ---

#[test]
fn the_notes_are_cleared_and_one_undo_brings_all_back() {
    let core = with_an_answer();
    let before = core.shows();

    clears(&core);
    assert!(core.shows().is_empty());

    core.undoes().unwrap();
    assert_eq!(core.shows(), before);
}

#[test]
fn what_an_agent_is_at_work_on_stays_as_the_notes_are_cleared() {
    let core = with_an_answer();
    let asked = makes(&core, AQuestion, 1, "which clock?");
    gives(&core, asked);
    let before = core.shows();

    clears(&core);
    assert_eq!(core.shows(), ["question which clock?"]);

    clears(&core);
    let shown = core.shows();
    assert_eq!(shown.len(), 1, "nothing goes, and that is no step");
    core.undoes().unwrap();
    assert_eq!(core.shows(), before);
}
