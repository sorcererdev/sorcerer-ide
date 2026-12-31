//! A line of the notes from the key that gives it to the answer below it. No program is started: each test writes what
//! they print.

mod support;

use sorcerer_ide::agents::commands::claim_session::{ClaimSessionRequest, claim_session};
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::queries::may_call::{MayCallRequest, may_call};
use sorcerer_ide::agents::{Claimed, Grant, Permission};
use sorcerer_ide::documents::Place;
use sorcerer_ide::notes::NotesRefusal;
use sorcerer_ide::notes::commands::give_at_code::give_at_code;
use sorcerer_ide::notes::commands::write_ends::write_ends;
use sorcerer_ide::tasks::commands::give_task::{GiveTaskRequest, give_task};
use sorcerer_ide::tasks::{Asked, Noted, State, Task, TasksRefusal};
use sorcerer_ide::tool_server::Tool;
use sorcerer_ide::workspace::queries::unsaved_files::unsaved_files;
use sorcerer_ide::workspace::{Author, Event};
use std::thread;
use support::notes_core::{NOTES, NotesCore, notes_over};
use support::task_core::{TaskCore, answers, at_no_code, in_now};

const QUESTION: &str = "The clock is read twice.\n\n- [?] who reads it?\n  and when?\nMore.\n";

/// What the session of `program` may call, had it every tool before it showed its ticket.
fn may_the_agent_call(core: &NotesCore, program: usize, tool: &str) -> Permission {
    let agents = &core.tasks.agents;
    let may_call = Grant::of(["nodes", "replace_node", "save_file", "remove_blocks"]);
    let session = open_session(agents, &OpenSessionRequest { may_call });
    let ticket = core.tasks.ticket_of(program);
    let claimed = claim_session(agents, &ClaimSessionRequest { session, ticket });
    assert_eq!(claimed, Claimed::Yes);
    may_call_now(core, session, tool)
}

fn may_call_now(
    core: &NotesCore,
    session: sorcerer_ide::workspace::SessionNumber,
    tool: &str,
) -> Permission {
    may_call(&core.tasks.agents, &MayCallRequest { session, tool })
}

#[test]
fn a_question_is_given_with_the_reading_tools_only() {
    let core = NotesCore::with(QUESTION);

    let task = core.gives("who reads it");

    assert_eq!(task.asked, Asked::AnAnswer);
    assert_eq!(task.title, "who reads it?");
    let arguments = core.tasks.programs.started()[0].arguments.join(" ");
    assert!(arguments.contains("mcp__sorcerer__nodes"), "{arguments}");
    assert!(!arguments.contains("replace_node"), "{arguments}");
}

#[test]
fn a_question_may_show_code_and_not_take_any_away() {
    let may = Tool::READING;
    assert!(may.contains(&Tool::Blocks) && may.contains(&Tool::AddBlocks));

    let core = NotesCore::with(QUESTION);
    core.gives("who reads it");
    let started = core.tasks.programs.started();
    assert!(
        started[0]
            .input
            .contains("Show the code that your answer speaks of with `add_blocks`.")
    );
    assert!(!started[0].input.contains("remove_blocks"));
    assert!(!started[0].arguments.join(" ").contains("remove_blocks"));
    let of_the_question = may_the_agent_call(&core, 0, "remove_blocks");
    assert_eq!(of_the_question, Permission::Refused);
}

#[test]
fn a_session_of_a_question_is_refused_replace_node() {
    let core = NotesCore::with("- [?] who reads it?\n- [ ] read it once\n");
    core.gives("who reads it");
    core.gives("read it once");

    let of_the_question = may_the_agent_call(&core, 0, "replace_node");
    let of_the_task = may_the_agent_call(&core, 1, "replace_node");

    assert_eq!(of_the_question, Permission::Refused);
    assert_eq!(of_the_task, Permission::Allowed);
}

#[test]
fn a_ticket_gives_no_tool_that_the_session_did_not_have() {
    let core = NotesCore::with("- [ ] read it once\n");
    core.gives("read it once");
    let session = core.tasks.connects(0).unwrap();
    assert_eq!(
        may_call_now(&core, session, "replace_node"),
        Permission::Refused
    );
}

