//! What an agent at work writes, on the wire: a small push with what was added, for whoever says that it hears those. The test
//! itself does what the thread of the program does, and writes what the program prints.

mod support;

use serde_json::{Value, json};
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::commands::push_tasks::push_tasks;
use sorcerer_ide::protocol::main::Watched;
use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, Request, WhoWatches, WireDoing, WireProgress, WireTask,
};
use sorcerer_ide::tasks::Doing;
use sorcerer_ide::tasks::queries::tasks_now::tasks_now;
use support::partly::{
    begins_to_call, begins_to_speak, calls_with, says_in_pieces, speaks_on, thinks,
};
use support::task_core::{answers, connects, says, ticket_of};
use support::watched_core::{WatchedCore, next};

/// A core with a question that is at no code, whose agent is connected and thinks.
fn with_a_question() -> WatchedCore {
    let core = WatchedCore::in_memory();
    asks(&core);
    connects(&core.agents, ticket_of(&core.programs, 0)).unwrap();
    core.programs.prints(0, thinks());
    core
}

fn asks(core: &WatchedCore) {
    let asked = json!({"ask": "give_at_no_code", "asked": "an_answer", "instruction": "why"});
    let given = answer(&core.protocol, serde_json::from_value(asked).unwrap());
    assert!(
        matches!(given, Reply::Ok(Answer::TaskGiven { .. })),
        "{given:?}"
    );
}

/// The tasks as one window has them: those of the last list, with each small push since.
struct Window {
    watched: Watched,
    tasks: Vec<WireTask>,
}

impl Window {
    /// One that has just opened, and has taken the first list.
    fn open(core: &WatchedCore) -> Window {
        let mut window = Window {
            watched: core.watching("main"),
            tasks: Vec::new(),
        };
        window.takes_a_list();
        window
    }

    fn takes_a_list(&mut self) {
        match next(&self.watched) {
            Message::Push(Push::Tasks { tasks, .. }) => self.tasks = tasks,
            other => panic!("expected all tasks, got {other:?}"),
        }
    }

    /// Takes a small push, each part of which has to fit.
    fn takes_progress(&mut self) -> Vec<WireProgress> {
        let Message::Push(Push::Progress { tasks }) = next(&self.watched) else {
            panic!("expected progress");
        };
        for progress in &tasks {
            let of = |task: &&mut WireTask| task.number == progress.task;
            let task = self.tasks.iter_mut().find(of).unwrap();
            *task = task.after(progress).unwrap();
        }
        tasks
    }

    fn words(&self) -> &str {
        &self.tasks[0].words
    }

    /// Checks that it has what the core has.
    fn has_all_of(&self, core: &WatchedCore) {
        let now = tasks_now(&core.tasks);
        let words: Vec<&str> = now.iter().map(|task| &*task.words).collect();
        let here: Vec<&str> = self.tasks.iter().map(|task| &*task.words).collect();
        assert_eq!(here, words);
        let says = |task: &WireTask| task.doing.as_ref().unwrap().is == "says";
        let here: Vec<bool> = self.tasks.iter().map(says).collect();
        let now: Vec<bool> = now.iter().map(|task| task.doing == Doing::Says).collect();
        assert_eq!(here, now);
    }
}

fn prints(core: &WatchedCore, output: impl AsRef<[u8]>) {
    core.programs.prints(0, output);
    push_tasks(&core.protocol);
}

fn says_it() -> WireDoing {
    WireDoing {
        is: "says".to_string(),
        tool: None,
        about: None,
    }
}

fn from(from: usize, text: &str) -> [WireProgress; 1] {
    [WireProgress {
        task: 1,
        doing: says_it(),
        from,
        text: text.to_string(),
    }]
}

#[test]
fn what_was_added_is_told_and_not_all_of_it_again() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut window = Window::open(&core);
        assert_eq!(window.tasks[0].state, "working");

        prints(&core, begins_to_speak() + &speaks_on("A clock "));
        assert_eq!(window.takes_progress(), from(0, "A clock"));
        prints(&core, speaks_on("can be set"));
        assert_eq!(window.takes_progress(), from(7, " can be set"));
        prints(&core, speaks_on(" back"));
        assert_eq!(window.takes_progress(), from(18, " back"));
        window.has_all_of(&core);
    });
}

#[test]
fn a_saying_in_place_of_another_begins_where_the_two_part() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut window = Window::open(&core);
        prints(&core, says_in_pieces(&["I look at né."]));
        window.takes_progress();

        prints(&core, begins_to_speak() + &speaks_on("I look at nê."));
        // The two letters have their first byte in common, and no letter is cut.
        assert_eq!(window.takes_progress(), from(11, "ê."));
        window.has_all_of(&core);
        prints(&core, begins_to_speak() + &speaks_on("Done."));
        assert_eq!(window.takes_progress(), from(0, "Done."));
        prints(&core, begins_to_speak() + &speaks_on("Do"));
        assert_eq!(window.takes_progress(), from(2, ""));
        window.has_all_of(&core);
    });
}

