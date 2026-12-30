//! Giving an agent a task from the document: what the prompt says that it is about, what is sent, and what becomes of
//! the line when the core refuses, goes, or changes the code meanwhile.
//!
//! In version A of `fixed_clock.rs` the function `now` is on lines 35 to 37, and `self.time` on line 36.

mod support;

use sorcerer_ide::agents::NotStarted;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireBlock, WireDefinition, WireNode,
};
use sorcerer_ide_view::frame::ChoiceIs;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, list_changed, lost, pushed, refused, replacing, version};
use support::{
    A_PATH, Desk, SYSTEM_CLOCK_PATH, VERSION_A, block, press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";

/// `time` in `self.time`, on line 36.
const IN_NOW: usize = 1033;

const GONE: &str = "the code of this task is gone";

/// What the prompt says before the line that is typed, and that line. The prompt of a task is open.
fn prompt(view: &View) -> String {
    let frame = view.frame();
    let label = frame.choices.expect("the prompt has a label").label;
    format!("{label}{}", frame.prompt.expect("the prompt is open"))
}

/// What stands above the prompt: why the task was not given.
fn said_above(view: &View) -> Vec<String> {
    let rows = view.frame().choices.map_or(Vec::new(), |list| list.rows);
    assert!(rows.iter().all(|row| row.is == ChoiceIs::NotToBeChosen));
    rows.into_iter().map(|row| row.text).collect()
}

fn assert_closed(view: &View) {
    assert_eq!((view.frame().choices, view.frame().prompt), (None, None));
    assert_eq!(view.context("prompt"), Some("closed"));
}

/// How many programs of agents were started.
fn started(desk: &Desk) -> usize {
    desk.core.task_agents.programs.started().len()
}

/// The requests to give a task that the core has seen.
fn asked(desk: &Desk) -> Vec<Request> {
    let seen = desk.link.requests_seen().into_iter();
    seen.filter(|request| matches!(request, Request::GiveTask { .. }))
        .collect()
}

/// The place that the agent of `program` was told, and the instruction.
fn told(desk: &Desk, program: usize) -> String {
    let told = desk.core.task_agents.told(program);
    let (_, place) = told
        .split_once("Where the task was given:\n")
        .expect("the place is told");
    place.to_string()
}

fn wait_for_the_status(desk: &mut Desk, end: &str) {
    desk.take_pushes_until(|view| view.frame().status.ends_with(end));
}

// --- What the task is about ------------------------------------------------------------------------

#[test]
fn a_task_for_the_definition() {
    let mut desk = Desk::on_version_a().at(IN_NOW);

    desk.press("space t");
    assert_eq!(prompt(&desk.view), "task for fn now: ");
    assert_eq!(desk.view.context("prompt"), Some("open"));
    assert_eq!(desk.view.context("list"), Some("closed"));
    assert_eq!(said_above(&desk.view), Vec::<String>::new());

    desk.press("g o space f a s t");
    assert_eq!(prompt(&desk.view), "task for fn now: go fast");
    assert_eq!(started(&desk), 0);
    desk.press("enter");

    assert_closed(&desk.view);
    let told = told(&desk, 0);
    assert!(
        told.starts_with(&format!(
            "- file: {A_PATH}\n- lines: 35-37\n- definition: fn now, "
        )),
        "{told}"
    );
    assert!(told.ends_with("The task:\ngo fast\n"), "{told}");
    assert_eq!(started(&desk), 1);
    assert_eq!(desk.text(), VERSION_A);
}

#[test]
fn a_task_for_a_selection() {
    let mut desk = Desk::on_version_a().at(IN_NOW);

    desk.press("V space t");
    assert_eq!(prompt(&desk.view), "task for line 36 of fn now: ");
    desk.press("escape j space t");
    assert_eq!(prompt(&desk.view), "task for lines 36-37 of fn now: ");
    desk.press("a enter");

    let told = told(&desk, 0);
    assert!(
        told.contains("- lines: 36-37, which the person selected\n- definition: fn now, "),
        "{told}"
    );
}

/// The selection reaches from the last line of `at` over the end of it.
#[test]
fn a_selection_that_no_definition_holds_has_the_file() {
    let mut desk = Desk::on_version_a();

    desk.press("3 G V j j space t");
    assert_eq!(prompt(&desk.view), "task for lines 3-5 of fixed_clock.rs: ");
    desk.press("a enter");

    let told = told(&desk, 0);
    assert!(
        told.contains("- lines: 3-5, which the person selected\n\n"),
        "{told}"
    );
}

#[test]
fn where_there_is_no_definition_it_is_the_line() {
    let mut desk = Desk::on_version_a();

    desk.press("3 G space t");
    assert_eq!(prompt(&desk.view), "task for line 3 of fixed_clock.rs: ");
    desk.press("a enter");

    assert!(told(&desk, 0).starts_with(&format!("- file: {A_PATH}\n- lines: 3-3\n\n")));
}

/// It counts for its part in the first.
#[test]
fn a_selection_over_two_blocks() {
    let mut desk = Desk::on_version_a();
    desk.core
        .add_at_the_bottom(SYSTEM_CLOCK_PATH, "use std::time::{Duration, SystemTime};");
    desk.take_pushes_until_blocks(2);

    desk.press("G k V G space t");
    let label = "task for line 38 of impl Clock for FixedClock: ";
    assert_eq!(prompt(&desk.view), label);
    desk.press("a enter");

    let told = told(&desk, 0);
    assert!(
        told.starts_with(&format!("- file: {A_PATH}\n- lines: 38-38, ")),
        "{told}"
    );
}

#[test]
fn long_names_are_cut() {
    let mut view = view_of("fn a() {}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    view.take(found(WireDefinition {
        name: format!("the_first{}the_last", "_and".repeat(20)),
        ..now_here((1, 1))
    }));

    let said = prompt(&view);
    assert!(said.starts_with("task for fn the_first"), "{said}");
    assert!(said.ends_with("the_last: "), "{said}");
    assert!(said.chars().count() <= 60, "{said}");
}

