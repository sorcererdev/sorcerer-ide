//! A question or a task that is made on an exchange goes on from its conversation. Where that is gone it begins anew.

mod support;

use sorcerer_ide::documents::commands::close_block::{CloseBlockRequest, close_block};
use sorcerer_ide::documents::commands::move_block::{MoveBlockRequest, move_block};
use sorcerer_ide::documents::main::TestStore;
use sorcerer_ide::documents::{AskingState, BlockNumber, Direction, RoleKind, Shut};
use sorcerer_ide::notes::ToMake::{self, AQuestion, ATask, AText};
use sorcerer_ide::notes::commands::ask_from_code::ask_from_code;
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::tasks::commands::stop_every_task::stop_every_task;
use support::blocks_core::{BlocksCore, OLD_NOTES, notes_document};
use support::task_core::{answers, in_now};

/// What a program prints that was to go on from a conversation that is gone.
const REFUSED: &str = r#"{"type":"result","is_error":true,"errors":["No conversation found"]}
"#;

const NOTES: &str = "above\n- [?] first?\n";

/// The text `above`, and `first?` with its answer `It is fixed.`, as the blocks 1 to 3. The answer came from program 0.
fn with_an_answer() -> BlocksCore {
    let core = BlocksCore::with_old_notes(NOTES);
    core.opens();
    has_the_first_answered(&core);
    core
}

fn has_the_first_answered(core: &BlocksCore) {
    gives(core, 2);
    is_answered(core, 0, "It is fixed.");
}

fn gives(core: &BlocksCore, block: u64) {
    give_block(&core.notes, BlockNumber(block)).unwrap();
}

/// The agent of `program` connects, answers with `words` and is gone, and the notes say so.
fn is_answered(core: &BlocksCore, program: usize, words: &str) {
    core.tasks.connects(program).expect("its ticket is good");
    core.tasks.programs.prints(program, answers(words));
    core.tasks.programs.ends(program);
    core.follows();
    write_answers(&core.notes);
}

/// `program` ends, as the conversation that it was to go on from is gone. Nothing is written yet.
fn is_refused(core: &BlocksCore, program: usize) {
    core.tasks.connects(program).expect("its ticket is good");
    core.tasks.programs.prints(program, REFUSED);
    core.tasks.programs.ends(program);
    core.follows();
}

/// Makes a block with the cursor in `at`, and types `text` in it.
fn makes(core: &BlocksCore, what: ToMake, at: u64, text: &str) -> u64 {
    let at = Some(BlockNumber(at));
    let made = make_here(&core.notes, &MakeHereRequest { at, what }).unwrap();
    let number = made.block.number.0;
    core.types(number, text);
    number
}

/// Makes a question with the cursor in `at`, and gives it.
fn asks_on(core: &BlocksCore, at: u64, text: &str) -> u64 {
    let made = makes(core, AQuestion, at, text);
    gives(core, made);
    made
}

fn moves_up(core: &BlocksCore, block: u64) {
    let request = MoveBlockRequest {
        document: notes_document(),
        block: BlockNumber(block),
        to: Direction::Up,
    };
    move_block(core.documents(), &request).unwrap();
}

fn argument_behind(core: &BlocksCore, program: usize, flag: &str) -> Option<String> {
    let arguments = core.tasks.programs.started()[program].arguments.clone();
    let at = arguments.iter().position(|argument| argument == flag)?;
    arguments.get(at + 1).cloned()
}

/// The conversation that `program` goes on from.
fn goes_on_from(core: &BlocksCore, program: usize) -> Option<String> {
    argument_behind(core, program, "--resume")
}

/// The conversation that is `program`'s own.
fn own(core: &BlocksCore, program: usize) -> Option<String> {
    let own = argument_behind(core, program, "--session-id");
    assert!(own.is_some());
    own
}

fn told(core: &BlocksCore, program: usize) -> String {
    core.tasks.programs.started()[program].input.clone()
}

fn programs_started(core: &BlocksCore) -> usize {
    core.tasks.programs.started().len()
}