#[test]
fn a_call_and_a_thought_are_told_with_no_words() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut window = Window::open(&core);
        prints(&core, says_in_pieces(&["I look."]));
        window.takes_progress();

        prints(&core, begins_to_call("read_node"));
        let told = serde_json::to_value(window.takes_progress()).unwrap();
        let begun = json!({"is": "calls", "tool": "read_node"});
        let expected = |doing: Value| json!([{"task": 1, "doing": doing, "from": 7, "text": ""}]);
        assert_eq!(told, expected(begun));
        assert_eq!(window.tasks[0].tool.as_deref(), Some("read_node"));

        prints(
            &core,
            calls_with("read_node", &json!({"file": "src/clock.rs", "node": "1"})),
        );
        let told = serde_json::to_value(window.takes_progress()).unwrap();
        let whole = json!({"is": "calls", "tool": "read_node", "about": "src/clock.rs"});
        assert_eq!(told, expected(whole));

        prints(&core, thinks());
        let told = serde_json::to_value(window.takes_progress()).unwrap();
        assert_eq!(told, expected(json!({"is": "thinks"})));
        assert_eq!(window.words(), "I look.");
        assert_eq!(window.tasks[0].tool.as_deref(), Some("read_node"));
    });
}

/// Two calls can come between two pushes, and then a thought. The list has the tool that was called last.
#[test]
fn what_a_small_push_cannot_say_is_told_with_the_list() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut window = Window::open(&core);
        prints(&core, begins_to_call("find") + &thinks());
        window.takes_a_list();
        assert_eq!(window.tasks[0].tool.as_deref(), Some("find"));
    });
}

#[test]
fn only_the_tasks_with_something_new_are_in_it() {
    let core = with_a_question();
    asks(&core);
    core.programs.prints(1, thinks());
    core.while_serving(|| {
        let mut window = Window::open(&core);
        prints(&core, says("One."));
        assert_eq!(window.takes_progress(), from(0, "One."));
        core.programs.prints(1, says("Two."));
        prints(&core, says("One and a half."));
        let told = window.takes_progress();
        assert_eq!(told.len(), 2);
        window.has_all_of(&core);
    });
}

#[test]
fn a_window_that_opens_meanwhile_has_all_the_words() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut first = Window::open(&core);
        prints(&core, begins_to_speak() + &speaks_on("A clock"));
        first.takes_progress();
        // This is said before the second opens, and pushed after.
        core.programs.prints(0, speaks_on(" can"));

        let mut second = Window::open(&core);
        first.takes_a_list();
        assert_eq!(
            (first.words(), second.words()),
            ("A clock can", "A clock can")
        );

        prints(&core, speaks_on(" be set"));
        for window in [&mut first, &mut second] {
            assert_eq!(window.takes_progress(), from(11, " be set"));
            window.has_all_of(&core);
        }
    });
}

#[test]
fn an_end_and_a_new_task_are_told_with_the_list() {
    let core = with_a_question();
    core.while_serving(|| {
        let mut window = Window::open(&core);
        prints(&core, answers("Done."));
        window.takes_a_list();
        core.programs.ends(0);
        push_tasks(&core.protocol);
        window.takes_a_list();
        assert_eq!(window.tasks[0].state, "done");
        assert_eq!(window.tasks[0].doing, None, "it does nothing any more");

        asks(&core);
        push_tasks(&core.protocol);
        window.takes_a_list();
        assert_eq!(window.tasks.len(), 2);
    });
}

#[test]
fn progress_in_json() {
    let progress = Push::Progress {
        tasks: vec![WireProgress {
            task: 2,
            doing: says_it(),
            from: 12,
            text: " back".to_string(),
        }],
    };
    let line = r#"{"push":"progress","tasks":[{"task":2,"doing":{"is":"says"},"from":12,"text":" back"}]}"#;
    assert_eq!(serde_json::to_string(&progress).unwrap(), line);
    let read: Message = serde_json::from_str(line).unwrap();
    assert_eq!(read, Message::Push(progress));
}

/// The first line of the program names folders and a conversation, and the ticket is on its command line.
#[test]
fn a_small_push_has_nothing_private() {
    let core = with_a_question();
    let ticket = ticket_of(&core.programs, 0).digits().to_string();
    core.while_serving(|| {
        let watched = core.watching("main");
        next(&watched);
        let private = format!("/home/somebody {ticket}");
        let first =
            json!({"type": "system", "subtype": "init", "cwd": private, "session_id": private});

        prints(&core, format!("{first}\n") + &speaks_on("A clock"));
        let push = next(&watched);
        assert!(matches!(push, Message::Push(Push::Progress { .. })));
        let said = serde_json::to_string(&push).unwrap();
        for word in ["/home", "somebody", &*ticket] {
            assert!(!said.contains(word), "{word}");
        }
    });
}

#[test]
fn a_watch_says_whether_it_hears_progress() {
    for (progress, line) in [
        (false, r#"{"ask":"watch","document":"main"}"#),
        (true, r#"{"ask":"watch","document":"main","progress":true}"#),
    ] {
        let document = "main".to_string();
        let watch = Request::Watch { document, progress };
        assert_eq!(serde_json::to_string(&watch).unwrap(), line);
        assert_eq!(serde_json::from_str::<Request>(line).unwrap(), watch);
    }
}

#[test]
fn progress_is_for_whoever_hears_it_whichever_document_they_watch() {
    let progress = Push::Progress { tasks: vec![] };
    for document in ["main", "notes"] {
        for hears in [true, false] {
            let who = WhoWatches {
                document: document.to_string(),
                progress: hears,
            };
            assert_eq!(progress.is_for(&who), hears);
        }
    }
}

/// One of another list, as where a push was missed, or one that would cut a letter.
#[test]
fn progress_that_does_not_fit_changes_nothing() {
    let core = with_a_question();
    core.programs.prints(0, says("né"));
    let task = core.while_serving(|| Window::open(&core).tasks.remove(0));
    for (at, fits) in [(0, true), (1, true), (2, false), (3, true), (4, false)] {
        let [progress] = from(at, "x");
        assert_eq!(task.after(&progress).is_some(), fits, "{at}");
    }
}