/// A file that does not parse has no definitions, and a task may be to mend it.
#[test]
fn a_task_in_a_file_that_does_not_parse() {
    let mut desk = Desk::on_the_file("fn a() {\n    one(;\n}\n");
    desk.press("j space t");
    assert_eq!(prompt(&desk.view), "task for line 2 of fixed_clock.rs: ");

    desk.press("a enter");
    assert_closed(&desk.view);
    assert_eq!(started(&desk), 1);
}

#[test]
fn with_no_text_there_is_nothing_to_give_a_task_for() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
    press(&mut view, "space t");

    assert_closed(&view);
    assert_eq!(view.status(), "give_task cannot run now");
    assert_eq!(view.next_request(), None);
}

// --- The line --------------------------------------------------------------------------------------

/// Pressed at once, before the core has answered anything: each key does what it would have done slowly.
#[test]
fn keys_typed_ahead() {
    let mut desk = Desk::on_version_a().at(IN_NOW);

    press(&mut desk.view, "space t m e n d space i t enter x");
    desk.let_the_reply_come();

    assert_closed(&desk.view);
    assert!(told(&desk, 0).ends_with("The task:\nmend it\n"));
    assert_eq!(asked(&desk).len(), 1);
    assert_eq!(desk.text(), VERSION_A.replace("self.time", "self.ime"));
}

/// The same behind an edit, which the core has to read before it can say what is where.
#[test]
fn keys_typed_ahead_behind_an_edit() {
    let mut desk = Desk::on_version_a().at(IN_NOW);

    press(&mut desk.view, "x space t m e n d enter x");
    desk.let_the_reply_come();

    assert_closed(&desk.view);
    assert!(told(&desk, 0).ends_with("The task:\nmend\n"));
    assert_eq!(desk.text(), VERSION_A.replace("self.time", "self.me"));
}

