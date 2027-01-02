//! The tasks that a person gives to agents: from the place and the instruction to the end of the program. No program is
//! started: each test writes what they print.

mod support;

use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use sorcerer_ide::agents::commands::close_session::{CloseSessionRequest, close_session};
use sorcerer_ide::agents::queries::name_of_session::name_of_session;
use sorcerer_ide::agents::{NotStarted, StopHow, WhyFailed};
use sorcerer_ide::documents::DocumentsRefusal;
use sorcerer_ide::review::commands::follow_changes::follow_changes;
use sorcerer_ide::review::queries::to_review::to_review;
use sorcerer_ide::tasks::commands::end_news::end_news;
use sorcerer_ide::tasks::commands::forget_task::forget_task;
use sorcerer_ide::tasks::commands::give_task::{GiveTaskRequest, give_task};
use sorcerer_ide::tasks::commands::stop_every_task::stop_every_task;
use sorcerer_ide::tasks::commands::stop_task::stop_task;
use sorcerer_ide::tasks::commands::wait_for_news::wait_for_news;
use sorcerer_ide::tasks::queries::tasks_now::tasks_now;
use sorcerer_ide::tasks::{Asked, State, TaskNumber, TasksRefusal, Why};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::{Author, FilePath, TextEdit, TimeOfTheVersion, short_id};
use support::task_core::{TaskCore, answers, at_no_code, calls, connects, in_now, says};
use support::{A_PATH, VERSION_A, review_over};

const NODES: &str = "mcp__sorcerer__nodes";

/// What the person has in the editor, as the notes write it.
const SEEN: &str = "What the person has.\n\nThe notes, in full:\n\nanswer:\nIt is fixed.\n";

fn working(tool: Option<&str>) -> State {
    let tool = tool.map(str::to_string);
    State::Working { tool }
}

fn failed(why: WhyFailed) -> State {
    State::Failed(Why::TheProgram(why))
}

#[test]
fn a_task_that_works_and_is_done() {
    let core = TaskCore::new();
    let given = core.gives("make now monotonic");

    assert_eq!(given.number, TaskNumber(1));
    assert_eq!(given.title, "make now monotonic");
    assert_eq!(given.place.as_ref().unwrap().lines, (35, 37));
    assert_eq!(given.given_at, UNIX_EPOCH + Duration::from_secs(1_000));
    assert_eq!((&given.state, given.session), (&State::Starting, None));
    assert_eq!(core.now(), [given]);

    let session = core.connects(0);
    core.programs.prints(0, says("I look at it."));
    let task = core.task(1);
    assert_eq!((task.state, task.session), (working(None), session));
    assert_eq!(task.words, "I look at it.");
    core.programs.prints(0, calls(NODES) + &says("Now I know."));
    assert_eq!(core.task(1).state, working(Some("nodes")));

    core.programs.prints(0, answers("It is monotonic now."));
    assert_eq!(core.task(1).state, working(Some("nodes")), "it still runs");
    core.programs.ends(0);
    let task = core.task(1);
    assert_eq!((task.state, task.session), (State::Done, session));
    assert_eq!(task.words, "It is monotonic now.");
}

#[test]
fn what_the_agent_is_told() {
    let core = TaskCore::new();
    core.gives("/clear \"it\"\n--now");
    let line_36 = core.core.block(2).text.find("self.time").unwrap();
    let selected = in_now(&core.core, line_36..line_36 + 9, "x");
    give_task(&core.tasks, &selected).unwrap();

    let told: Vec<String> = core
        .programs
        .started()
        .into_iter()
        .map(|it| it.input)
        .collect();
    let definition = core.task(1).place.unwrap().definition.unwrap();
    let node = short_id(&definition.node);
    let place = format!("- file: {A_PATH}\n- lines: 35-37\n- definition: fn now, node {node}\n");
    assert!(told[0].starts_with("You work on one task"), "{}", told[0]);
    let how_to_find = "find code with `search` and `find`";
    assert!(told[0].contains(how_to_find), "{}", told[0]);
    for tool in ["`blocks`", "`add_blocks` offers code"] {
        assert!(told[0].contains(tool), "{}", told[0]);
    }
    assert!(!told[0].contains("`remove_blocks`"), "it is refused");
    let end = format!("{place}\nThe task:\n/clear \"it\"\n--now\n");
    assert!(told[0].ends_with(&end), "{}", told[0]);
    let lines = "- lines: 36-36, which the person selected\n";
    assert!(told[1].contains(lines), "{}", told[1]);
    assert!(!told[0].contains("SystemTime {"), "no code is sent");
}

