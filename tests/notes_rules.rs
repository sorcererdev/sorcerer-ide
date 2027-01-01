//! What was asked and answered in the notes is kept as it is, and goes as one. All of the notes can be cleared.

mod support;

use sorcerer_ide::documents::commands::redo::redo;
use sorcerer_ide::documents::commands::remove_all_blocks::remove_all_blocks;
use sorcerer_ide::documents::{BlockNumber, DocumentsRefusal};
use sorcerer_ide::notes::ToMake::{self, ANote, AQuestion};
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::tasks::TaskNumber;
use sorcerer_ide::tasks::commands::stop_task::stop_task;
use sorcerer_ide::workspace::Author;
use support::blocks_core::{BlocksCore, notes_document};
use support::task_core::answers;

/// The note `above` and the question `first?`, as the blocks 1 and 2.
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
    assert_eq!(why_not_typed(&core, 1), None, "a note is the person's");
    assert_eq!(
        core.shows(),
        [
            "note 0 xabove\n",
            "question 0 xfirst?\n",
            "answer 1 It is fixed.\n"
        ]
    );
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
    assert_eq!(
        shown,
        [
            "note 0 far above\n",
            "question 1 which clock?",
            "question 0 first?\n"
        ]
    );

    core.undoes().unwrap();

    assert_eq!(
        core.shows(),
        [
            "note 0 above\n",
            "question 1 which clock?",
            "question 0 first?\n"
        ]
    );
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
    assert_eq!(core.shows(), ["note 0 far above\n", "question 0 first?\n"]);
    stop_task(&core.tasks.tasks, task).unwrap();
    ends(&core, 0);

    core.undoes().unwrap();
    assert_eq!(core.shows(), ["note 0 above\n", "question 0 first?\n"]);
    assert_eq!(core.undoes(), Err(DocumentsRefusal::NothingToUndo));
}

// --- What goes as one ---

#[test]
fn a_question_and_its_answer_go_as_one() {
    for taken_out in [2, 3] {
        let core = with_an_answer();
        let before = core.shows();

        core.takes_out(taken_out);
        assert_eq!(core.shows(), ["note 0 above\n"], "{taken_out}");

        core.undoes().unwrap();
        assert_eq!(core.shows(), before, "{taken_out}");
    }
}

/// A note that the person wrote about it is theirs, and a question that begins anew is another exchange.
#[test]
fn what_goes_on_from_it_goes_too_and_a_note_stays() {
    let core = with_an_answer();
    let second = makes(&core, AQuestion, 3, "second?");
    gives(&core, second);
    is_answered(&core, 1, "Yes.");
    makes(&core, ANote, 3, "my own words");
    let other = makes(&core, AQuestion, 1, "another?");
    let before = core.shows();
    assert_eq!(
        before,
        [
            "note 0 above\n",
            "question 1 another?",
            "question 0 first?\n",
            "answer 1 It is fixed.\n",
            "note 0 my own words",
            "question 0 second?",
            "answer 1 Yes.\n",
        ]
    );

    core.takes_out(3);
    let left = [
        "note 0 above\n",
        "question 1 another?",
        "note 0 my own words",
    ];
    assert_eq!(core.shows(), left);
    core.undoes().unwrap();
    assert_eq!(core.shows(), before);

    core.takes_out(second);
    assert_eq!(core.shows(), before[..5], "what was before it stays");
    core.undoes().unwrap();
    core.takes_out(other);
    assert_eq!(core.shows().len(), before.len() - 1);
}

#[test]
fn a_follow_up_that_an_agent_is_at_work_on_stays() {
    let core = with_an_answer();
    let second = makes(&core, AQuestion, 3, "second?");
    gives(&core, second);
    let before = core.shows();

    core.takes_out(2);
    assert_eq!(core.shows(), ["note 0 above\n", "question 0 second?"]);

    core.undoes().unwrap();
    assert_eq!(core.shows(), before);
}

/// Each new question on the first answer stands above those asked on it before, which did not go on from it.
#[test]
fn what_was_asked_before_it_stays_as_one_put_in_between_goes() {
    let core = with_an_answer();
    let earlier = makes(&core, AQuestion, 3, "earlier?");
    gives(&core, earlier);
    is_answered(&core, 1, "Yes.");
    let before = core.shows();

    core.tasks.clock.forward(60);
    let between = makes(&core, AQuestion, 3, "between?");
    core.takes_out(between);
    assert_eq!(core.shows(), before, "it was not sent");
    core.undoes().unwrap();

    gives(&core, between);
    is_answered(&core, 2, "No.");
    core.takes_out(between);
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
    let question = ["note 0 above\n", "question 1 which clock?"];
    assert_eq!(core.shows(), question, "with the note that it is under");

    clears(&core);
    assert_eq!(core.shows(), question, "nothing goes, and that is no step");
    core.undoes().unwrap();
    assert_eq!(core.shows(), before);
}