/// The first answer is of another place than the prompt that is open by then.
#[test]
fn an_answer_for_a_prompt_that_was_closed_is_not_said_of_the_next() {
    let mut desk = Desk::on_version_a().at(IN_NOW);

    desk.press_with_the_reply_held("space t escape");
    press(&mut desk.view, "3 G space t");
    desk.let_the_reply_come();

    assert_eq!(prompt(&desk.view), "task for line 3 of fixed_clock.rs: ");
}

#[test]
fn quotes_and_a_dash_are_sent_as_typed() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t - - \" a ' $ \\ enter");

    assert!(told(&desk, 0).ends_with("The task:\n--\"a'$\\\n"));
}

#[test]
fn escape_gives_nothing() {
    for keys in ["escape", "a b escape", "a backspace backspace"] {
        let mut desk = Desk::on_version_a().at(IN_NOW);
        desk.press("space t");
        desk.press(keys);

        assert_closed(&desk.view);
        assert_eq!(started(&desk), 0, "{keys}");
        assert_eq!(support::head(&desk.view), IN_NOW);
    }
}

#[test]
fn enter_on_blanks_closes_the_prompt() {
    for keys in ["enter", "space space enter"] {
        let mut desk = Desk::on_version_a().at(IN_NOW);
        desk.press("space t");
        desk.press(keys);

        assert_closed(&desk.view);
        assert_eq!(asked(&desk), Vec::new(), "{keys}");
    }
}

/// `j k` leaves typing in the text. In the prompt both are letters, unless a mapping binds them there too.
#[test]
fn j_k_in_the_prompt() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t j k j enter");
    assert!(told(&desk, 0).ends_with("The task:\njkj\n"));

    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"prompt == open\"\nkeys.\"j k\" = \"prompt_cancel\"\n";
    let mut desk = Desk::with_mapping(own, VERSION_A).at(IN_NOW);
    desk.press("space t a j");
    assert_eq!(desk.view.frame().typed_so_far.as_deref(), Some("j"));
    desk.press("enter");
    assert!(told(&desk, 0).ends_with("The task:\naj\n"));
    desk.press("space t a j k");
    assert_closed(&desk.view);
    assert_eq!(started(&desk), 1);
}

#[test]
fn what_is_selected_stays_so() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("V");
    let before = desk.view.covered();

    desk.press("space t a enter");

    assert_eq!(desk.view.covered(), before);
    assert_eq!(desk.view.context("mode"), Some("visual_line"));
}

// --- The code meanwhile ----------------------------------------------------------------------------

#[test]
fn an_agent_moves_the_code_meanwhile() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("V space t a");

    desk.core
        .agent_puts_above(A_PATH, "impl FixedClock {", "struct Another;");
    desk.take_all_that_is_told();
    let line = 1 + desk.text()[..desk.text().find("self.time").unwrap()]
        .matches('\n')
        .count();
    assert!(line > 36);
    assert_eq!(
        prompt(&desk.view),
        format!("task for line {line} of fn now: a")
    );
    desk.press("enter");

    assert!(told(&desk, 0).contains(&format!("- lines: {line}-{line}, ")));
}

/// A definition that an agent writes anew is still the one that the task is about.
#[test]
fn an_agent_writes_the_code_anew_meanwhile() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a");

    desk.core.agent_replaces(
        A_PATH,
        NOW,
        &format!("{NOW}\n        // read\n        self.time\n    }}"),
    );
    desk.take_all_that_is_told();
    assert_eq!(prompt(&desk.view), "task for fn now: a");
    desk.press("enter");

    let told = told(&desk, 0);
    assert!(
        told.contains("- lines: 35-38\n- definition: fn now, "),
        "{told}"
    );
}

#[test]
fn the_code_is_gone() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a");

    desk.core.agent_takes_out(A_PATH, NOW);
    desk.take_all_that_is_told();
    assert_eq!(prompt(&desk.view), "task for code that is gone: a");
    desk.press("enter");

    assert_eq!(said_above(&desk.view), [GONE]);
    assert_eq!(prompt(&desk.view), "task for code that is gone: a");
    assert_eq!(asked(&desk), Vec::new());
}