#[test]
fn the_agent_is_told_the_notes_above_and_no_path() {
    let core = NotesCore::with(QUESTION);
    core.gives("who reads it");

    let told = &core.tasks.programs.started()[0].input;

    assert!(told.starts_with("You work on one task"), "{told}");
    let end = "The person's notes so far, for context only:\nThe clock is read twice.\n\n\
        The question:\nwho reads it?\n  and when?\n";
    assert!(told.ends_with(end), "{told}");
    assert!(told.contains("change no file"), "{told}");
    assert!(!told.contains("notes.md"), "{told}");
    assert!(!told.contains("More."), "{told}");
}

#[test]
fn the_first_line_of_the_notes_is_told_with_nothing_above() {
    let core = NotesCore::with("- [ ] read it once\n");
    core.gives("read it once");
    let told = &core.tasks.programs.started()[0].input;
    assert!(
        told.ends_with("what you did.\n\nThe task:\nread it once\n"),
        "{told}"
    );
}

#[test]
fn of_long_notes_the_last_lines_are_told() {
    let long = "é is a line of eleven\n".repeat(1_000);
    let core = NotesCore::with(&format!("the first\n{long}- [ ] read it once\n"));
    core.gives("read it once");

    let told = &core.tasks.programs.started()[0].input;

    let (_, notes) = told.split_once("context only:\n").unwrap();
    let (notes, _) = notes.split_once("\n\nThe task:").unwrap();
    assert!(
        notes.len() <= 8 * 1024 && notes.len() > 8_000,
        "{}",
        notes.len()
    );
    assert!(notes.lines().all(|line| line == "é is a line of eleven"));
}

#[test]
fn a_plain_line_is_not_given() {
    let core = NotesCore::with(QUESTION);
    assert_eq!(core.try_to_give("The clock"), Err(NotesRefusal::PlainLine));
    assert_eq!(core.try_to_give("and when"), Err(NotesRefusal::PlainLine));
    assert_eq!(core.text(), QUESTION);
    assert_eq!(core.tasks.programs.started().len(), 0);
}

#[test]
fn a_mark_with_no_text_is_not_given() {
    let core = NotesCore::with("- [?] \n");
    let refused = core.try_to_give("[?]");
    let why = TasksRefusal::BadInstruction;
    assert_eq!(refused, Err(NotesRefusal::Tasks(why)));
    assert_eq!(core.text(), "- [?] \n");
}

#[test]
fn a_line_of_the_code_is_not_given() {
    let core = NotesCore::with("- [ ] read it once\n");
    core.tasks.core.disk.write("a.md", "- [ ] of a file\n");
    let added = core
        .tasks
        .core
        .try_to_add("a.md", None, sorcerer_ide::documents::Place::Bottom);
    let refused = core.try_to_give_in(&added.unwrap().block, 0..15);
    assert_eq!(refused, Err(NotesRefusal::NotTheNotes));
}

#[test]
fn the_line_says_given_with_the_task_number() {
    let core = NotesCore::with(QUESTION);

    core.gives("who reads it");

    assert_eq!(core.text(), QUESTION.replace("[?]", "[?~1]"));
    assert_eq!(unsaved_files(&core.tasks.core.workspace), Ok(vec![]));
    let again = core.try_to_give("who reads it");
    assert_eq!(again, Err(NotesRefusal::AtWork { task: 1 }));
    assert_eq!(core.tasks.programs.started().len(), 1);
}

#[test]
fn a_second_press_before_the_window_has_heard_gives_nothing() {
    let core = NotesCore::with("- [ ] read it once\n");
    let as_shown = core.tasks.core.block(1);
    core.try_to_give_in(&as_shown, 0..18).unwrap();
    let again = core.try_to_give_in(&as_shown, 0..18);
    assert_eq!(again, Err(NotesRefusal::AtWork { task: 1 }));
}

