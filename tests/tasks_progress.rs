//! What a task says of its agent while that is at work: what it does now, and what it has written so far. And how often the
//! windows are told of it.

mod support;

use std::time::Duration;

use serde_json::json;
use sorcerer_ide::documents::BlockNumber;
use sorcerer_ide::tasks::commands::changes_were_followed::changes_were_followed;
use sorcerer_ide::tasks::commands::end_news::end_news;
use sorcerer_ide::tasks::commands::note_the_ends::note_the_ends;
use sorcerer_ide::tasks::commands::say_its_block::say_its_block;
use sorcerer_ide::tasks::commands::wait_for_news::wait_for_news;
use sorcerer_ide::tasks::queries::news_due::{NewsDue, news_due};
use sorcerer_ide::tasks::{Doing, State, TaskNumber};
use sorcerer_ide::workspace::EventsAnnounced;
use support::partly::{
    begins_to_call, begins_to_speak, calls_with, says_in_pieces, speaks_on, thinks,
};
use support::task_core::{TaskCore, answers, calls, says};

/// The most that is kept of what an agent said last.
const LONGEST_WORDS: usize = 8 * 1024;

fn with_a_task() -> TaskCore {
    let core = TaskCore::new();
    core.gives("x");
    core.connects(0).unwrap();
    core
}

impl TaskCore {
    /// What the first task does and has said once its program has printed `output` too.
    fn after(&self, output: impl AsRef<[u8]>) -> (Doing, String) {
        self.programs.prints(0, output);
        let task = self.task(1);
        (task.doing, task.words)
    }
}

fn call(tool: &str, about: Option<&str>) -> Doing {
    Doing::Calls {
        tool: tool.to_string(),
        about: about.map(str::to_string),
    }
}

fn now_says(words: &str) -> (Doing, String) {
    (Doing::Says, words.to_string())
}

#[test]
fn what_it_does_follows_what_it_prints() {
    let core = with_a_task();
    let none = String::new;
    assert_eq!(core.after(""), (Doing::Thinks, none()), "from the start");

    let reads = |about| call("read_node", about);
    assert_eq!(
        core.after(begins_to_call("read_node")),
        (reads(None), none())
    );
    let whole = calls_with("read_node", &json!({"file": "src/clock.rs"}));
    let read = reads(Some("src/clock.rs"));
    assert_eq!(core.after(whole), (read.clone(), none()));
    assert_eq!(core.after(thinks()), (Doing::Thinks, none()));

    assert_eq!(core.after(begins_to_call("nodes")).0, call("nodes", None));
    let begun = core.after(begins_to_speak() + &speaks_on("\n "));
    assert_eq!(begun, (call("nodes", None), none()), "no letter yet");
    assert_eq!(core.after(speaks_on("I lo")), now_says("I lo"));
    assert_eq!(core.after(speaks_on("ok ")), now_says("I look"));
    assert_eq!(core.after(speaks_on("now.")), now_says("I look now."));
    assert_eq!(core.after(says("\n I look now.")), now_says("I look now."));

    let (doing, words) = core.after(begins_to_call("find"));
    assert_eq!((doing, words.as_str()), (call("find", None), "I look now."));
    let begun = core.after(begins_to_speak() + &speaks_on(" "));
    assert_eq!(begun, (call("find", None), "I look now.".to_string()));
    assert_eq!(core.after(speaks_on("Done")), now_says("Done"));
}

#[test]
fn a_thought_after_words_is_a_thought() {
    let core = with_a_task();
    core.after(says_in_pieces(&["I ", "look."]));
    assert_eq!(core.after(thinks()), (Doing::Thinks, "I look.".to_string()));
}

/// A program that prints no parts tells the same at the end of each.
#[test]
fn whole_sayings_and_calls_are_told_too() {
    let core = with_a_task();
    assert_eq!(core.after(says("I look.")), now_says("I look."));
    let called = core.after(calls("mcp__sorcerer__nodes"));
    assert_eq!(called, (call("nodes", None), "I look.".to_string()));
    core.after(answers("Done."));
    core.programs.ends(0);
    assert_eq!(core.after(""), now_says("Done."));
}

#[test]
fn a_tool_is_at_work_from_the_begin_of_its_call() {
    let core = with_a_task();
    core.after(thinks());
    assert_eq!(core.task(1).state, State::Working { tool: None });
    core.after(begins_to_call("nodes"));
    let tool = Some("nodes".to_string());
    assert_eq!(core.task(1).state, State::Working { tool });
}

#[test]
fn long_words_end_at_a_whole_letter() {
    let core = with_a_task();
    let long = "é".repeat(LONGEST_WORDS);
    let whole = "é".repeat(LONGEST_WORDS / 2);
    let odd = format!("x{}", "é".repeat(LONGEST_WORDS / 2 - 1));

    let pieces = [&long[..3000], &long[3000..9000], &long[9000..]];
    assert_eq!(core.after(says_in_pieces(&pieces)), now_says(&whole));
    core.after(begins_to_speak() + &speaks_on("x"));
    assert_eq!(core.after(speaks_on(&long)), now_says(&odd));
    assert_eq!(core.after(speaks_on("more")), now_says(&odd));
}

