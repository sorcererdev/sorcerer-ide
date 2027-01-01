//! The end of a task is written only once all that happened before it was followed, so that its changes can be counted.

mod support;

use sorcerer_ide::documents::BlockNumber;
use sorcerer_ide::tasks::commands::changes_were_followed::changes_were_followed;
use sorcerer_ide::tasks::commands::end_news::end_news;
use sorcerer_ide::tasks::commands::note_the_ends::note_the_ends;
use sorcerer_ide::tasks::commands::say_its_block::say_its_block;
use sorcerer_ide::tasks::commands::take_the_end::take_the_end;
use sorcerer_ide::tasks::commands::wait_for_news::wait_for_news;
use sorcerer_ide::tasks::{Changes, TaskNumber};
use sorcerer_ide::workspace::EventsAnnounced;
use support::task_core::{TaskCore, answers};

const FIRST: TaskNumber = TaskNumber(1);

/// A core whose first task, which block 1 asks for, is done.
fn with_a_task_done() -> TaskCore {
    let core = TaskCore::new();
    core.gives("make now monotonic");
    say_its_block(&core.tasks, FIRST, BlockNumber(1)).unwrap();
    is_done(&core);
    core
}

fn is_done(core: &TaskCore) {
    core.connects(0).unwrap();
    core.programs.prints(0, answers("Done."));
    core.programs.ends(0);
}

#[test]
fn an_end_is_given_once_all_before_it_was_followed() {
    let core = with_a_task_done();
    assert_eq!(take_the_end(&core.tasks, FIRST), None, "nobody noted it");

    note_the_ends(&core.tasks, EventsAnnounced(3));
    assert_eq!(take_the_end(&core.tasks, FIRST), None);
    changes_were_followed(&core.tasks, EventsAnnounced(2));
    assert_eq!(take_the_end(&core.tasks, FIRST), None);

    changes_were_followed(&core.tasks, EventsAnnounced(3));
    assert!(take_the_end(&core.tasks, FIRST).is_some());
    assert_eq!(take_the_end(&core.tasks, FIRST), None, "it is given once");
}

#[test]
fn what_was_followed_before_it_was_noted_counts() {
    let core = with_a_task_done();

    changes_were_followed(&core.tasks, EventsAnnounced(4));
    note_the_ends(&core.tasks, EventsAnnounced(4));

    assert!(take_the_end(&core.tasks, FIRST).is_some());
}

/// A person who types on makes an event with each key.
#[test]
fn what_is_changed_after_the_end_holds_nothing_up() {
    let core = with_a_task_done();

    note_the_ends(&core.tasks, EventsAnnounced(3));
    note_the_ends(&core.tasks, EventsAnnounced(9));
    changes_were_followed(&core.tasks, EventsAnnounced(3));

    assert!(take_the_end(&core.tasks, FIRST).is_some());
}

#[test]
fn a_task_at_work_has_no_end_to_note() {
    let core = TaskCore::new();
    core.gives("make now monotonic");
    say_its_block(&core.tasks, FIRST, BlockNumber(1)).unwrap();

    note_the_ends(&core.tasks, EventsAnnounced(1));
    changes_were_followed(&core.tasks, EventsAnnounced(1));
    is_done(&core);
    assert_eq!(take_the_end(&core.tasks, FIRST), None);

    note_the_ends(&core.tasks, EventsAnnounced(5));
    assert_eq!(take_the_end(&core.tasks, FIRST), None, "4 came since");
}

/// Whoever writes the ends is told that one can be written now.
#[test]
fn it_is_news_that_the_changes_were_followed() {
    let core = with_a_task_done();
    note_the_ends(&core.tasks, EventsAnnounced(3));
    wait_for_news(&core.tasks).unwrap();

    changes_were_followed(&core.tasks, EventsAnnounced(2));
    changes_were_followed(&core.tasks, EventsAnnounced(3));

    end_news(&core.tasks);
    let news = wait_for_news(&core.tasks).unwrap();
    assert_eq!(news[0].changes, Changes::AllFollowed);
    assert_eq!(wait_for_news(&core.tasks), None, "it is one piece of news");
}