#[test]
fn the_answer_is_written_under_its_line_as_the_agent() {
    let core = NotesCore::with(QUESTION);
    core.gives("who reads it");
    let session = core.tasks.connects(0).unwrap();
    let words = "The clock.\n\nIt is \u{1b}read by `now`.\n";
    core.tasks.programs.prints(0, answers(words));
    core.tasks.programs.ends(0);
    write_ends(&core.notes);

    let authors = core.tasks.core.announced.take();
    let authors = authors.iter().filter_map(|event| match event {
        Event::FileChanged { author, .. } => Some(*author),
        _ => None,
    });
    let authors: Vec<Author> = authors.collect();
    assert_eq!(authors, [Author::Person, Author::Session(session)]);
    let expected = "The clock is read twice.\n\n- [?x1] who reads it?\n  and when?\n  The clock.\n  \n  \
        It is read by `now`.\nMore.\n";
    assert_eq!(core.text(), expected);
    assert_eq!(core.tasks.core.disk.read(NOTES).as_deref(), Some(expected));
    write_ends(&core.notes);
    assert_eq!(core.text(), expected, "it is written once");
}

#[test]
fn a_line_that_is_done_is_not_given_again() {
    let core = NotesCore::with("- [?] who reads it?\n");
    core.gives("who reads it");
    core.is_answered(0, "The clock.");
    let done = core.try_to_give("who reads it");
    assert_eq!(done, Err(NotesRefusal::DoneAlready));
}

#[test]
fn an_answer_goes_below_the_last_line_that_has_no_line_end() {
    let core = NotesCore::with("- [?] who reads it?");
    core.gives("who reads it");
    core.is_answered(0, "The clock.");
    assert_eq!(core.text(), "- [?x1] who reads it?\n  The clock.");
}

#[test]
fn a_task_that_ends_is_marked_done() {
    let core = NotesCore::with("- [ ] read it once\n- [ ] and test it\n");
    core.gives("read it once");
    core.gives("and test it");
    core.is_answered(1, "It is tested.");
    assert_eq!(
        core.text(),
        "- [~1] read it once\n- [x2] and test it\n  It is tested.\n"
    );
}

#[test]
fn one_that_fails_says_why_and_can_be_given_again() {
    let core = NotesCore::with("- [ ] read it once\n");
    core.gives("read it once");
    core.tasks.connects(0).unwrap();
    core.ends(0);
    let failed = "- [!1] read it once\n  failed: claude ended with no answer\n";
    assert_eq!(core.text(), failed);

    let again = core.gives("read it once");
    assert_eq!(again.instruction, "read it once");
    assert_eq!(core.text(), failed.replace("!1", "~2"));
}

#[test]
fn a_stopped_one_is_open_again() {
    let core = NotesCore::with("- [?] who reads it?\n");
    core.gives("who reads it");
    core.tasks.stops(1).unwrap();
    core.ends(0);
    assert_eq!(core.text(), "- [?] who reads it?\n");
}

#[test]
fn a_line_edited_meanwhile_still_gets_its_answer() {
    let core = NotesCore::with(QUESTION);
    core.gives("who reads it");
    core.types("The clock is read twice.\n", "One.\nTwo.\n");
    core.types("who reads", "and who reads");
    core.is_answered(0, "The clock.");
    let expected = "One.\nTwo.\n\n- [?x1] and who reads it?\n  and when?\n  The clock.\nMore.\n";
    assert_eq!(core.text(), expected);
}

#[test]
fn a_deleted_line_gets_nothing() {
    let core = NotesCore::with("- [?] who reads it?\nMore.\n");
    core.gives("who reads it");
    core.types("- [?~1] who reads it?\n", "");
    core.is_answered(0, "The clock.");
    assert_eq!(core.text(), "More.\n");
}

#[test]
fn a_given_mark_of_an_earlier_run_is_open() {
    let core = NotesCore::with("- [?~7] who reads it?\n");
    let task = core.gives("who reads it");
    assert_eq!(task.number.0, 1);
    assert_eq!(core.text(), "- [?~1] who reads it?\n");
}

#[test]
fn an_older_line_with_the_same_number_is_opened() {
    let core = NotesCore::with("- [~1] of yesterday\n- [?] who reads it?\n- [?~1] too\n");
    core.gives("who reads it");
    assert_eq!(
        core.text(),
        "- [ ] of yesterday\n- [?~1] who reads it?\n- [?] too\n"
    );
}

