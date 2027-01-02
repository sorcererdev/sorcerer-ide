//! Giving an agent a task from the document: what the prompt says that it is about, what is sent, and what becomes of
//! the line when the core refuses, goes, or changes the code meanwhile.
//!
//! In version A of `fixed_clock.rs` the function `now` is on lines 35 to 37, and `self.time` on line 36.

mod support;

use sorcerer_ide::agents::NotStarted;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Request, WireAsked, WireBlock, WireDefinition, WireNode, WireTask,
};
use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::frame::ChoiceIs;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::view::View;
use support::by_hand::{
    answered, block_after, list_changed, lost, pushed, refused, refused_by_an_older_core,
    replacing, text_of_main, version,
};
use support::{
    A_PATH, Chance, Clipboard, Desk, SYSTEM_CLOCK_PATH, VERSION_A, block, document, press,
    view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const NOW: &str = "fn now(&self) -> SystemTime {";

/// A node of the second file.
const START: &str = "const START_OF_2026: u64 = 1_767_225_600;";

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

/// The core is asked about the first byte. The definition there may end before the selection does.
#[test]
fn a_definition_that_holds_only_the_first_selected_line_is_not_named() {
    let mut view = view_of("fn now() {}\nfn b() {}\n");
    press(&mut view, "V j space t");
    view.next_request().unwrap();

    view.take(found(now_here((1, 1))));

    assert_eq!(prompt(&view), "task for lines 1-2 of a.rs: ");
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

/// Each of these characters takes two columns.
#[test]
fn a_long_name_of_wide_characters_is_cut_to_the_same_width() {
    let mut view = view_of("fn a() {}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    view.take(found(WireDefinition {
        name: "時計".repeat(20),
        ..now_here((1, 1))
    }));

    // 19 columns of the beginning hold 9 of them, and 18 of the end hold 9 too.
    let expected = "task for fn 時計時計時計時計時...計時計時計時計時計: ";
    assert_eq!(prompt(&view), expected);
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
fn a_key_from_before_the_document_is_read_waits_for_it() {
    for (blocks, label) in [
        (vec![], "task: "),
        (vec![block(1, "one\n")], "task for line 1 of a.rs: "),
    ] {
        let mut view = View::opening(None, Box::new(NoColors), default_mapping());
        press(&mut view, "space t g o");
        assert_closed(&view);

        view.take(document(blocks));

        assert_eq!(prompt(&view), format!("{label}go"));
    }
}

// --- Where no code is shown ------------------------------------------------------------------------

/// The page stays until the agent brings the first block. The cursor is in that then, and one `u` has all that it brought
/// go again.
#[test]
fn a_task_from_the_start_page_is_about_no_code() {
    let mut desk = Desk::on_nodes(&[]);

    desk.press("space t");
    assert_eq!(prompt(&desk.view), "task: ");
    desk.press("s h o w space n o w enter");

    assert_closed(&desk.view);
    assert!(desk.view.shows_the_start_page());
    assert_eq!(
        told(&desk, 0),
        "- at no code: the person's buffer showed none\n\nThe task:\nshow now\n"
    );

    desk.core.task_agents.connects(0);
    wait_for_the_status(&mut desk, "✦ 1 at work");
    desk.core.agent_brings(A_PATH, NOW, "reads the time");
    desk.core
        .agent_brings(SYSTEM_CLOCK_PATH, START, "the start");
    desk.take_pushes_until_blocks(2);
    let head = desk.view.selections()[0].head();
    // Behind the four blanks that the block is drawn without.
    assert_eq!((head.block, head.byte), (desk.view.blocks()[0].number, 4));

    desk.press("u");
    desk.take_all_that_is_told();
    assert!(desk.view.shows_the_start_page());
    assert_eq!(desk.view.status(), "2 blocks went: ctrl-r brings them back");
}

/// It has only the tools that read, and the status row says when it is answered.
#[test]
fn a_question_from_the_start_page() {
    let mut desk = Desk::on_nodes(&[]);

    desk.press("space q");
    assert_eq!(prompt(&desk.view), "question: ");
    desk.press("w h y enter");

    assert_closed(&desk.view);
    let told = desk.core.task_agents.told(0);
    assert!(told.contains("You were asked a question"), "{told}");
    assert!(told.ends_with("The question:\nwhy\n"), "{told}");
    desk.core.task_agents.connects(0);
    desk.core.task_agents.is_done(0, "It is so.");
    wait_for_the_status(&mut desk, "task 1 answered: space p");
}

/// What the agent of another task brings while the instruction is typed does not make it one about that code, and no key
/// goes into it. Its agent is shown that code as all that the person has by then, and is told of no place.
#[test]
fn a_block_that_comes_while_the_instruction_is_typed() {
    let mut desk = Desk::on_nodes(&[]);
    desk.press("space t s h o");

    desk.core.agent_brings(A_PATH, NOW, "reads the time");
    desk.take_pushes_until_blocks(1);
    let shown = desk.view.blocks()[0].text.clone();
    assert_eq!(prompt(&desk.view), "task: sho");
    desk.press("w enter");

    assert_closed(&desk.view);
    let told = desk.core.task_agents.told(0);
    assert!(!told.contains("Where the task was given:"), "{told}");
    assert!(told.ends_with("\n\nThe task:\nshow\n"), "{told}");
    assert_eq!(desk.view.blocks()[0].text, shown);
    desk.press("space t");
    assert_eq!(prompt(&desk.view), "task for fn now: ");
}

#[test]
fn a_refusal_on_the_start_page_keeps_the_line() {
    let mut desk = Desk::on_nodes(&[]);
    desk.core
        .task_agents
        .programs
        .refuse_the_next(NotStarted::NotFound);

    desk.press("space t g o enter");

    assert_eq!(said_above(&desk.view), ["the claude program was not found"]);
    assert_eq!(prompt(&desk.view), "task: go");
    desk.press("enter");
    assert_closed(&desk.view);
}

/// It knows no task without code, and is asked once. The line stays.
#[test]
fn a_task_about_no_code_to_an_older_core() {
    for (keys, wants, label) in [
        ("space t", WireAsked::AChange, "task: "),
        ("space q", WireAsked::AnAnswer, "question: "),
    ] {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, Vec::new());
        press(&mut view, keys);
        press(&mut view, "g o enter");
        let request = view.next_request();
        let expected = Request::GiveAtNoCode {
            asked: wants,
            instruction: "go".to_string(),
        };
        assert_eq!(request, Some(expected));

        view.take(refused_by_an_older_core("give_at_no_code"));

        let says = "the core is older than this window and cannot do that: restart it";
        assert_eq!(said_above(&view), [says]);
        assert_eq!(prompt(&view), format!("{label}go"));
        assert_eq!(view.next_request(), None);
    }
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

/// The same where the definition of the first answer holds the new place too: it may hold a smaller one that does.
#[test]
fn an_answer_for_a_prompt_that_was_closed_names_nothing_in_the_next() {
    let mut view = view_of("impl A {\n    fn now() {}\n}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    press(&mut view, "escape j space t");

    view.take(found(WireDefinition {
        word: "impl".to_string(),
        name: "A".to_string(),
        ..now_here((1, 3))
    }));

    assert_eq!(prompt(&view), "task for line 2 of a.rs: ");
    view.next_request().unwrap();
    view.take(found(now_here((2, 2))));
    assert_eq!(prompt(&view), "task for fn now: ");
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

/// Bound where a person types. The indent that `o` gave goes out first, so the task is for the text that is there then.
#[test]
fn a_task_from_an_indent_that_nobody_typed_after() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == insert and prompt == closed\"\nkeys.\"ctrl-x\" = \"give_task\"\n";
    let mut desk = Desk::with_mapping(own, "  one\nend\n");
    desk.press("o");
    assert_eq!(desk.text(), "  one\n  \nend\n");

    desk.press("ctrl-x a enter");

    assert_eq!(desk.text(), "  one\n\nend\n");
    let told = told(&desk, 0);
    assert!(told.contains("- lines: 2-2\n"), "{told}");
}

/// An instruction is one line, so the lines of a text that is pasted are joined by blanks.
#[test]
fn all_the_lines_of_a_pasted_text_are_the_instruction() {
    let held = "\n- add a test\r\n\n\t- name it well\n";
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.clipboard = Clipboard::holding(held);

    desk.press("space t cmd-v");

    assert_eq!(
        prompt(&desk.view),
        "task for fn now: - add a test - name it well"
    );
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

/// The block is divided, and the line of the task is in the new one.
#[test]
fn the_code_goes_along_when_its_block_is_divided() {
    let mut view = view_of("one\ntwo\n");
    open_where_no_definition_is(&mut view, "j V space t");
    press(&mut view, "a");

    let first = WireBlock {
        finding: 1,
        ..block(1, "one\n")
    };
    let second = WireBlock {
        finding: 1,
        lines: (2, 2),
        ..block(2, "two\n")
    };
    view.take(list_changed(1, &[1, 2], vec![first, second]));
    press(&mut view, "enter");

    assert_eq!(place_given(&mut view), (2, (0, 4)));
}

/// The same for a definition between two others: where a block ends the next one begins, and the task stays with the
/// block that has its text.
#[test]
fn a_definition_between_two_others_gets_a_block_of_its_own() {
    for (keys, range) in [("j space t", (0, 0)), ("j V space t", (0, 4))] {
        let mut view = view_of("one\ntwo\nsix\n");
        press(&mut view, keys);
        assert!(is_for_a_definition(&view.next_request().unwrap()));
        view.take(found(now_here((2, 2))));
        press(&mut view, "a");

        let divided = |number, line, text: &str| WireBlock {
            finding: 1,
            lines: (line, line),
            ..block(number, text)
        };
        let blocks = vec![
            divided(1, 1, "one\n"),
            divided(2, 2, "two\n"),
            divided(3, 3, "six\n"),
        ];
        view.take(list_changed(1, &[1, 2, 3], blocks));
        press(&mut view, "enter");

        assert_eq!(place_given(&mut view), (2, range), "{keys}");
    }
}

/// An agent writes the selected line anew: the task is for what stands there now.
#[test]
fn what_has_come_in_the_place_of_the_selected_line() {
    let mut view = view_of("one\ntwo\nthree\n");
    open_where_no_definition_is(&mut view, "j V space t");

    view.take(pushed(replacing(1, (4, 8), "another\n")));
    press(&mut view, "a enter");

    assert_eq!(place_given(&mut view), (1, (4, 12)));
}

// --- The name of the definition --------------------------------------------------------------------

/// Whatever the prompt names is what the agent is told of.
#[test]
fn a_definition_that_gets_another_name_meanwhile() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    desk.press("space t a");

    let later = "fn later(&self) -> u8 {\n        7\n    }";
    desk.core.agent_replaces(A_PATH, NOW, later);
    desk.take_all_that_is_told();
    desk.let_the_reply_come();
    assert_eq!(prompt(&desk.view), "task for fn later: a");
    desk.press("enter");

    let told = told(&desk, 0);
    assert!(told.contains("- definition: fn later, "), "{told}");
}

/// The name is shown for the text that the core was asked about, and goes at once with that. A change beside the
/// definition leaves it.
#[test]
fn a_name_is_only_shown_for_the_text_it_was_asked_for() {
    let mut view = view_of("fn now() {}\n\nfn b() {}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    view.take(found(now_here((1, 1))));
    assert_eq!(prompt(&view), "task for fn now: ");

    view.take(pushed(replacing(1, (16, 17), "c")));
    assert_eq!(prompt(&view), "task for fn now: ");
    assert_eq!(view.next_request(), None);

    view.take(pushed(replacing(2, (3, 6), "at")));
    assert_eq!(prompt(&view), "task for line 1 of a.rs: ");
    assert!(is_for_a_definition(&view.next_request().unwrap()));
    view.take(found(WireDefinition {
        name: "at".to_string(),
        ..now_here((1, 1))
    }));
    assert_eq!(prompt(&view), "task for fn at: ");
}

/// The answer is about the text from before the change, so it names nothing, and the core is asked again.
#[test]
fn an_answer_about_the_text_from_before_a_change() {
    let mut view = view_of("fn now() {}\n");
    press(&mut view, "space t");
    view.next_request().unwrap();
    view.take(pushed(replacing(1, (3, 6), "at")));

    view.take(found(now_here((1, 1))));

    assert_eq!(prompt(&view), "task for line 1 of a.rs: ");
    assert!(is_for_a_definition(&view.next_request().unwrap()));
}

/// The file did not parse when the prompt opened. An agent mends it, and the whole of `now` is what is sent then.
#[test]
fn a_file_that_is_mended_meanwhile() {
    let broken = "fn now() {\n    one(;\n}\n";
    let mut view = view_of(broken);
    press(&mut view, "j space t");
    while let Some(request) = view.next_request() {
        view.take(if is_for_a_definition(&request) {
            refused("not_parsing")
        } else {
            document(vec![block(1, broken)])
        });
    }
    assert_eq!(prompt(&view), "task for line 2 of a.rs: ");

    view.take(pushed(replacing(1, (19, 20), ")")));

    assert!(is_for_a_definition(&view.next_request().unwrap()));
    view.take(found(now_here((1, 3))));
    assert_eq!(prompt(&view), "task for fn now: ");
}

/// Whatever agents do around the function while the instruction is typed, the task goes to that function, and the prompt
/// names it. What they do comes from fixed seeds.
#[test]
fn the_task_goes_to_its_function_whatever_is_done_around_it() {
    for seed in 0..40 {
        let mut chance = Chance(seed);
        let own = chance.below(FUNCTIONS);
        let mut desk = desk_with_the_cursor_in(own, &mut chance);
        let selects = chance.is_one_in(2);
        press(
            &mut desk.view,
            if selects { "V space t g" } else { "space t g" },
        );
        let mut so_far = format!("seed {seed}, f{own}, selects {selects}:");
        let mut others: Vec<usize> = (0..FUNCTIONS).filter(|it| *it != own).collect();
        for step in 0..5 {
            so_far += &an_agent_acts_around(&desk, own, &mut others, step, &mut chance);
            if chance.is_one_in(2) {
                desk.let_the_reply_come();
            }
        }
        desk.take_all_that_is_told();
        desk.let_the_reply_come();
        let label = prompt(&desk.view);
        assert!(
            label.ends_with(&format!("fn f{own}: g")),
            "{so_far} {label}"
        );

        press(&mut desk.view, "enter");
        desk.let_the_reply_come();

        assert_closed(&desk.view);
        let told = told(&desk, 0);
        assert!(
            told.contains(&format!("definition: fn f{own},")),
            "{so_far} {told}"
        );
        assert_eq!(
            told.contains("which the person selected"),
            selects,
            "{so_far}"
        );
    }
}

const FUNCTIONS: usize = 6;

fn head_of_function(which: usize) -> String {
    format!("fn f{which}() {{")
}

fn function(which: usize, lines: usize) -> String {
    let body = (0..lines).map(|line| format!("    mark{which}_{line}();\n"));
    format!(
        "{}\n{}}}",
        head_of_function(which),
        body.collect::<String>()
    )
}

/// A desk with [`FUNCTIONS`] functions, in one block or each in its own, and the cursor on a line of the function `own`.
fn desk_with_the_cursor_in(own: usize, chance: &mut Chance) -> Desk {
    let functions: Vec<String> = (0..FUNCTIONS).map(|which| function(which, 2)).collect();
    let text = format!("use std;\n\n{}\n", functions.join("\n\n"));
    let (mut desk, line) = if chance.is_one_in(2) {
        (Desk::on_the_file(&text), own * 5 + 3)
    } else {
        let heads: Vec<String> = (0..FUNCTIONS).map(head_of_function).collect();
        let heads: Vec<&str> = heads.iter().map(String::as_str).collect();
        (Desk::on_nodes_of(&text, &heads), own * 4 + 1)
    };
    (0..line).for_each(|_| desk.press("j"));
    desk
}

/// An agent takes out one of the `others`, writes it anew, or puts something above it or above the function `own`.
fn an_agent_acts_around(
    desk: &Desk,
    own: usize,
    others: &mut Vec<usize>,
    step: usize,
    chance: &mut Chance,
) -> String {
    let at = chance.below(others.len());
    let other = others[at];
    let head = head_of_function(other);
    match chance.below(4) {
        0 => {
            others.remove(at);
            desk.core.agent_takes_out(A_PATH, &head);
            format!(" {other} goes")
        }
        1 => {
            let lines = 1 + chance.below(4);
            desk.core
                .agent_replaces(A_PATH, &head, &function(other, lines));
            format!(" {other} anew")
        }
        2 => {
            let text = format!("struct S{step};");
            desk.core
                .agent_puts_above(A_PATH, &head_of_function(own), &text);
            " above its own".to_string()
        }
        _ => {
            let text = format!("fn g{step}() {{}}");
            desk.core.agent_puts_above(A_PATH, &head, &text);
            format!(" above {other}")
        }
    }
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

/// A core from before the questions knows no `ask_question`. It is asked once, and never to give a task in its place. The
/// line stays, and the code can be typed in.
#[test]
fn a_question_to_an_older_core() {
    let mut view = view_of("one\n");
    open_where_no_definition_is(&mut view, "space q");
    press(&mut view, "w h y enter");
    let request = view.next_request();
    assert!(
        matches!(request, Some(Request::AskQuestion { .. })),
        "{request:?}"
    );

    view.take(refused_by_an_older_core("ask_question"));

    let says = "the core is older than this window and cannot do that: restart it";
    assert_eq!(said_above(&view), [says]);
    assert_eq!(prompt(&view), "question: why");
    assert_eq!(view.next_request(), None);

    press(&mut view, "escape i x");
    let typed = view.next_request();
    assert!(
        matches!(typed, Some(Request::TypeInBlocks { .. })),
        "{typed:?}"
    );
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

/// The refusal is of a text that is not there any more, so the next look is at the document that is read before it.
#[test]
fn the_document_is_read_before_the_next_look() {
    let mut view = view_of("one\n");
    open_where_no_definition_is(&mut view, "space t");
    press(&mut view, "a enter");
    assert_eq!(place_given(&mut view), (1, (0, 0)));

    view.take(refused("text_changed"));

    assert_eq!(view.next_request(), Some(text_of_main()));
    view.take(document(vec![block_after(1, "zero\none\n")]));
    let Some(Request::GiveTask { last_change, .. }) = view.next_request() else {
        panic!("the task is not given");
    };
    assert_eq!(last_change, 1);
}

/// The `x` behind the `enter` was for the block that went before the core had answered.
#[test]
fn a_key_behind_a_given_task_is_for_the_block_it_was_typed_in() {
    let below = WireBlock {
        lines: (5, 5),
        ..block(2, "two\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n"), below]);
    open_where_no_definition_is(&mut view, "space t");
    press(&mut view, "a enter x");
    assert_eq!(place_given(&mut view), (1, (0, 0)));

    view.take(list_changed(1, &[2], vec![]));
    view.take(given());

    assert_eq!(view.next_request(), None);
    assert_closed(&view);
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
    wait_for_the_status(&mut desk, "✦ 1 at work");
}

/// Another core may give the blocks other numbers. Block 1 is the code of the task only where it has the text that the
/// person saw, in the same file.
#[test]
fn a_new_core_whose_block_1_is_another_one() {
    let was = block(1, "fn now() {\n    one();\n}\n");
    let after_the_new_connection = |blocks: Vec<WireBlock>| {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![was.clone()]);
        press(&mut view, "space t");
        view.next_request().unwrap();
        view.take(found(now_here((1, 3))));
        press(&mut view, "g o");
        assert_eq!(prompt(&view), "task for fn now: go");
        view.take(Input::LinkClosed);
        view.take(Input::LinkOpened);
        view.take(document(blocks));
        prompt(&view)
    };
    let another_function = WireBlock {
        version: version(9),
        lines: (10, 12),
        ..block(1, "fn b() {\n    two();\n}\n")
    };
    let of_another_file = WireBlock {
        file: "src/b.rs".to_string(),
        ..was.clone()
    };

    let gone = "task for code that is gone: go";
    assert_eq!(after_the_new_connection(vec![another_function]), gone);
    assert_eq!(after_the_new_connection(vec![of_another_file]), gone);
    let the_same = after_the_new_connection(vec![was.clone()]);
    assert_eq!(the_same, "task for fn now: go");
}

// --- The status row --------------------------------------------------------------------------------

#[test]
fn the_status_row_counts_the_tasks_at_work() {
    let mut desk = Desk::on_version_a().at(IN_NOW);
    assert_eq!(desk.view.frame().status, "main  1 block");

    desk.press("space t a enter");
    wait_for_the_status(&mut desk, "main  1 block  ✦ 1 at work");
    desk.press("space t b enter");
    wait_for_the_status(&mut desk, "main  1 block  ✦ 2 at work");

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
    wait_for_the_status(&mut desk, "✦ 1 at work");

    desk.lose_the_connection();
    assert!(!desk.view.frame().status.contains("at work"));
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

    assert!(desk.view.frame().status.ends_with("✦ 3 at work"));
}

// --- By hand ---------------------------------------------------------------------------------------

/// Block 1 with `text`, of the file `a.rs`, on lines that are counted from 1.
fn view_of(text: &str) -> View {
    view_of_blocks_with_mapping(BUILT_IN, vec![block(1, text)])
}

/// Opens the prompt with `keys`, and has the core say that the cursor is in no definition.
fn open_where_no_definition_is(view: &mut View, keys: &str) {
    press(view, keys);
    assert!(is_for_a_definition(&view.next_request().unwrap()));
    view.take(answered(Answer::Definition { found: None }));
}

fn is_for_a_definition(request: &Request) -> bool {
    matches!(request, Request::DefinitionAt { .. })
}

/// The block and the bytes that the task is given for, which is sent now.
fn place_given(view: &mut View) -> (u64, (usize, usize)) {
    match view.next_request() {
        Some(Request::GiveTask { block, range, .. }) => (block, range),
        other => panic!("not given: {other:?}, {}", view.status()),
    }
}

/// The core has started task 1.
fn given() -> Input {
    answered(Answer::TaskGiven {
        task: WireTask {
            number: 1,
            title: "a".to_string(),
            file: "src/a.rs".to_string(),
            lines: (1, 1),
            instruction: "a".to_string(),
            given_at: 0,
            state: "starting".to_string(),
            tool: None,
            why: None,
            words: String::new(),
            doing: None,
            session: None,
            noted: false,
            in_block: None,
        },
    })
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
