//! A question or a task of the notes is given to an agent, and what becomes of it is written there.

mod support;

use std::thread;
use std::time::{Duration, SystemTime};

use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::queries::may_call::{MayCallRequest, may_call};
use sorcerer_ide::agents::{Claimed, Grant, Permission};
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::{AskingState, BlockNumber, PlaceAsked, RoleKind, Sent};
use sorcerer_ide::notes::commands::ask_from_code::ask_from_code;
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::notes::{NotesRefusal, ToMake};
use sorcerer_ide::tasks::{Asked, Noted, Task, TasksRefusal};
use sorcerer_ide::workspace::{Author, SessionNumber};
use support::A_PATH;
use support::blocks_core::{BlocksCore, notes_document};
use support::document_core::file;
use support::task_core::{answers, at_no_code, in_now};

fn opened(old: &str) -> BlocksCore {
    let core = BlocksCore::with_old_notes(old);
    core.opens();
    core
}

fn gives(core: &BlocksCore, block: u64) -> Task {
    give_block(&core.notes, BlockNumber(block)).unwrap()
}

fn refusal(core: &BlocksCore, block: u64) -> NotesRefusal {
    give_block(&core.notes, BlockNumber(block)).unwrap_err()
}

/// The agent of `program` connects, answers with `words` and is gone. Nothing is written yet.
fn answered(core: &BlocksCore, program: usize, words: &str) {
    core.tasks.connects(program).unwrap();
    core.tasks.programs.prints(program, answers(words));
    core.tasks.programs.ends(program);
    core.follows();
}

fn state(core: &BlocksCore, block: u64) -> AskingState {
    let blocks = core.blocks();
    let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
    match &block.role.as_ref().unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => asking.state.clone(),
        kind => panic!("nobody is asked by {kind:?}"),
    }
}

/// The instruction that the program `program` was started with.
fn told(core: &BlocksCore, program: usize) -> String {
    core.tasks.programs.started()[program].input.clone()
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

#[test]
fn a_question_is_given_and_says_so() {
    let core = opened("the clock\n- [?] which clock?\n- [ ] later\n");

    let task = gives(&core, 2);

    assert_eq!(task.noted, Noted::In(BlockNumber(2)));
    assert_eq!(state(&core, 2), AskingState::AtWork { since: at(1_000) });
    assert_eq!(
        core.shows(),
        [
            "text the clock\n",
            "question which clock?\n",
            "task later\n"
        ]
    );
    let told = told(&core, 0);
    let notes = "text:\nthe clock\n\n\
                 question, which is the one that you are asked:\nwhich clock?\n\n\
                 task:\nlater\n\nThe code buffer, in full:\n\ncode, ";
    assert!(told.contains(notes), "{told}");
    assert!(
        told.ends_with("\n\nThe question:\nwhich clock?\n\n"),
        "{told}"
    );
    assert!(!told.contains("at no code"), "{told}");
    assert!(told.contains("so change no file"));
}

#[test]
fn a_task_is_given_with_the_tools_that_change() {
    let core = opened("- [ ] read it once\n");

    gives(&core, 1);

    assert!(told(&core, 0).contains("The task:\nread it once\n"));
}

#[test]
fn a_question_is_given_with_the_reading_tools_only() {
    let core = opened("- [?] who reads it?\n");

    let task = gives(&core, 1);

    assert_eq!(task.asked, Asked::AnAnswer);
    assert_eq!(task.title, "who reads it?");
    let started = core.tasks.programs.started();
    let arguments = started[0].arguments.join(" ");
    assert!(arguments.contains("mcp__sorcerer__nodes"), "{arguments}");
    assert!(!arguments.contains("replace_node"), "{arguments}");
    let shows_none = "Put no code in the person's buffer with `add_blocks`, unless the question asks you to show";
    assert!(started[0].input.contains(shows_none));
}

/// The session of the agent of `program`, which had every tool before it showed its ticket.
fn of_the_agent(core: &BlocksCore, program: usize) -> SessionNumber {
    let agents = &core.tasks.agents;
    let may_call = Grant::of(["nodes", "replace_node", "save_file", "remove_blocks"]);
    let session = open_session(agents, &OpenSessionRequest { may_call });
    let ticket = core.tasks.ticket_of(program);
    let claimed = claim_session(agents, &ClaimSessionRequest { session, ticket });
    assert_eq!(claimed, Claimed::Yes);
    session
}

#[test]
fn the_session_of_a_question_changes_nothing() {
    let core = opened("- [?] who reads it?\n- [ ] read it once\n");
    gives(&core, 1);
    gives(&core, 2);

    let of_the_question = of_the_agent(&core, 0);
    let of_the_task = of_the_agent(&core, 1);

    let may = |session, tool| may_call(&core.tasks.agents, &MayCallRequest { session, tool });
    assert_eq!(may(of_the_question, "nodes"), Permission::Allowed);
    assert_eq!(may(of_the_question, "replace_node"), Permission::Refused);
    assert_eq!(may(of_the_question, "remove_blocks"), Permission::Refused);
    assert_eq!(may(of_the_task, "replace_node"), Permission::Allowed);
}

#[test]
fn a_ticket_gives_no_tool_that_the_session_did_not_have() {
    let core = opened("- [ ] read it once\n");
    gives(&core, 1);
    let session = core.tasks.connects(0).unwrap();

    let tool = "replace_node";
    let may = may_call(&core.tasks.agents, &MayCallRequest { session, tool });

    assert_eq!(may, Permission::Refused);
}

#[test]
fn what_was_typed_is_given_and_saved() {
    let core = opened("- [?] \n");
    core.types(1, "which clock?");

    gives(&core, 1);

    assert!(told(&core, 0).contains("The question:\nwhich clock?\n"));
    assert_eq!(core.on_disk("blocks/1.md").as_deref(), Some("which clock?"));
}

#[test]
fn what_asks_for_nothing_is_refused() {
    let core = opened("one\n- [?x1] two?\n  Two.\n- [?] \n");

    assert_eq!(refusal(&core, 1), NotesRefusal::AsksForNothing);
    assert_eq!(refusal(&core, 2), NotesRefusal::DoneAlready);
    assert_eq!(refusal(&core, 3), NotesRefusal::AsksForNothing);
    let empty = NotesRefusal::Tasks(TasksRefusal::BadInstruction);
    assert_eq!(refusal(&core, 4), empty);
    assert_eq!(state(&core, 4), AskingState::Open);
    assert!(matches!(refusal(&core, 9), NotesRefusal::Documents(_)));
}

#[test]
fn a_second_press_starts_no_second_agent() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);

    assert_eq!(refusal(&core, 1), NotesRefusal::AtWork { task: 1 });
    assert_eq!(core.tasks.now().len(), 1);
}