#[test]
fn what_an_agent_is_told_that_goes_on() {
    let core = TaskCore::new();
    let first = core.gives("x").conversation.unwrap();
    for asked in [Asked::AChange, Asked::AnAnswer] {
        let request = GiveTaskRequest {
            goes_on_from: Some(first.clone()),
            seen: SEEN.to_string(),
            ..at_no_code(asked, "/clear")
        };
        give_task(&core.tasks, &request).unwrap();
    }

    let started = core.programs.started();
    for program in &started[1..] {
        let from = ["--resume".to_string(), first.to_string()];
        assert!(program.arguments.windows(2).any(|two| two == from));
        let told = &program.input;
        assert!(told.starts_with("The person goes on from this"), "{told}");
        assert!(told.contains("The code may have changed since"), "{told}");
        assert!(!told.contains("You work on one task"), "{told}");
        assert!(told.contains(&format!("\n\n{SEEN}\nThe ")), "{told}");
        assert!(!told.contains("at no code"), "{told}");
    }
    assert!(started[1].input.contains("Change files only through"));
    assert!(started[1].input.ends_with("\n\nThe task:\n/clear\n"));
    assert!(started[2].input.contains("so change no file"));
    assert!(started[2].input.ends_with("\n\nThe question:\n/clear\n"));
}

/// What the person has is long, so the place stands right above the task.
#[test]
fn what_the_person_has_is_told_above_the_place() {
    let core = TaskCore::new();
    let request = GiveTaskRequest {
        seen: SEEN.to_string(),
        ..in_now(&core.core, 44..44, "make now monotonic")
    };
    let given = give_task(&core.tasks, &request).unwrap();

    let told = &core.programs.started()[0].input;
    let place = format!("\n\n{SEEN}\nWhere the task was given:\n- file: {A_PATH}\n");
    assert!(told.contains(&place), "{told}");
    assert!(told.ends_with("\n\nThe task:\nmake now monotonic\n"));
    assert_eq!(given.told_bytes, told.len());
}

#[test]
fn an_agent_is_told_what_all_that_is_for() {
    let core = TaskCore::new();
    core.gives("x");

    let told = &core.programs.started()[0].input;

    assert!(
        told.contains("It is for context and asks for nothing by itself"),
        "{told}"
    );
    assert!(
        told.contains("read code with these tools before you change it"),
        "{told}"
    );
}

#[test]
fn where_the_file_does_not_parse_only_the_lines_are_told() {
    let core = TaskCore::new();
    let at = core.core.block(2).text.find("self").unwrap();
    core.core.type_in(2, at..at, "(");
    core.gives("close it");
    let told = &core.programs.started()[0].input;
    let place = format!("- file: {A_PATH}\n- lines: 36-36\n\nThe task:\n");
    assert!(told.contains(&place), "{told}");
}

#[test]
fn an_instruction_is_not_empty_and_not_too_long() {
    let core = TaskCore::new();
    for bad in ["", " \n\t ", &"é".repeat(2_049)] {
        assert_eq!(core.try_to_give(bad), Err(TasksRefusal::BadInstruction));
    }
    core.gives(&"é".repeat(2_048));
    assert_eq!(core.task(1).title, "é".repeat(64));
    let title = core.gives("\n \u{7}\n  a\u{1b}[31m b\t \nc").title;
    assert_eq!(title, "a[31m b");
}