/// What is kept of a saying in pieces is what is kept of the whole, also where blanks stand at the cut.
#[test]
fn the_pieces_and_the_whole_are_the_same() {
    let core = with_a_task();
    let long = format!("{}{}z", "x".repeat(LONGEST_WORDS - 3), " ".repeat(20));
    let (start, end) = long.split_at(LONGEST_WORDS + 5);
    core.after(begins_to_speak() + &speaks_on(start));
    let in_pieces = core.after(speaks_on(end));
    assert_eq!(core.after(says(&long)), in_pieces);
}

#[test]
fn one_that_is_stopped_while_it_speaks_says_no_more_after_its_end() {
    let core = with_a_task();
    core.programs.run_on_when_stopped();
    core.gives("y");
    core.programs
        .prints(1, begins_to_speak() + &speaks_on("I be"));
    core.stops(2).unwrap();
    core.programs.prints(1, speaks_on("gin"));
    assert_eq!(core.task(2).state, State::Stopping);
    core.programs.ends(1);
    core.programs.prints(1, speaks_on(" again"));
    let task = core.task(2);
    assert_eq!(
        (task.state, task.words.as_str()),
        (State::Stopped, "I begin")
    );
}

const APART: Duration = Duration::from_millis(100);

/// A task whose news is told every 100 ms at most, and that was told of just now.
fn told_just_now() -> TaskCore {
    let core = TaskCore::with_news_apart(APART);
    core.gives("x");
    core.connects(0).unwrap();
    say_its_block(&core.tasks, TaskNumber(1), BlockNumber(1)).unwrap();
    assert_eq!(
        news_due(&core.tasks),
        NewsDue::Now,
        "the first is told at once"
    );
    wait_for_news(&core.tasks).unwrap();
    assert_eq!(news_due(&core.tasks), NewsDue::Nothing);
    core
}

fn in_ms(ms: u64) -> NewsDue {
    NewsDue::In(Duration::from_millis(ms))
}

#[test]
fn a_piece_waits_until_its_time() {
    let core = told_just_now();
    core.clock.forward_by(Duration::from_millis(40));
    core.after(begins_to_speak() + &speaks_on("I"));
    assert_eq!(news_due(&core.tasks), in_ms(60));
    core.clock.forward_by(Duration::from_millis(59));
    core.after(speaks_on(" look"));
    assert_eq!(news_due(&core.tasks), in_ms(1), "more news is no later");
    core.clock.forward_by(Duration::from_millis(1));
    assert_eq!(news_due(&core.tasks), NewsDue::Now);

    let news = wait_for_news(&core.tasks).unwrap();
    assert_eq!(news[0].words, "I look");
    core.after(speaks_on("."));
    assert_eq!(news_due(&core.tasks), in_ms(100), "counted from then");
}

#[test]
fn an_end_is_told_at_once() {
    let core = told_just_now();
    core.after(speaks_on("I") + &answers("Done."));
    assert_eq!(news_due(&core.tasks), in_ms(100));
    core.programs.ends(0);
    assert_eq!(news_due(&core.tasks), NewsDue::Now);
    assert!(wait_for_news(&core.tasks).unwrap()[0].state.is_over());
    assert_eq!(news_due(&core.tasks), NewsDue::Nothing);

    note_the_ends(&core.tasks, EventsAnnounced(3));
    changes_were_followed(&core.tasks, EventsAnnounced(3));
    assert_eq!(news_due(&core.tasks), NewsDue::Now, "it can be written");
}

/// Once one task is over, another that writes on is told at its pace.
#[test]
fn an_end_that_was_told_hurries_nothing() {
    let core = told_just_now();
    core.gives("y");
    core.programs.ends(0);
    wait_for_news(&core.tasks).unwrap();
    core.programs.prints(1, says("I"));
    assert_eq!(news_due(&core.tasks), in_ms(100));
}

#[test]
fn a_clock_that_is_set_back_holds_nothing_up() {
    let core = told_just_now();
    core.clock.back(500);
    core.after(says("I look."));
    assert_eq!(news_due(&core.tasks), in_ms(100));
}

/// The clock stands still here, so only the wait itself can end.
#[test]
fn whoever_waits_is_told_once_the_time_has_passed() {
    let core = TaskCore::with_news_apart(Duration::from_millis(1));
    core.gives("x");
    wait_for_news(&core.tasks).unwrap();
    core.after(says("I look."));
    assert_eq!(news_due(&core.tasks), in_ms(1));
    let news = wait_for_news(&core.tasks).unwrap();
    assert_eq!(news[0].words, "I look.");
}

#[test]
fn the_last_news_is_told_once_the_news_ends() {
    let core = told_just_now();
    core.after(says("I look."));
    end_news(&core.tasks);
    assert!(wait_for_news(&core.tasks).is_some());
    assert_eq!(wait_for_news(&core.tasks), None);
}