fn state(core: &BlocksCore, block: u64) -> AskingState {
    let blocks = core.blocks();
    let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
    match &block.role.as_ref().unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => asking.state.clone(),
        kind => panic!("nobody is asked by {kind:?}"),
    }
}

fn is_at_work(core: &BlocksCore, block: u64) -> bool {
    matches!(state(core, block), AskingState::AtWork { .. })
}

fn assert_begins_anew_with_all_above(core: &BlocksCore, program: usize) {
    assert_eq!(goes_on_from(core, program), None);
    let told = told(core, program);
    assert!(told.contains("You work on one task"), "{told}");
    assert!(told.contains("text:\nabove\n"), "{told}");
}

// --- What goes on, and from where ---

#[test]
fn made_on_a_question_or_its_answer_it_goes_on_in_a_copy() {
    for at in [2, 3] {
        let core = with_an_answer();

        asks_on(&core, at, "and how often?");

        assert_eq!(goes_on_from(&core, 1), own(&core, 0));
        assert_ne!(own(&core, 1), own(&core, 0));
        let told = told(&core, 1);
        assert!(told.starts_with("The person goes on from this"), "{told}");
        assert!(told.ends_with("The question:\nand how often?\n"), "{told}");
    }
}

/// An agent is told what the person changed and wrote since the last answer.
#[test]
fn it_is_told_all_notes_as_they_are_now() {
    let core = with_an_answer();
    let made = makes(&core, AQuestion, 3, "and how often?");
    makes(&core, AText, 2, "only at the start");
    core.types(1, "what stands ");

    gives(&core, made);

    let told = told(&core, 1);
    let notes = "text:\nwhat stands above\n\n\
                 question:\nfirst?\n\nanswer to the question above:\nIt is fixed.\n\n\
                 text:\nonly at the start\n\n\
                 question, which is the one that you are asked:\nand how often?\n";
    assert!(told.contains(notes), "{told}");
}

#[test]
fn the_next_one_goes_on_from_the_nearest_that_is_done() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_answered(&core, 1, "Twice.");

    asks_on(&core, second, "third?");

    assert_eq!(goes_on_from(&core, 2), own(&core, 1));
}

#[test]
fn with_the_second_taken_out_the_third_goes_on_from_the_first() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_answered(&core, 1, "Twice.");
    core.takes_out(second);

    asks_on(&core, 3, "third?");

    assert_eq!(goes_on_from(&core, 2), own(&core, 0));
}

/// The one that is at work is passed over, and nobody waits for it.
#[test]
fn two_to_one_answer_are_at_work_at_once() {
    let core = with_an_answer();

    let second = asks_on(&core, 3, "second?");
    let third = asks_on(&core, second, "third?");

    assert!(is_at_work(&core, second) && is_at_work(&core, third));
    assert_eq!(goes_on_from(&core, 1), own(&core, 0));
    assert_eq!(goes_on_from(&core, 2), own(&core, 0));
}

#[test]
fn a_task_that_goes_on_may_change_and_a_question_may_not() {
    let core = with_an_answer();
    let task = makes(&core, ATask, 3, "then do it");

    gives(&core, task);
    asks_on(&core, 3, "sure?");

    let started = core.tasks.programs.started();
    let may_change = |program: usize| {
        started[program]
            .arguments
            .join(" ")
            .contains("replace_node")
    };
    assert!(may_change(1));
    assert!(!may_change(2));
    assert_eq!(goes_on_from(&core, 1), own(&core, 0));
}

#[test]
fn an_empty_one_that_becomes_a_task_still_goes_on() {
    let core = with_an_answer();
    let empty = makes(&core, AQuestion, 3, "");

    let task = makes(&core, ATask, empty, "then do it");

    assert_eq!(task, empty);
    gives(&core, task);
    assert_eq!(goes_on_from(&core, 1), own(&core, 0));
}