#[test]
fn a_question_is_the_last_words() {
    let core = TaskCore::new();
    core.gives("add a test");
    core.connects(0);
    let question = "I added one.\nShould `now` have one too?";
    core.programs.prints(0, says("Hm.") + &answers(question));
    core.programs.ends(0);
    assert_eq!(core.task(1).words, question);

    core.gives("say much");
    core.programs
        .prints(1, says(&"é".repeat(5_000)) + &says("  "));
    assert_eq!(core.task(2).words, "é".repeat(4_096));
}

#[test]
fn a_fifth_is_refused() {
    let core = TaskCore::new();
    for _ in 0..4 {
        core.gives("x");
    }
    assert_eq!(core.try_to_give("x"), Err(TasksRefusal::TooMany));
    assert_eq!(core.now().len(), 4);

    core.programs.ends(2);
    core.gives("x");
    assert_eq!(core.try_to_give("x"), Err(TasksRefusal::TooMany));
}

#[test]
fn a_missing_program_leaves_no_task() {
    let core = TaskCore::new();
    for _ in 0..5 {
        core.programs.refuse_the_next(NotStarted::NotFound);
        let refused = core.try_to_give("x");
        assert_eq!(refused, Err(NotStarted::NotFound.into()));
    }
    assert_eq!(core.now(), []);
    // All four slots are free.
    for _ in 0..4 {
        core.gives("x");
    }
}

/// The tickets are counted in tests, so the first one of two cores is the same.
#[test]
fn the_ticket_of_a_refused_start_is_no_good() {
    let that_starts = TaskCore::new();
    that_starts.gives("x");
    let first_ticket = that_starts.ticket_of(0);

    let core = TaskCore::new();
    core.programs.refuse_the_next(NotStarted::NotFound);
    core.try_to_give("x").unwrap_err();

    assert_eq!(connects(&core.agents, first_ticket.clone()), None);
    assert!(connects(&that_starts.agents, first_ticket).is_some());
}

#[test]
fn a_place_that_is_gone_starts_nothing() {
    let core = TaskCore::new();
    let mut request = in_now(&core.core, 44..44, "x");
    let block = sorcerer_ide::documents::BlockNumber(9);
    request.place.as_mut().unwrap().block = block;
    let refused = give_task(&core.tasks, &request);
    let no_block = DocumentsRefusal::NoSuchBlock { block };
    assert_eq!(refused, Err(no_block.into()));
    assert_eq!(core.programs.started(), []);
}

/// The buffer is empty, so there is no block to name. The agent is told that, and works as any other.
#[test]
fn a_task_at_no_code_is_given_and_told_so() {
    let core = TaskCore::new();
    let request = at_no_code(Asked::AChange, "show me the clock");
    let given = give_task(&core.tasks, &request).unwrap();

    assert_eq!((given.number, given.place), (TaskNumber(1), None));
    let told = &core.programs.started()[0].input;
    let end = "Where the task was given:\n- at no code: the person's buffer showed none\n\nThe task:\nshow me the clock\n";
    assert!(told.ends_with(end), "{told}");
    assert!(!told.contains("- file: "), "{told}");

    core.connects(0);
    core.programs.prints(0, answers("It is there."));
    core.programs.ends(0);
    assert_eq!(core.task(1).state, State::Done);
}

/// The person stops it before the start of its program has returned. No lock is held during the start, or this would hang.
#[test]
fn stopped_while_it_starts() {
    let core = TaskCore::new();
    let tasks = Arc::clone(&core.tasks);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sees = Arc::clone(&seen);
    core.programs.while_the_next_starts(move || {
        *sees.lock().unwrap() = tasks_now(&tasks);
        stop_task(&tasks, TaskNumber(1)).unwrap();
    });
    core.gives("x");

    assert_eq!(*seen.lock().unwrap(), []);
    assert_eq!(core.programs.stops(0), [StopHow::EndTheTurn]);
    assert_eq!(core.task(1).state, State::Stopped);
}