#[test]
fn long_notes_are_told_in_full() {
    let long = |letter: &str| format!("{}\n", letter.repeat(99)).repeat(200);
    let old = format!("{}- [?] now?\n- [ ] later\n", long("a"));
    let core = opened(&old);

    gives(&core, 2);

    let told = told(&core, 0);
    assert!(told.contains(&format!("text:\n{}\nquestion,", long("a"))));
    assert!(told.contains("task:\nlater\n"));
}

/// The bytes of all that the program of `program` was given.
fn sent(core: &BlocksCore, program: usize, seconds: u64) -> Option<Sent> {
    Some(Sent {
        bytes: told(core, program).len(),
        at: at(seconds),
    })
}

fn sent_of(core: &BlocksCore, block: u64) -> Option<Sent> {
    let blocks = core.blocks();
    let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
    match &block.role.as_ref().unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => asking.sent,
        kind => panic!("nobody is asked by {kind:?}"),
    }
}

#[test]
fn how_much_was_sent_is_on_the_block_also_after_the_end() {
    let core = opened("the clock\n- [?] which clock?\n");
    assert_eq!(sent_of(&core, 2), None);

    gives(&core, 2);
    assert_eq!(sent_of(&core, 2), sent(&core, 0, 1_000));

    core.tasks.clock.forward(60);
    answered(&core, 0, "The fixed one.");
    write_answers(&core.notes);
    assert!(matches!(state(&core, 2), AskingState::Done { .. }));
    assert_eq!(sent_of(&core, 2), sent(&core, 0, 1_000));
}

#[test]
fn what_is_given_again_says_how_much_was_sent_then() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);
    core.tasks.programs.ends(0);
    core.follows();
    write_answers(&core.notes);
    core.types(1, "of these two, ");
    core.tasks.clock.forward(60);

    gives(&core, 1);

    assert_eq!(sent_of(&core, 1), sent(&core, 1, 1_060));
}