#[test]
fn after_a_restart_it_still_goes_on() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.tasks.core.disk.write(OLD_NOTES, NOTES);
    first.opens();
    has_the_first_answered(&first);
    makes(&first, AQuestion, 3, "second?");

    let next = BlocksCore::not_started(&store);
    for number in 1..=4 {
        let path = format!("blocks/{number}.md");
        let text = first.on_disk(&path).unwrap();
        let path = format!(".sorcerer-ide/{path}");
        next.tasks.core.disk.write(&path, &text);
    }
    next.starts();
    next.opens();
    // What was typed in the block was not saved.
    next.types(4, "second?");
    gives(&next, 4);

    assert_eq!(goes_on_from(&next, 0), own(&first, 0));
}

#[test]
fn with_the_answer_closed_it_goes_on_and_is_told_the_answer() {
    let core = with_an_answer();
    let request = CloseBlockRequest {
        document: notes_document(),
        block: BlockNumber(3),
        shut: Shut::Closed,
    };
    close_block(core.documents(), &request).unwrap();

    asks_on(&core, 2, "second?");

    assert_eq!(goes_on_from(&core, 1), own(&core, 0));
    assert!(told(&core, 1).contains("answer to the question above:\nIt is fixed.\n"));
}

/// Nothing says so but the block itself, wherever it stands.
#[test]
fn once_both_were_moved_it_still_goes_on() {
    let core = with_an_answer();
    let made = makes(&core, AQuestion, 3, "second?");

    moves_up(&core, 3);
    moves_up(&core, made);
    moves_up(&core, made);
    let first_words: Vec<String> = core.shows();
    assert_eq!(first_words[0], "question second?");
    gives(&core, made);

    assert_eq!(goes_on_from(&core, 1), own(&core, 0));
}

#[test]
fn where_the_one_it_was_made_on_failed_it_goes_on_from_the_one_before() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    let taken_up = "{\"type\":\"system\",\"subtype\":\"init\"}\n";
    core.tasks.programs.prints(1, taken_up);
    core.tasks.programs.ends(1);
    core.follows();
    write_answers(&core.notes);
    assert!(matches!(state(&core, second), AskingState::Failed { .. }));

    asks_on(&core, second, "third?");

    assert_eq!(goes_on_from(&core, 2), own(&core, 0));
}

// --- What begins anew ---

#[test]
fn on_a_text_or_from_the_code_it_begins_anew() {
    let core = with_an_answer();
    let text = makes(&core, AText, 3, "another thing");

    asks_on(&core, text, "why?");
    let request = in_now(&core.tasks.core, 44..44, "make now monotonic");
    ask_from_code(&core.notes, &request).unwrap();

    assert_begins_anew_with_all_above(&core, 1);
    assert_eq!(goes_on_from(&core, 2), None);
}

#[test]
fn with_the_one_that_it_was_made_on_taken_out_it_begins_anew() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_answered(&core, 1, "Twice.");
    let third = makes(&core, AQuestion, second, "third?");
    core.takes_out(second);

    gives(&core, third);

    assert_begins_anew_with_all_above(&core, 2);
}

/// The exchange `first?` is beside it, and nothing says that the two are of one matter.
#[test]
fn on_one_that_is_not_sent_and_begins_anew_it_does_too() {
    let core = with_an_answer();
    let open = makes(&core, AQuestion, 1, "not sent");

    asks_on(&core, open, "why?");

    assert_begins_anew_with_all_above(&core, 1);
}

#[test]
fn where_none_above_is_done_it_begins_anew() {
    let at_work = BlocksCore::with_old_notes(NOTES);
    at_work.opens();
    gives(&at_work, 2);
    let failed = BlocksCore::with_old_notes(NOTES);
    failed.opens();
    gives(&failed, 2);
    failed.tasks.programs.ends(0);
    failed.follows();
    write_answers(&failed.notes);

    for core in [at_work, failed] {
        asks_on(&core, 2, "second?");
        assert_begins_anew_with_all_above(&core, 1);
    }
}