#[test]
fn one_that_never_ends_is_stopping_until_it_is_gone() {
    let core = TaskCore::new();
    core.programs.run_on_when_stopped();
    core.gives("x");
    core.connects(0);
    core.programs.prints(0, calls(NODES));

    core.stops(1).unwrap();
    core.stops(1).unwrap();
    core.programs.prints(0, says("I go on.") + &calls(NODES));
    let task = core.task(1);
    assert_eq!((task.state, &*task.words), (State::Stopping, "I go on."));
    let still_working = TasksRefusal::StillWorking {
        task: TaskNumber(1),
    };
    assert_eq!(forget_task(&core.tasks, TaskNumber(1)), Err(still_working));

    core.programs.prints(0, answers("Done all the same."));
    core.programs.ends(0);
    assert_eq!(core.task(1).state, State::Stopped);
    core.stops(1).unwrap();
    assert_eq!(core.task(1).state, State::Stopped);
    assert_eq!(core.programs.stops(0), [StopHow::EndTheTurn; 2]);
    forget_task(&core.tasks, TaskNumber(1)).unwrap();
    assert_eq!(core.now(), []);
    let no_such_task = TasksRefusal::NoSuchTask {
        task: TaskNumber(1),
    };
    assert_eq!(core.stops(1), Err(no_such_task));
}

#[test]
fn it_ended_without_its_tools() {
    let core = TaskCore::new();
    core.gives("x");
    core.programs.prints(0, answers("I have no tools."));
    core.programs.ends(0);
    assert_eq!(core.task(1).state, State::Failed(Why::NoTools));
    assert_eq!(core.connects(0), None, "its ticket ended with it");

    core.gives("x");
    core.programs.ends(1);
    assert_eq!(core.task(2).state, State::Failed(Why::NoTools));

    core.gives("x");
    core.programs.prints(
        2,
        says("x").replace("\"message\"", "\"error\":\"rate_limit\",\"message\""),
    );
    core.programs
        .prints(2, answers("x").replace("false", "true"));
    core.programs.ends(2);
    let of_its_own = failed(WhyFailed::LimitReached);
    assert_eq!(core.task(3).state, of_its_own, "it said why itself");
}

/// The first lost its session while it worked, as when its bridge is gone. The second had its session to the end.
#[test]
fn an_end_with_no_answer_says_whether_the_tools_were_there() {
    let core = TaskCore::new();
    core.gives("x");
    let session = core.connects(0).unwrap();
    core.programs.prints(0, calls(NODES));
    close_session(&core.agents, &CloseSessionRequest { session });
    core.programs.ends(0);
    core.gives("x");
    core.connects(1).unwrap();
    core.programs.ends(1);

    let lost = core.task(1);
    assert_eq!(lost.state, State::Failed(Why::NoTools));
    assert_eq!(lost.session, Some(session), "its changes are found by it");
    assert_eq!(core.task(2).state, failed(WhyFailed::NoAnswer));
}

#[test]
fn a_tool_that_is_not_the_core_s_stops_it() {
    let core = TaskCore::new();
    core.gives("x");
    core.connects(0);
    core.programs.prints(0, calls("Bash"));
    assert_eq!(core.programs.stops(0), [StopHow::AtOnce]);
    let why = Why::OtherTool("Bash".to_string());
    assert_eq!(core.task(1).state, State::Failed(why));
}