#[test]
fn an_answer_is_a_block_below_its_question() {
    let core = opened("- [?] which clock?\n- [ ] later\n");
    gives(&core, 1);
    core.tasks.clock.forward(60);

    answered(&core, 0, "  The fixed one.  \n\n\u{1b}It never moves.\n");
    write_answers(&core.notes);

    let answer = "answer/1 The fixed one.\n\nIt never moves.\n";
    assert_eq!(
        core.shows(),
        ["question which clock?\n", answer, "task later\n"]
    );
    let conversation = core.tasks.task(1).conversation;
    assert!(conversation.is_some());
    assert_eq!(
        state(&core, 1),
        AskingState::Done {
            at: Some(at(1_060)),
            conversation,
        }
    );
    assert_eq!(
        core.on_disk("blocks/3.md").as_deref(),
        Some("The fixed one.\n\nIt never moves.\n")
    );
    assert!(core.undoes().is_err(), "an answer is no step");
}

/// The person writes on while the agent works.
#[test]
fn an_answer_comes_above_a_text_that_was_made_meanwhile() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);
    let request = MakeHereRequest {
        at: Some(BlockNumber(1)),
        what: ToMake::AText,
    };
    make_here(&core.notes, &request).unwrap();
    core.types(2, "meanwhile\n");

    answered(&core, 0, "The fixed one.\n");
    write_answers(&core.notes);

    let expected = [
        "question which clock?\n",
        "answer/1 The fixed one.\n",
        "text meanwhile\n",
    ];
    assert_eq!(core.shows(), expected);
}

/// It is called after each piece of news, also where that is of another task.
#[test]
fn an_answer_is_written_once() {
    let core = opened("one\n- [?] which clock?\n");
    gives(&core, 2);
    answered(&core, 0, "First.");
    write_answers(&core.notes);
    write_answers(&core.notes);

    let shown = ["text one\n", "question which clock?\n", "answer/2 First.\n"];
    assert_eq!(core.shows(), shown);
}

#[test]
fn an_agent_that_said_nothing_leaves_no_block() {
    let core = opened("- [ ] do it\n");
    gives(&core, 1);

    answered(&core, 0, "  \n");
    write_answers(&core.notes);

    assert_eq!(core.shows(), ["task do it\n"]);
}

#[test]
fn a_failed_one_says_why_and_can_be_given_again() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);
    core.tasks.connects(0).unwrap();
    core.tasks.programs.ends(0);
    core.follows();

    // The end of the first is written by the press, and not for the second.
    gives(&core, 1);
    assert_eq!(state(&core, 1), AskingState::AtWork { since: at(1_000) });

    answered(&core, 1, "The fixed one.");
    write_answers(&core.notes);
    assert_eq!(core.shows().len(), 2);
}

#[test]
fn the_reason_of_a_failure_is_on_its_block() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);

    core.tasks.connects(0).unwrap();
    core.tasks.programs.ends(0);
    core.follows();
    write_answers(&core.notes);

    let why = "claude ended with no answer".to_string();
    let at = Some(at(1_000));
    assert_eq!(state(&core, 1), AskingState::Failed { at, why });
}

#[test]
fn a_stopped_one_is_open() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);

    core.tasks.stops(1).unwrap();
    core.tasks.programs.ends(0);
    core.follows();
    write_answers(&core.notes);

    assert_eq!(state(&core, 1), AskingState::Open);
    assert_eq!(core.shows().len(), 1);
}

#[test]
fn a_question_that_was_taken_out_is_answered_once_it_is_back() {
    let core = opened("- [?] which clock?\n- [ ] later\n");
    gives(&core, 1);
    core.takes_out(1);
    answered(&core, 0, "The fixed one.");
    write_answers(&core.notes);
    assert_eq!(core.shows(), ["task later\n"]);

    core.undoes().unwrap();
    write_answers(&core.notes);

    assert_eq!(core.shows()[1], "answer/1 The fixed one.\n");
    assert!(matches!(state(&core, 1), AskingState::Done { .. }));
}

#[test]
fn a_question_that_was_forgotten_is_answered_nowhere() {
    let core = opened("- [?] which clock?\n- [ ] later\n");
    gives(&core, 1);
    core.takes_out(1);
    core.types(2, "much ");
    save_document(core.documents(), &notes_document(), Author::Person).unwrap();

    answered(&core, 0, "The fixed one.");
    write_answers(&core.notes);

    assert_eq!(core.tasks.now()[0].words, "The fixed one.");
    assert_eq!(core.shows().len(), 1);
}