/// The notes of an older core do not say in which conversation an answer was given.
#[test]
fn on_an_answer_of_the_old_notes_it_begins_anew() {
    let core = BlocksCore::with_old_notes("above\n- [?x3] first?\n  It is fixed.\n");
    core.opens();

    asks_on(&core, 3, "second?");

    assert_begins_anew_with_all_above(&core, 0);
}

// --- A conversation that is gone ---

/// The person sees a block at work, and then its answer. No failure is shown to them.
#[test]
fn where_the_conversation_is_gone_the_block_is_given_again_with_all_above() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);

    write_answers(&core.notes);

    assert_eq!(programs_started(&core), 3);
    assert_begins_anew_with_all_above(&core, 2);
    assert!(is_at_work(&core, second));
    assert_eq!(core.tasks.now().len(), 2, "the refused one is forgotten");
    is_answered(&core, 2, "Twice.");
    assert!(matches!(state(&core, second), AskingState::Done { .. }));
    let answer = format!("answer/{second} Twice.\n");
    assert_eq!(core.shows().last(), Some(&answer));
}

#[test]
fn it_is_given_again_only_once() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);
    write_answers(&core.notes);

    is_refused(&core, 2);
    write_answers(&core.notes);
    write_answers(&core.notes);

    assert!(matches!(state(&core, second), AskingState::Failed { .. }));
    assert_eq!(programs_started(&core), 3);
}

#[test]
fn one_that_the_person_stopped_is_not_given_again() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");

    core.tasks.stops(2).unwrap();

    core.follows();
    write_answers(&core.notes);

    assert_eq!(state(&core, second), AskingState::Open);
    assert_eq!(programs_started(&core), 2);
}

#[test]
fn with_too_many_at_work_it_says_why_it_was_not_given_again() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);
    for _ in 0..4 {
        core.tasks.gives("another");
    }

    write_answers(&core.notes);

    let AskingState::Failed { why, .. } = state(&core, second) else {
        panic!("it was not given");
    };
    assert_eq!(why, "4 tasks are at work: stop one or wait");
}

#[test]
fn one_that_was_taken_out_is_given_again_once_it_is_back() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    core.takes_out(second);
    is_refused(&core, 1);

    write_answers(&core.notes);
    assert_eq!(programs_started(&core), 2);

    core.undoes().unwrap();
    write_answers(&core.notes);
    assert_eq!(programs_started(&core), 3);
    assert!(is_at_work(&core, second));
}

/// The window shows it at work until it is told of the next one, so a stop can come in between.
#[test]
fn one_that_is_stopped_once_it_was_refused_is_not_given_again() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);

    core.tasks.stops(2).unwrap();
    write_answers(&core.notes);

    assert_eq!(state(&core, second), AskingState::Open);
    assert_eq!(programs_started(&core), 2);
}

/// Nobody can type in it meanwhile.
#[test]
fn it_is_given_again_as_it_was_sent() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);
    assert!(core.try_to_type(second, "half typed ").is_err());

    write_answers(&core.notes);

    let told = told(&core, 2);
    assert!(told.ends_with("The question:\nsecond?\n"), "{told}");
}

/// What was written in the notes since is told, as to any other that is given now.
#[test]
fn one_that_is_given_again_is_told_all_as_it_is_then() {
    let core = with_an_answer();
    asks_on(&core, 3, "second?");
    core.types(1, "what stands ");
    is_refused(&core, 1);

    write_answers(&core.notes);

    let told = told(&core, 2);
    assert!(told.contains("text:\nwhat stands above\n"), "{told}");
}

/// The core ends, and nothing is wrong with the question.
#[test]
fn one_that_is_refused_as_the_core_ends_is_open() {
    let core = with_an_answer();
    let second = asks_on(&core, 3, "second?");
    is_refused(&core, 1);
    stop_every_task(&core.tasks.tasks);

    write_answers(&core.notes);

    assert_eq!(state(&core, second), AskingState::Open);
    assert_eq!(programs_started(&core), 2);
}
