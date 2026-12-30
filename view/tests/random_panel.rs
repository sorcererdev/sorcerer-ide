//! Keys and the wheel in the panel, all of them ahead of the core's answers, do what they do for a person who waits for
//! each answer. Only what is behind a question, a new list or a row that is not as it was read does nothing.
//!
//! So an accept, a reject and a yes are always for the row or the question that the person saw when they pressed the
//! key. Two desks on cores of their own show it: at the one all is pressed at once, at the other one by one. The keys
//! and what the agents do meanwhile come from fixed seeds.

mod support;

use sorcerer_ide::protocol::messages::{Answer, Message, Reply, Request};
use sorcerer_ide_view::frame::{Frame, Panel};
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
const KEYS: [&str; 21] = [
    "j", "j", "j", "k", "k", "tab", "ctrl-d", "ctrl-u", "a", "a", "a", "x", "x", "x", "y", "y",
    "n", "g", "u", "ctrl-r", "enter",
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
        let mut ahead = desk_with_changes();
        let mut patient = desk_with_changes();
        let mut so_far = format!("seed {seed}:");
        for step in 0..12 {
            if chance.is_one_in(3) {
                so_far += &an_agent_acts(&[&ahead, &patient], step, &mut chance);
                ahead.take_all_that_is_told();
                patient.take_all_that_is_told();
            }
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
fn desk_with_changes() -> Desk {
    let mut desk = Desk::on_the_file(TWO_NEW);
    desk.view.take(Input::Resize { rows: 8 });
    for which in 0..FUNCTIONS {
        an_agent_writes_a_function(&desk, A_PATH, which, 100 + which);
    }
    desk.core.agent_makes_a_file("src/made.rs", "fn new() {}\n");
    desk.core.agent_makes_a_file("src/more.rs", "fn new() {}\n");
    desk.take_all_that_is_told();
    desk.press("space r");
    desk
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

/// Up to 6 keys and turns of the wheel. Behind an `enter` there is only the wheel, as a key would be for the code. No `g`
/// comes at once behind a `y`: the core may list a file for a moment longer that the `y` has deleted.
fn some_done_by(chance: &mut Chance) -> Vec<Done> {
    let mut some = Vec::new();
    for _ in 0..1 + chance.below(6) {
        let key = Done::Key(KEYS[chance.below(KEYS.len())]);
        let turned = i32::try_from(chance.below(9)).unwrap() - 4;
        let is_the_wheel = chance.is_one_in(4) || some.contains(&Done::Key("enter"));
        let reads_too_soon = key == Done::Key("g") && some.contains(&Done::Key("y"));
        some.push(if is_the_wheel || reads_too_soon {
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
    desk.take_all_that_is_told();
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
    let heard = desk.link.messages_given().len();
    desk.press(key);
    desk.take_all_that_is_told();
    if key == "g" {
        assert_nothing_new_was_read(before, desk.view.frame().panel, so_far);
    }
    let messages = desk.link.messages_given();
    let answers = || messages[heard..].iter();
    if is_asking(desk) || answers().any(is_a_list_to_show) && key == "g" {
        LetGo::All
    } else if answers().any(is_of_a_row_that_stays) {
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

/// What was accepted and rejected, in order.
fn decided(desk: &Desk) -> Vec<Request> {
    let mut asked = desk.link.requests_seen();
    asked.retain(|request| matches!(request, Request::Accept { .. } | Request::Reject { .. }));
    asked
}

/// The frame without its status: a key takes a notice away, and one from the line does not.
fn shown(desk: &Desk) -> Frame {
    let frame = desk.view.frame();
    let status = if is_asking(desk) {
        frame.status
    } else {
        String::new()
    };
    Frame { status, ..frame }
}

/// An `enter` has closed the panel.
fn open_the_panel_again(desk: &mut Desk) {
    if desk.view.frame().panel.is_none() {
        desk.press("space r");
        desk.take_all_that_is_told();
    }
}