/// 20 newer tasks ended, and the first is kept no longer.
#[test]
fn a_question_whose_task_is_gone_is_open_again() {
    let core = opened("- [?] which clock?\n- [ ] later\n");
    gives(&core, 1);
    core.takes_out(1);
    answered(&core, 0, "The fixed one.");
    for program in 1..=20 {
        core.tasks.gives("another");
        answered(&core, program, "Done.");
    }

    core.undoes().unwrap();
    write_answers(&core.notes);

    assert_eq!(state(&core, 1), AskingState::Open);
}

#[test]
fn what_was_asked_at_the_code_stands_at_the_end_with_its_place() {
    let core = opened("one\n");

    let request = in_now(&core.tasks.core, 44..44, "make now monotonic");
    let task = ask_from_code(&core.notes, &request).unwrap();

    assert_eq!(task.noted, Noted::In(BlockNumber(2)));
    assert_eq!(core.shows(), ["text one\n", "task make now monotonic\n"]);
    let role = core.blocks()[1].role.clone().unwrap();
    let RoleKind::Task(asking) = role.kind else {
        panic!("it is a task");
    };
    let place = PlaceAsked {
        file: file(A_PATH),
        lines: (35, 37),
    };
    assert_eq!(asking.place, Some(place));
    assert!(core.undoes().is_err(), "it is no step");
    answered(&core, 0, "Done.");
    write_answers(&core.notes);
    assert_eq!(core.shows()[2], "answer/2 Done.\n");
}

#[test]
fn old_notes_that_no_window_opened_become_blocks_first() {
    let core = BlocksCore::with_old_notes("one\n");

    let request = at_no_code(sorcerer_ide::tasks::Asked::AnAnswer, "why?");
    ask_from_code(&core.notes, &request).unwrap();

    assert_eq!(core.shows(), ["text one\n", "question why?\n"]);
}

#[test]
fn what_is_asked_in_the_code_begins_the_notes() {
    let core = BlocksCore::new();

    let request = at_no_code(sorcerer_ide::tasks::Asked::AnAnswer, "why?");
    let task = ask_from_code(&core.notes, &request).unwrap();

    assert_eq!(task.noted, Noted::In(BlockNumber(1)));
    assert_eq!(core.shows(), ["question why?\n"]);
    assert_eq!(core.on_disk(".gitignore").as_deref(), Some("*\n"));
    answered(&core, 0, "It is so.");
    write_answers(&core.notes);
    assert_eq!(core.shows()[1], "answer/1 It is so.\n");
}

#[test]
fn what_is_asked_at_the_code_is_told_its_place_and_all_that_the_person_has() {
    let core = opened("one\n- [?] why?\n");

    let request = in_now(&core.tasks.core, 44..44, "make now monotonic");
    ask_from_code(&core.notes, &request).unwrap();

    let told = told(&core, 0);
    assert!(told.contains("text:\none\n\nquestion:\nwhy?\n"), "{told}");
    assert!(told.contains("The code buffer, in full:"), "{told}");
    let place = format!("\n\nWhere the task was given:\n- file: {A_PATH}\n- lines: 35-37\n");
    assert!(told.contains(&place), "{told}");
    assert_eq!(sent_of(&core, 3), sent(&core, 0, 1_000));
}

#[test]
fn before_the_notes_were_opened_the_code_alone_is_told() {
    let core = BlocksCore::with_old_notes("one\n");

    let request = at_no_code(Asked::AnAnswer, "why?");
    ask_from_code(&core.notes, &request).unwrap();

    let told = told(&core, 0);
    assert!(told.contains("The code buffer, in full:"), "{told}");
    assert!(!told.contains("The notes"), "{told}");
    assert_eq!(core.shows().len(), 2);
}

/// The start page is there where the buffer shows nothing.
#[test]
fn with_nothing_to_see_an_agent_is_told_that_it_was_asked_at_no_code() {
    let core = BlocksCore::new();
    core.tasks.core.take_all_out();

    let request = at_no_code(Asked::AnAnswer, "why?");
    ask_from_code(&core.notes, &request).unwrap();

    let told = told(&core, 0);
    assert!(told.contains("- at no code: the person's buffer showed none\n"));
}

#[test]
fn two_threads_write_one_answer() {
    let core = opened("- [?] which clock?\n");
    gives(&core, 1);
    answered(&core, 0, "The fixed one.");

    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| write_answers(&core.notes));
        }
    });

    assert_eq!(core.shows().len(), 2);
}
