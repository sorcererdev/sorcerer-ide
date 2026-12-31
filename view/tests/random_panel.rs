//! Keys and the wheel in the panel, all of them ahead of the core's answers, do what they do for a person who waits for
//! each answer. Only what is behind a question, a new list or a row that is not as it was read does nothing.
//!
//! So an accept, a reject and a yes are always for the row or the question that the person saw when they pressed the
//! key. Two desks on cores of their own show it: at the one all is pressed at once, at the other one by one. The keys
//! and what the agents do meanwhile come from fixed seeds.

mod support;

use std::fmt::Debug;

use sorcerer_ide::agents::main::TestPrograms;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::push_tasks::push_tasks;
use sorcerer_ide::protocol::messages::{Answer, Message, Push, Reply, Request, WireAsked};
use sorcerer_ide_view::frame::Panel;
use sorcerer_ide_view::input::Input;
use support::{A_PATH, Chance, Desk};

const SEEDS: std::ops::Range<u64> = 0..60;

/// Two functions have the name `new`, so nothing but its lines and its hunks tells the row of the one from the other's.
const TWO_NEW: &str = "\
struct A;
impl A {
    fn new() -> A {
        A
    }

    fn old() {}
}
struct B;
impl B {
    fn new() -> B {
        B
    }

    fn old() {}
}
";

/// How many functions [`TWO_NEW`] has.
const FUNCTIONS: usize = 4;

const CHANGED_SINCE: &str = "the code changed since";

/// The keys to press, those more often that do more.
const KEYS: [&str; 29] = [
    "j", "j", "j", "k", "k", "k", "tab", "ctrl-d", "ctrl-u", "a", "a", "a", "x", "x", "x", "y",
    "y", "n", "g", "u", "ctrl-r", "enter", "s", "s", "q", "space t", "space a", "space f",
    "space n",
];

/// One thing that a person does with the panel open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Done {
    Key(&'static str),
    Wheel(i32),
}

/// What is let go of all that was done behind a key, once the core has answered that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LetGo {
    Nothing,
    /// The wheel only scrolls, and stays.
    TheKeys,
    All,
}

#[test]
fn what_is_pressed_ahead_of_the_answers_does_what_it_does_behind_them() {
    for seed in SEEDS {
        let mut chance = Chance(seed);
        let mut ahead = desk_with_changes(seed);
        let mut patient = desk_with_changes(seed);
        let _programs =
            [&ahead, &patient].map(|desk| EndWithTheTest(desk.core.task_agents.programs.clone()));
        let mut so_far = format!("seed {seed}:");
        for step in 0..12 {
            if chance.is_one_in(3) {
                so_far += &an_agent_acts(&[&ahead, &patient], step, &mut chance);
            }
            if chance.is_one_in(3) {
                so_far += &a_task_goes_on(&[&ahead, &patient], step, &mut chance);
            }
            take_all_that_is_told(&mut ahead);
            take_all_that_is_told(&mut patient);
            let done = do_ahead(&mut ahead, &some_done_by(&mut chance));
            so_far += &format!(" {done:?}");
            do_one_by_one(&mut patient, &done, &so_far);

            assert_the_same(&ahead, &patient, &so_far);
            for desk in [&mut ahead, &mut patient] {
                open_the_panel_again(desk);
            }
        }
    }
}

/// A desk whose panel is open in a window of 8 rows, on a file with two functions of one name, both changed by an agent,
/// and on two files that the agent made.
/// Three tasks are at work, and with every other `seed` the agent of the first is the one that changed all that.
fn desk_with_changes(seed: u64) -> Desk {
    let mut desk = Desk::on_the_file(TWO_NEW);
    desk.view.take(Input::Resize { rows: 8 });
    desk.core.task_agents.programs.run_on_when_stopped();
    for _ in 0..3 {
        desk.press("space t g o enter");
    }
    if seed % 2 == 1 {
        desk.core.task_agents.connects(0);
        desk.core.task_agents.calls(0, "nodes");
    }
    for which in 0..FUNCTIONS {
        an_agent_writes_a_function(&desk, A_PATH, which, 100 + which);
    }
    desk.core.agent_makes_a_file("src/made.rs", "fn new() {}\n");
    desk.core.agent_makes_a_file("src/more.rs", "fn new() {}\n");
    take_all_that_is_told(&mut desk);
    desk.press("space r");
    desk
}

/// The programs of a desk, which run on when they are stopped. They end with this value, also where the test fails: a core
/// waits for them when it ends.
struct EndWithTheTest(TestPrograms);

impl Drop for EndWithTheTest {
    fn drop(&mut self) {
        (0..self.0.started().len()).for_each(|program| self.0.ends(program));
    }
}