#[test]
fn an_undo_after_the_answer_takes_back_what_was_typed_and_not_the_answer() {
    let core = NotesCore::with("- [?] who reads it?\nMore.\n");
    core.types("More.", "Much more.");
    core.gives("who reads it");
    core.is_answered(0, "The clock.");
    core.tasks.core.undo();
    assert_eq!(core.text(), "- [?x1] who reads it?\n  The clock.\nMore.\n");
}

#[test]
fn a_task_that_only_stands_in_the_code_writes_nothing_into_the_notes() {
    let core = NotesCore::with("- [~1] of yesterday\n");
    give_task(
        &core.tasks.tasks,
        &at_the_code(&core, Asked::AChange, "better"),
    )
    .unwrap();
    core.is_answered(0, "It is better.");
    assert_eq!(core.text(), "- [~1] of yesterday\n");
}

/// The request for `instruction` on the first line of `a.md`, which is code here.
fn at_the_code(core: &NotesCore, asked: Asked, instruction: &str) -> GiveTaskRequest {
    core.tasks.core.disk.write("a.md", "some text\n");
    let added = core.tasks.core.try_to_add("a.md", None, Place::Bottom);
    added.unwrap();
    GiveTaskRequest {
        asked,
        ..in_now(&core.tasks.core, 0..4, instruction)
    }
}

fn gives_at_the_code(core: &NotesCore, asked: Asked, instruction: &str) -> Task {
    let request = at_the_code(core, asked, instruction);
    let task = give_at_code(&core.notes, &request).unwrap();
    core.tasks.core.follow();
    task
}

#[test]
fn a_task_given_at_the_code_stands_as_the_last_line_and_gets_its_answer() {
    let core = NotesCore::with("a wish\n");
    let task = gives_at_the_code(&core, Asked::AChange, "make it better");
    assert_eq!((task.number.0, task.noted), (1, Noted::Yes));
    let line = "a wish\n- [~1] make it better  @ a.md:1\n";
    assert_eq!(core.text(), line);
    assert_eq!(core.tasks.core.disk.read(NOTES).as_deref(), Some(line));

    core.is_answered(0, "It is better.");
    assert_eq!(
        core.text(),
        "a wish\n- [x1] make it better  @ a.md:1\n  It is better.\n"
    );
}

#[test]
fn a_question_at_the_code_is_for_the_tools_that_read() {
    let core = NotesCore::with("");
    gives_at_the_code(&core, Asked::AnAnswer, "why so?");
    assert_eq!(core.text(), "\n- [?~1] why so?  @ a.md:1\n");
    assert_eq!(
        may_the_agent_call(&core, 0, "replace_node"),
        Permission::Refused
    );
    let told = core.tasks.programs.started()[0].input.clone();
    assert!(told.contains("- file: a.md"), "{told}");
}

/// Its line has no place behind it, and is as one that the person wrote in the notes.
#[test]
fn what_is_given_at_no_code_stands_in_the_notes_with_no_place() {
    let core = NotesCore::with("a wish\n");
    let task = give_at_code(
        &core.notes,
        &at_no_code(Asked::AChange, "show me the clock"),
    )
    .unwrap();
    core.tasks.core.follow();
    assert_eq!((task.number.0, task.noted), (1, Noted::Yes));
    give_at_code(&core.notes, &at_no_code(Asked::AnAnswer, "why\nso?")).unwrap();
    core.tasks.core.follow();
    let written = "a wish\n- [~1] show me the clock\n- [?~2] why\n  so?\n";
    assert_eq!(core.text(), written);
    assert_eq!(
        may_the_agent_call(&core, 1, "replace_node"),
        Permission::Refused
    );

    core.is_answered(0, "It is there.");
    let written = "a wish\n- [x1] show me the clock\n  It is there.\n- [?~2] why\n  so?\n";
    assert_eq!(core.text(), written);
}

/// Stopped, it is open, and the key that gives a line gives it as any other.
#[test]
fn a_line_that_was_given_at_no_code_is_given_again() {
    let core = NotesCore::with("");
    let task = give_at_code(
        &core.notes,
        &at_no_code(Asked::AChange, "show me the clock"),
    )
    .unwrap();
    core.tasks.core.follow();
    core.tasks.stops(task.number.0).unwrap();
    core.writes_the_ends();
    assert_eq!(core.text(), "\n- [ ] show me the clock\n");

    core.gives("show me");

    assert_eq!(core.text(), "\n- [~2] show me the clock\n");
}