/// The block may be found again, as the file may be mended.
#[test]
fn a_block_that_is_lost_meanwhile() {
    let mut view = view_of("fn a() {}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    view.take(found(now_here((1, 1))));
    view.take(lost(1, 1));

    press(&mut view, "a enter");

    assert_eq!(prompt(&view), "task for fn now: a");
    assert_eq!(said_above(&view).len(), 1);
    assert_eq!(view.next_request(), None);

    let again = WireBlock {
        finding: 1,
        ..block(1, "fn a() {}\n")
    };
    view.take(list_changed(2, &[1], vec![again]));
    press(&mut view, "enter");
    let Some(Request::GiveTask { range, finding, .. }) = view.next_request() else {
        panic!("the task is not given");
    };
    assert_eq!((range, finding), ((0, 0), 1));
}

/// The change came before the request was sent: it names the text and the place as they are by then.
#[test]
fn the_place_is_that_of_the_moment_it_is_sent() {
    let mut view = view_of("one\ntwo\n");
    press(&mut view, "j V space t");
    view.next_request().unwrap();
    press(&mut view, "a enter");
    view.take(pushed(replacing(1, (0, 0), "zero\n")));
    view.take(answered(Answer::Definition { found: None }));

    let Some(Request::GiveTask {
        range, last_change, ..
    }) = view.next_request()
    else {
        panic!("the task is not given");
    };
    assert_eq!((range, last_change), ((9, 13), 1));
}

// --- What the core says ----------------------------------------------------------------------------

#[test]
fn a_refusal_keeps_the_line() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    let programs = desk.core.task_agents.programs.clone();
    programs.refuse_the_next(NotStarted::NotFound);

    press(&mut desk.view, "space t a b enter x");
    desk.let_the_reply_come();

    assert_eq!(prompt(&desk.view), "task for fn now: ab");
    assert_eq!(said_above(&desk.view), ["the claude program was not found"]);
    assert_eq!(desk.view.status(), "the claude program was not found");
    assert_eq!(desk.text(), VERSION_A);

    desk.press("c");
    assert_eq!(said_above(&desk.view), Vec::<String>::new());
    desk.press("enter");
    assert_closed(&desk.view);
    assert!(told(&desk, 0).ends_with("The task:\nabc\n"));
}

#[test]
fn at_most_four_tasks_at_once() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    for _ in 0..4 {
        desk.press("space t a enter");
        assert_closed(&desk.view);
    }

    desk.press("space t b enter");
    assert_eq!(prompt(&desk.view), "task for fn now: b");
    assert_eq!(
        said_above(&desk.view),
        ["4 tasks are at work: stop one or wait"]
    );

    desk.core.task_agents.is_done(2, "done");
    desk.press("enter");
    assert_closed(&desk.view);
    assert_eq!(started(&desk), 5);
}

#[test]
fn an_instruction_that_is_too_long_stays_to_be_made_shorter() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t");
    desk.view.take(Input::Composed("a".repeat(4_097)));
    desk.press("enter");

    assert_eq!(
        said_above(&desk.view),
        ["a task is 1 to 4096 bytes, and not only blanks"]
    );
    desk.press("backspace enter");
    assert_closed(&desk.view);
    assert_eq!(started(&desk), 1);
}

/// It is asked again while the core still reads the file, and at last its text is said.
#[test]
fn a_file_that_is_still_being_read() {
    let mut view = view_of("one\n");
    press(&mut view, "space t a enter x");
    for _ in 0..3 {
        let request = view.next_request();
        assert!(
            matches!(request, Some(Request::GiveTask { .. })),
            "{request:?}"
        );
        view.take(refused("not_read_yet"));
    }

    let request = view.next_request();
    assert!(
        matches!(request, Some(Request::DefinitionAt { .. })),
        "{request:?}"
    );
    assert_eq!(said_above(&view), ["no."]);
    assert_eq!(prompt(&view), "task for line 1 of a.rs: a");
}