/// The same is done at each of `desks`: a function is written anew, or a file is made.
fn an_agent_acts(desks: &[&Desk], step: usize, chance: &mut Chance) -> String {
    let which = chance.below(FUNCTIONS);
    let file = [A_PATH, A_PATH, "src/made.rs", "src/a_new_one.rs"][chance.below(4)];
    for desk in desks {
        if file == "src/a_new_one.rs" {
            let name = format!("src/a_new_one_{step}.rs");
            desk.core.agent_makes_a_file(&name, "fn new() {}\n");
        } else {
            an_agent_writes_a_function(desk, file, which, step);
        }
    }
    format!(" (an agent in {file}, {which})")
}

fn an_agent_writes_a_function(desk: &Desk, file: &str, which: usize, step: usize) {
    let text = format!("fn new() {{\n        // by an agent, {step}\n    }}");
    desk.core
        .agent_tries_to_replace_a_function(file, which, &text);
}

/// The same is done at each of `desks`: the agent of a task calls a tool, says something or ends, or another window has
/// a task forgotten, which the core does only when that is over, or gives one.
fn a_task_goes_on(desks: &[&Desk], step: usize, chance: &mut Chance) -> String {
    let programs = desks[0].core.task_agents.programs.started().len();
    let (program, what) = (chance.below(programs), chance.below(5));
    for desk in desks {
        let agents = &desk.core.task_agents;
        match what {
            0 => agents.calls(program, "replace_node"),
            1 => agents.says(program, &format!("one\ntwo\nthree {step}")),
            2 => agents.is_done(program, &format!("done {step}")),
            3 => {
                let task = program as u64 + 1;
                answer(&desk.core.protocol, Request::ForgetTask { task });
            }
            _ => another_window_gives_a_task(desk),
        }
    }
    format!(" (task {program}, {what})")
}

/// Nothing is given where 4 tasks are at work.
fn another_window_gives_a_task(desk: &Desk) {
    let block = &desk.view.blocks()[0];
    let request = Request::GiveTask {
        document: "main".to_string(),
        block: block.number,
        version: block.version.clone(),
        last_change: block.last_change,
        finding: block.finding,
        range: (0, 0),
        instruction: "another".to_string(),
        asked: WireAsked::AChange,
    };
    answer(&desk.core.protocol, request);
}

/// Up to 6 keys and turns of the wheel. Behind an `enter` or a `q` there is only the wheel, as a key would be for the
/// code. Behind a `space t` the keys are an instruction, and an `enter` gives it. No `g`
/// comes at once behind a `y`: the core may list a file for a moment longer that the `y` has deleted. Nor does an `enter`
/// behind a `space a` or a `space f`: the core reads the repository meanwhile, so there may be no row yet to take. Nor
/// behind a `space n`, which would make a file of no use here.
fn some_done_by(chance: &mut Chance) -> Vec<Done> {
    let mut some = Vec::new();
    for _ in 0..1 + chance.below(6) {
        let key = Done::Key(KEYS[chance.below(KEYS.len())]);
        let turned = i32::try_from(chance.below(9)).unwrap() - 4;
        let is_there = |key| some.contains(&Done::Key(key));
        let is_over = is_there("enter") || is_there("q");
        let is_the_wheel = chance.is_one_in(4) || is_over;
        let reads_too_soon = key == Done::Key("g") && is_there("y");
        let finds = is_there("space a") || is_there("space f");
        let accepts_the_line = key == Done::Key("enter") && (finds || is_there("space n"));
        some.push(if is_the_wheel || reads_too_soon || accepts_the_line {
            Done::Wheel(turned)
        } else {
            key
        });
    }
    some
}

/// Does all of `some` with no answer between them, and then takes the answers. Where a question is shown at once, what is
/// behind it would be an answer to that: it is left out. Gives what was done.
fn do_ahead(desk: &mut Desk, some: &[Done]) -> Vec<Done> {
    let mut done = Vec::new();
    for one in some {
        match one {
            Done::Key(key) => desk.press_with_the_reply_held(key),
            Done::Wheel(rows) => desk.view.take(Input::Wheel { rows: *rows }),
        }
        done.push(*one);
        if is_asking(desk) {
            break;
        }
    }
    desk.let_the_reply_come();
    take_all_that_is_told(desk);
    done
}

/// Does each of `some` once all is answered that was done before it, but for what is let go.
fn do_one_by_one(desk: &mut Desk, some: &[Done], so_far: &str) {
    let mut let_go = LetGo::Nothing;
    for one in some {
        match (one, let_go) {
            (_, LetGo::All) | (Done::Key(_), LetGo::TheKeys) => continue,
            (Done::Key(key), LetGo::Nothing) => {
                let_go = press_and_see_what_is_let_go(desk, key, so_far);
            }
            (Done::Wheel(rows), _) => desk.view.take(Input::Wheel { rows: *rows }),
        }
    }
}