/// The last line of the notes has no line end, and stays the line that it is.
#[test]
fn a_line_goes_below_a_last_line_that_has_no_line_end() {
    let core = NotesCore::with("- [ ] mine");
    gives_at_the_code(&core, Asked::AChange, "yours");
    assert_eq!(core.text(), "- [ ] mine\n- [~1] yours  @ a.md:1\n");
}

/// An answer is written on one thread while a question of the code is on another. Whichever is first, each stands at its own
/// line.
#[test]
fn an_answer_and_a_new_line_at_once_stay_apart() {
    for _ in 0..200 {
        let core = NotesCore::with("- [ ] mine");
        gives_at_the_code(&core, Asked::AnAnswer, "first");
        let second = GiveTaskRequest {
            asked: Asked::AnAnswer,
            ..in_now(&core.tasks.core, 0..4, "second")
        };
        core.tasks.connects(0).unwrap();
        core.tasks.programs.prints(0, answers("It is so."));
        core.tasks.programs.ends(0);

        thread::scope(|threads| {
            threads.spawn(|| write_ends(&core.notes));
            threads.spawn(|| give_at_code(&core.notes, &second).unwrap());
        });

        let written =
            "- [ ] mine\n- [?x1] first  @ a.md:1\n  It is so.\n- [?~2] second  @ a.md:1\n";
        assert_eq!(core.text(), written);
    }
}

#[test]
fn all_the_lines_of_an_instruction_belong_to_one_marked_line() {
    let core = NotesCore::with("");
    let odd = "\n \u{7}\n- [ ] do\u{1b} é this  \r\n- [~1] and that\n\n# so";
    gives_at_the_code(&core, Asked::AChange, odd);
    assert_eq!(
        core.text(),
        "\n- [~1] - [ ] do é this  @ a.md:1\n  - [~1] and that\n  \n  # so\n"
    );
    core.is_answered(0, "Done.");
    assert_eq!(
        core.text(),
        "\n- [x1] - [ ] do é this  @ a.md:1\n  - [~1] and that\n  \n  # so\n  Done.\n"
    );
}

#[test]
fn an_older_line_with_the_number_of_a_task_at_the_code_is_opened() {
    let core = NotesCore::with("- [~1] of yesterday\n");
    gives_at_the_code(&core, Asked::AChange, "better");
    core.is_answered(0, "It is better.");
    assert_eq!(
        core.text(),
        "- [ ] of yesterday\n- [x1] better  @ a.md:1\n  It is better.\n"
    );
}

/// The notes were away from the disk when it was given, and are there again. The line of an earlier run in them has the
/// number of the new task, and gets nothing of it.
#[test]
fn a_task_whose_line_could_not_be_written_works_and_is_answered_nowhere() {
    let core = NotesCore::with("- [~1] of yesterday\n");
    core.tasks.core.disk.delete(NOTES);
    let task = gives_at_the_code(&core, Asked::AChange, "better");
    assert_eq!(task.noted, Noted::No);
    core.tasks.core.disk.write(NOTES, "- [~1] of yesterday\n");
    core.is_answered(0, "It is better.");
    assert_eq!(core.tasks.task(1).state, State::Done);
    assert_eq!(core.text(), "- [~1] of yesterday\n");
}

#[test]
fn where_there_are_no_notes_none_are_made() {
    let tasks = TaskCore::new();
    let notes = notes_over(&tasks);
    let task = give_at_code(&notes, &in_now(&tasks.core, 44..44, "make it better")).unwrap();
    assert_eq!(task.noted, Noted::No);
    assert_eq!(tasks.core.disk.read(NOTES), None);
}

#[test]
fn a_task_that_is_refused_has_no_line() {
    let core = NotesCore::with("a wish\n");
    let request = at_the_code(&core, Asked::AChange, "  ");
    let refused = give_at_code(&core.notes, &request);
    assert_eq!(refused, Err(TasksRefusal::BadInstruction));
    assert_eq!(core.text(), "a wish\n");
}