// --- The connection --------------------------------------------------------------------------------

#[test]
fn a_core_that_goes_while_the_prompt_is_open() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a b");

    desk.lose_the_connection();
    assert_eq!(prompt(&desk.view), "task for fn now: ab");
    assert_eq!(said_above(&desk.view), [desk.view.status()]);
    press(&mut desk.view, "c enter");
    assert_eq!(prompt(&desk.view), "task for fn now: abc");

    desk.connect_again();
    assert_eq!(prompt(&desk.view), "task for fn now: abc");
    assert_eq!(asked(&desk), Vec::new());
    desk.press("enter");
    assert_closed(&desk.view);
    assert!(told(&desk, 0).ends_with("The task:\nabc\n"));
}

/// Nobody can say whether the core has the task, so that is said, and it is not given twice by itself.
#[test]
fn a_core_that_goes_before_it_has_answered() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a");
    desk.press_with_the_reply_held("enter");
    desk.wait_until_the_core_has_answered();

    desk.lose_the_connection();
    assert_eq!(prompt(&desk.view), "task for fn now: a");
    assert!(said_above(&desk.view)[0].ends_with("Look at the last thing you typed"));

    desk.connect_again();
    assert!(said_above(&desk.view)[0].ends_with("Look at the last thing you typed"));
    assert_eq!(asked(&desk), Vec::new());
    assert_eq!(started(&desk), 1);
    desk.press("escape");
    wait_for_the_status(&mut desk, "1 task working");
}

// --- The status row --------------------------------------------------------------------------------

#[test]
fn the_status_row_counts_the_tasks_at_work() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    assert_eq!(desk.view.frame().status, "main  1 block");

    desk.press("space t a enter");
    wait_for_the_status(&mut desk, "main  1 block  1 task working");
    desk.press("space t b enter");
    wait_for_the_status(&mut desk, "main  1 block  2 tasks working");

    desk.press("space d");
    assert!(desk.view.frame().status.ends_with("? y/n"));
    desk.press("escape");

    desk.core.task_agents.is_done(0, "done");
    desk.core.task_agents.is_done(1, "done");
    wait_for_the_status(&mut desk, "main  1 block");
}

/// Another core is told of no tasks, and says nothing of that.
#[test]
fn a_new_connection_begins_with_no_tasks() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a enter");
    wait_for_the_status(&mut desk, "1 task working");

    desk.lose_the_connection();
    assert!(!desk.view.frame().status.contains("task"));
    desk.start_the_core_again();
    desk.connect_again();
    assert_eq!(desk.view.frame().status, "main  1 block");
}

/// While a definition is being deleted what the core tells of the text is passed over, but not this.
#[test]
fn the_tasks_are_heard_of_while_a_definition_is_deleted() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space d");
    desk.press_with_the_reply_held("y");
    desk.view.take(Input::FromCore(Message::Push(Push::Tasks {
        working: 3,
        tasks: Vec::new(),
    })));
    desk.let_the_reply_come();

    assert!(desk.view.frame().status.ends_with("3 tasks working"));
}

// --- By hand ---------------------------------------------------------------------------------------

/// Block 1 with `text`, of the file `a.rs`, on lines that are counted from 1.
fn view_of(text: &str) -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, text)])
}

/// The function `now` on `lines`.
fn now_here(lines: (usize, usize)) -> WireDefinition {
    WireDefinition {
        file: "src/a.rs".to_string(),
        node: WireNode {
            position: 1,
            version: version(0),
            hash: version(0),
        },
        name: "now".to_string(),
        word: "fn".to_string(),
        lines,
        lines_hash: None,
    }
}

fn found(definition: WireDefinition) -> Input {
    answered(Answer::Definition {
        found: Some(definition),
    })
}