#[test]
fn stop_every_task_waits_for_all() {
    let core = TaskCore::new();
    core.programs.run_on_when_stopped();
    core.gives("x");
    core.gives("y");
    let stopping = std::thread::spawn({
        let tasks = Arc::clone(&core.tasks);
        move || stop_every_task(&tasks)
    });
    while core.now().iter().any(|task| task.state != State::Stopping) {
        std::thread::yield_now();
    }
    assert_eq!(core.try_to_give("z"), Err(TasksRefusal::Closing));
    core.programs.ends(0);
    assert!(!stopping.is_finished());
    while core.programs.stops(1).is_empty() {
        std::thread::yield_now();
    }
    core.programs.ends(1);
    stopping.join().unwrap();
    assert!(core.now().iter().all(|task| task.state == State::Stopped));
    assert_eq!(core.programs.stops(1), [StopHow::AtOnce]);
}

/// Tasks are given on some threads while another stops them all: none is left at work, whichever came first.
#[test]
fn none_is_left_that_was_given_while_all_are_stopped() {
    for _ in 0..200 {
        let core = TaskCore::new();
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| drop(core.try_to_give("x")));
            }
            scope.spawn(|| stop_every_task(&core.tasks));
        });
        let states: Vec<State> = core.now().into_iter().map(|task| task.state).collect();
        assert!(states.iter().all(|state| *state == State::Stopped));
        assert_eq!(states.len(), core.programs.started().len());
        assert!((0..states.len()).all(|program| !core.programs.stops(program).is_empty()));
    }
}

#[test]
fn the_twenty_first_drops_the_oldest_that_ended() {
    let core = TaskCore::new();
    core.gives("the first runs on");
    for program in 1..20 {
        core.gives("x");
        core.programs.ends(program);
    }
    let numbers = || -> Vec<u64> { core.now().iter().map(|task| task.number.0).collect() };
    assert_eq!(numbers(), (1..=20).collect::<Vec<_>>());

    core.gives("x");
    assert_eq!(numbers(), (1..=21).collect::<Vec<_>>(), "the first runs");
    core.gives("x");
    let without_the_second: Vec<u64> = (1..=22).filter(|number| *number != 2).collect();
    assert_eq!(numbers(), without_the_second);
}

#[test]
fn many_changes_are_one_piece_of_news() {
    let core = TaskCore::new();
    core.gives("x");
    core.programs.prints(0, says("one") + &says("two"));
    let news = wait_for_news(&core.tasks).unwrap();
    assert_eq!(news, core.now());

    core.programs.prints(0, says("two"));
    core.programs.ends(0);
    end_news(&core.tasks);
    assert_eq!(wait_for_news(&core.tasks), Some(core.now()));
    assert_eq!(wait_for_news(&core.tasks), None, "nothing is new");
}

#[test]
fn its_changes_have_its_name() {
    let core = TaskCore::new();
    core.gives("make now monotonic");
    let session = core.connects(0).unwrap();
    let review = review_over(&core.core.workspace, &core.agents, &core.core.documents);
    let at = VERSION_A.find("self.time\n").unwrap();
    for text in ["self.tick();\n        ", "self.tock();\n        "] {
        let now = core.core.block(2).version.to_string();
        let edits = vec![TextEdit {
            file: FilePath::new(A_PATH).unwrap(),
            version: sorcerer_ide::kernel::hex_start::HexStart::parse(&now).unwrap(),
            time: TimeOfTheVersion::Latest,
            range: at..at,
            text: text.to_string(),
        }];
        let author = Author::Session(session);
        edit_text(&core.core.workspace, &EditTextRequest { edits, author }).unwrap();
        let events = core.core.announced.take();
        sorcerer_ide::documents::commands::follow_changes::follow_changes(
            &core.core.documents,
            &events,
        );
        follow_changes(&review, &events);
    }
    core.programs.ends(0);

    let groups = to_review(&review).groups;
    assert_eq!(groups.len(), 1);
    let name = groups[0].by[0].client.as_deref();
    assert_eq!(name, Some("task 1  make now monotonic"));
    assert_eq!(name_of_session(&core.agents, session).as_deref(), name);
}