fn press_and_see_what_is_let_go(desk: &mut Desk, key: &str, so_far: &str) -> LetGo {
    let before = desk.view.frame().panel;
    let heard = desk.link.messages_given();
    desk.press(key);
    take_all_that_is_told(desk);
    if key == "g" && !has_lost_a_task(&heard) {
        assert_nothing_new_was_read(before, desk.view.frame().panel, so_far);
    }
    let messages = desk.link.messages_given();
    let mut answers = messages[heard.len()..].iter();
    if is_asking(desk) || answers.clone().any(is_a_list_to_show) && key == "g" {
        LetGo::All
    } else if answers.any(is_of_a_row_that_stays) {
        LetGo::TheKeys
    } else {
        LetGo::Nothing
    }
}

/// Where the code has not changed since, `g` shows the same rows with the cursor on the same one. The columns may be
/// narrower.
fn assert_nothing_new_was_read(before: Option<Panel>, after: Option<Panel>, so_far: &str) {
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    if !before.title.contains(CHANGED_SINCE) {
        assert_eq!(in_words(&after), in_words(&before), "{so_far}");
    }
}

/// Whether a task was there when the panel read its list, of which `messages` tell, or came since, and is not there now.
/// Its header stays until the list is read again.
fn has_lost_a_task(messages: &[Message]) -> bool {
    let numbers = |message: &Message| match message {
        Message::Push(Push::Tasks { tasks, .. }) => {
            Some(tasks.iter().map(|task| task.number).collect::<Vec<_>>())
        }
        _ => None,
    };
    let read = messages.iter().rposition(is_a_list_to_show).unwrap_or(0);
    let told_before = messages[..read].iter().rev().find_map(numbers);
    let told_since = messages[read..].iter().filter_map(numbers);
    let now = messages.iter().rev().find_map(numbers).unwrap_or_default();
    let mut told = told_before.into_iter().chain(told_since).flatten();
    told.any(|task| !now.contains(&task))
}

fn in_words(panel: &Panel) -> (String, Vec<String>, Option<usize>) {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let rows = panel.rows.iter().map(|row| words(&row.text));
    (panel.title.clone(), rows.collect(), panel.cursor)
}

fn is_a_list_to_show(message: &Message) -> bool {
    matches!(message, Message::Reply(Reply::Ok(Answer::ToReview { .. })))
}

/// Whether a row was not decided, as it changed since it was read or cannot be turned back.
fn is_of_a_row_that_stays(message: &Message) -> bool {
    match message {
        Message::Reply(Reply::Ok(Answer::Accepted { changed, .. })) => !changed.is_empty(),
        Message::Reply(Reply::Ok(Answer::Rejected {
            changed, refused, ..
        })) => !changed.is_empty() || !refused.is_empty(),
        _ => false,
    }
}

fn is_asking(desk: &Desk) -> bool {
    desk.view.context("prompt") == Some("question")
}

fn assert_the_same(ahead: &Desk, patient: &Desk, so_far: &str) {
    assert_eq!(decided(ahead), decided(patient), "{so_far}");
    assert_eq!(shown(ahead), shown(patient), "{so_far}");
    assert_eq!(ahead.text(), patient.text(), "{so_far}");
}

/// What was accepted, rejected and forgotten, in order.
fn decided(desk: &Desk) -> Vec<Request> {
    let mut asked = desk.link.requests_seen();
    asked.retain(|request| {
        matches!(
            request,
            Request::Accept { .. } | Request::Reject { .. } | Request::ForgetTask { .. }
        )
    });
    asked
}

/// What a person sees and where the cursor is, without the notices: a key takes one away, and one from the line does not.
/// Nor are the rows of the code compared: a notice above a prompt takes one of them.
fn shown(desk: &Desk) -> impl PartialEq + Debug {
    let frame = desk.view.frame();
    let question = is_asking(desk).then_some(frame.status);
    let label = frame.choices.map(|choices| choices.label);
    let selected = desk.view.covered();
    (frame.panel, question, label, frame.prompt, selected)
}

/// An `enter`, a `q` or a `space t` has closed the panel, and the last has left a prompt open.
fn open_the_panel_again(desk: &mut Desk) {
    if desk.view.frame().prompt.is_some() {
        desk.press("escape");
    }
    if desk.view.frame().panel.is_none() {
        desk.press("space r");
        take_all_that_is_told(desk);
    }
}

/// The news of the tasks too, which has no number to wait for: the list as it is now is told once more.
fn take_all_that_is_told(desk: &mut Desk) {
    push_tasks(&desk.core.protocol);
    desk.take_all_that_is_told();
}
