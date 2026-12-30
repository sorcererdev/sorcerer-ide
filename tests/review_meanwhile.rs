//! A change that an agent makes at the very moment in which a person accepts or rejects: it was in no row that the person
//! read, so it is neither accepted nor taken out.

mod support;

use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use sorcerer_ide::agents::Grant;
use sorcerer_ide::agents::commands::open_session::{OpenSessionRequest, open_session};
use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::DocumentName;
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::platform::ports::clock::Clock;
use sorcerer_ide::review::commands::accept::accept;
use sorcerer_ide::review::commands::follow_changes::follow_changes;
use sorcerer_ide::review::commands::reject::{RejectRequest, reject};
use sorcerer_ide::review::main::Review;
use sorcerer_ide::review::queries::hunks_of_file::hunks_of_file;
use sorcerer_ide::review::queries::to_review::to_review;
use sorcerer_ide::review::{RowSeen, Seen};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, TextEdit, TimeOfTheVersion};
use support::document_core::{Core, file};
use support::review_core::{FIRST, second};

/// A clock that does something once, when it is next asked.
#[derive(Default)]
struct ActingClock {
    then: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Clock for ActingClock {
    fn now(&self) -> SystemTime {
        let then = self.then.lock().unwrap().take();
        if let Some(act) = then {
            act();
        }
        SystemTime::UNIX_EPOCH
    }
}

/// `author` puts `new` in place of the first `old` of the file, and nobody follows it yet.
fn replaces(workspace: &Workspace, author: Author, path: &str, old: &str, new: &str) {
    let now = file_text(workspace, &file(path)).unwrap();
    let start = now.text.find(old).unwrap();
    let edits = vec![TextEdit {
        file: file(path),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: start..start + old.len(),
        text: new.to_string(),
    }];
    edit_text(workspace, &EditTextRequest { edits, author }).unwrap();
}

/// The review of two files, and the rows that the person has read: one of `a.txt`, one of `b.txt`, one of `a.txt`.
struct Read {
    core: Core,
    review: Review,
    rows: Vec<RowSeen>,
}

/// The clock is asked when the first change of session 2, which is in `b.txt`, is caught up with. Just then session 1
/// changes what the first row has.
fn changed_while_caught_up_with() -> Read {
    let core = Core::over("a.txt", "1\n2\n3\n");
    core.disk.write("b.txt", "1\n2\n");
    let clock = Arc::new(ActingClock::default());
    let review = review_with_two_agents(&core, &clock);
    replaces(&core.workspace, FIRST, "a.txt", "1", "one");
    replaces(&core.workspace, FIRST, "a.txt", "3", "three");
    replaces(&core.workspace, FIRST, "b.txt", "1", "one");
    follow_changes(&review, &core.announced.take());
    let rows = vec![
        row(&review, "a.txt", 0),
        row(&review, "b.txt", 0),
        row(&review, "a.txt", 1),
    ];
    replaces(&core.workspace, second(), "b.txt", "2\n", "2\nnew\n");
    let workspace = Arc::clone(&core.workspace);
    let act = move || replaces(&workspace, FIRST, "a.txt", "one", "UNSEEN");
    *clock.then.lock().unwrap() = Some(Box::new(act));
    Read { core, review, rows }
}

fn review_with_two_agents(core: &Core, clock: &Arc<ActingClock>) -> Review {
    let agents = Arc::new(Agents::in_memory(Arc::clone(clock) as Arc<_>));
    for _ in 0..2 {
        let may_call = Grant::default();
        open_session(&agents, &OpenSessionRequest { may_call });
    }
    Review::in_memory(
        Arc::clone(&core.workspace),
        agents,
        Arc::clone(&core.documents),
        Arc::clone(clock) as Arc<_>,
    )
}

/// The hunk `at` of the file as a row of its own.
fn row(review: &Review, path: &str, at: usize) -> RowSeen {
    let hunk = hunks_of_file(review, &file(path))[at].clone();
    RowSeen {
        file: file(path),
        hunks: [hunk.number].into(),
        seen: Seen::of(&[hunk]),
    }
}

#[test]
fn a_change_made_while_a_person_accepts_is_still_to_review() {
    let read = changed_while_caught_up_with();

    accept(&read.review, &read.rows);

    let groups = to_review(&read.review).groups;
    let rows = groups.iter().flat_map(|group| &group.rows);
    let hunks = rows.flat_map(|row| &row.hunks);
    let mut new = hunks.flat_map(|hunk| &hunk.new);
    assert!(new.any(|line| line == "UNSEEN\n"), "{groups:?}");
}

#[test]
fn a_change_made_while_a_person_rejects_stays() {
    let read = changed_while_caught_up_with();
    let request = RejectRequest {
        document: DocumentName::main(),
        rows: read.rows,
    };

    reject(&read.review, &request).unwrap();

    assert!(read.core.text("a.txt").contains("UNSEEN"));
}
