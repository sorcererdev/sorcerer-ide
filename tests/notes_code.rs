//! What the agent of a task changed is counted on its block once it ended, and shown as code under its answer.

mod support;

use sorcerer_ide::documents::commands::move_block::{MoveBlockRequest, move_block};
use sorcerer_ide::documents::commands::save_document::save_document;
use sorcerer_ide::documents::main::TestStore;
use sorcerer_ide::documents::{AskingState, BlockNumber, Direction, RoleKind};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::notes::ToMake;
use sorcerer_ide::notes::commands::give_block::give_block;
use sorcerer_ide::notes::commands::make_here::{MakeHereRequest, make_here};
use sorcerer_ide::notes::commands::put_code::{PutCodeRequest, put_code};
use sorcerer_ide::notes::commands::write_answers::write_answers;
use sorcerer_ide::notes::queries::what_is_seen::what_is_seen;
use sorcerer_ide::review::queries::to_review::to_review;
use sorcerer_ide::workspace::commands::create_file::{CreateFileRequest, create_file};
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, SessionNumber, TextEdit, TimeOfTheVersion};
use support::blocks_core::{BlocksCore, notes_document};
use support::document_core::{FN_NOW, file};
use support::flat_core::in_short;
use support::task_core::answers;
use support::{A_PATH, VERSION_A, held};

const SELF_TIME: &str = "self.time\n";
const SELF_TIME_OF_AT: &str = "Self { time }";

/// The task `do it`, block 1, and the note `later`, block 2. The agent of program 0 is at work, in the session given.
fn at_work() -> (BlocksCore, SessionNumber) {
    let core = BlocksCore::with_old_notes("- [ ] do it\nlater\n");
    core.opens();
    gives(&core, 1);
    let session = core.tasks.connects(0).unwrap();
    (core, session)
}

fn gives(core: &BlocksCore, block: u64) {
    give_block(&core.notes, BlockNumber(block)).unwrap();
}

/// The agent of `session` puts `new` in place of the first `old` of version A, as it is now. Nobody has followed it yet.
fn changes(core: &BlocksCore, session: SessionNumber, old: &str, new: &str) {
    let workspace = &core.tasks.core.workspace;
    let now = file_text(workspace, &file(A_PATH)).unwrap();
    let start = now.text.find(old).unwrap();
    let edits = vec![TextEdit {
        file: file(A_PATH),
        version: HexStart::parse(&now.version.to_string()).unwrap(),
        time: TimeOfTheVersion::Latest,
        range: start..start + old.len(),
        text: new.to_string(),
    }];
    let author = Author::Session(session);
    edit_text(workspace, &EditTextRequest { edits, author }).unwrap();
}

fn changes_now_and_at(core: &BlocksCore, session: SessionNumber) {
    changes(core, session, SELF_TIME, "self.time.later()\n");
    changes(core, session, SELF_TIME_OF_AT, "Self { time: time }");
}

fn says_and_ends(core: &BlocksCore, program: usize, words: &str) {
    core.tasks.programs.prints(program, answers(words));
    core.tasks.programs.ends(program);
}

/// The program is over, all is followed, and the notes say what became of it.
fn is_written(core: &BlocksCore) {
    core.follows();
    write_answers(&core.notes);
}

/// Each block as its number and what it is, such as `4 code/1 -` for code of the task 1 that is closed.
fn all(core: &BlocksCore) -> Vec<String> {
    core.blocks().iter().map(in_short).collect()
}

fn changed(core: &BlocksCore, block: u64) -> usize {
    asking(core, block).0
}

fn state(core: &BlocksCore, block: u64) -> AskingState {
    asking(core, block).1
}

fn asking(core: &BlocksCore, block: u64) -> (usize, AskingState) {
    let blocks = core.blocks();
    let block = blocks.iter().find(|it| it.number.0 == block).unwrap();
    match &block.role.as_ref().unwrap().kind {
        RoleKind::Question(asking) | RoleKind::Task(asking) => {
            (asking.changed, asking.state.clone())
        }
        other => panic!("{other:?} asks for nothing"),
    }
}

#[test]
fn what_a_task_changed_is_counted_and_comes_closed_behind_its_answer() {
    let (core, session) = at_work();
    changes_now_and_at(&core, session);

    says_and_ends(&core, 0, "I did it.");
    is_written(&core);

    assert_eq!(changed(&core, 1), 2);
    assert!(matches!(state(&core, 1), AskingState::Done { .. }));
    let expected = ["1 task", "3 answer/1", "4 code/1 -", "5 code/1 -", "2 text"];
    assert_eq!(all(&core), expected);
    let texts: Vec<String> = core.blocks().into_iter().map(|block| block.text).collect();
    assert!(texts[2].contains("Self { time: time }"), "down the file");
    assert!(texts[3].contains("self.time.later()"));
    assert!(core.undoes().is_err(), "none of it is a step");
}

/// The last change of an agent is made right before its program ends.
#[test]
fn nothing_is_written_before_all_its_changes_were_followed() {
    let (core, session) = at_work();
    changes_now_and_at(&core, session);
    says_and_ends(&core, 0, "I did it.");

    write_answers(&core.notes);
    assert!(matches!(state(&core, 1), AskingState::AtWork { .. }));
    assert_eq!(all(&core).len(), 2);

    is_written(&core);
    assert_eq!(changed(&core, 1), 2);
}

/// Each key makes an event that is not followed yet.
#[test]
fn a_person_who_types_on_keeps_no_end_away() {
    let (core, session) = at_work();
    changes_now_and_at(&core, session);
    says_and_ends(&core, 0, "I did it.");
    write_answers(&core.notes);

    core.follows();
    core.types(2, "typed ");
    write_answers(&core.notes);

    assert_eq!(changed(&core, 1), 2);
}

#[test]
fn with_no_answer_the_code_is_behind_the_task() {
    let (core, session) = at_work();
    changes(&core, session, SELF_TIME, "self.time.later()\n");

    says_and_ends(&core, 0, " \n");
    is_written(&core);

    assert_eq!(all(&core), ["1 task", "3 code/1 -", "2 text"]);
}

#[test]
fn what_a_failed_or_a_stopped_task_changed_is_there_too() {
    for stops in [false, true] {
        let (core, session) = at_work();
        changes(&core, session, SELF_TIME, "self.time.later()\n");

        if stops {
            core.tasks.stops(1).unwrap();
        }
        core.tasks.programs.ends(0);
        is_written(&core);

        assert_eq!(changed(&core, 1), 1);
        assert_eq!(state(&core, 1) == AskingState::Open, stops);
        assert_eq!(all(&core), ["1 task", "3 code/1 -", "2 text"]);
    }
}

/// One more than are shown.
#[test]
fn of_very_much_code_the_first_20_are_shown_and_all_is_counted() {
    let (core, session) = at_work();
    let workspace = &core.tasks.core.workspace;
    for number in 10..31 {
        let request = CreateFileRequest {
            file: file(&format!("src/new_{number}.rs")),
            text: "fn new() {}\n".to_string(),
            author: Author::Session(session),
        };
        create_file(workspace, &request).unwrap();
    }

    says_and_ends(&core, 0, "I did it.");
    is_written(&core);

    assert_eq!(changed(&core, 1), 21);
    let code = all(&core).into_iter().filter(|it| it.ends_with("code/1 -"));
    assert_eq!(code.count(), 20);
}

/// Given again it has changed nothing yet, and what it changed the first time stays under it.
#[test]
fn a_task_that_is_given_again_begins_its_count_anew() {
    let (core, session) = at_work();
    changes(&core, session, SELF_TIME, "self.time.later()\n");
    core.tasks.programs.ends(0);
    is_written(&core);

    gives(&core, 1);
    assert_eq!(changed(&core, 1), 0);
    let session = core.tasks.connects(1).unwrap();
    changes(&core, session, SELF_TIME_OF_AT, "Self { time: time }");
    says_and_ends(&core, 1, "Now I did it.");
    is_written(&core);

    assert_eq!(changed(&core, 1), 1);
    let expected = ["1 task", "4 answer/1", "3 code/1 -", "5 code/1 -", "2 text"];
    assert_eq!(all(&core), expected);
}

#[test]
fn a_later_task_that_changes_the_same_has_its_block() {
    let (core, session) = at_work();
    changes(&core, session, SELF_TIME, "self.time.later()\n");
    says_and_ends(&core, 0, "First.");
    is_written(&core);
    let later = makes_a_task(&core);
    gives(&core, later);

    changes_it_again(&core);

    let expected = [
        "1 task",
        "3 answer/1",
        "2 text",
        "5 task",
        "6 answer/5",
        "4 code/5 -",
    ];
    assert_eq!(all(&core), expected);
    assert_eq!((changed(&core, 1), changed(&core, later)), (1, 1));
}

/// A task below the text `later`, as block 5 where the first one is done.
fn makes_a_task(core: &BlocksCore) -> u64 {
    let request = MakeHereRequest {
        at: Some(BlockNumber(2)),
        what: ToMake::ATask,
    };
    let later = make_here(&core.notes, &request).unwrap().block.number.0;
    core.types(later, "and now this");
    later
}

/// The agent of program 1 changes the lines that the first one changed.
fn changes_it_again(core: &BlocksCore) {
    let session = core.tasks.connects(1).unwrap();
    changes(core, session, "later()", "much_later()");
    says_and_ends(core, 1, "Second.");
    is_written(core);
}

/// The step of the move does not know that the code belongs to another now.
#[test]
fn an_undone_move_leaves_the_code_with_the_later_task() {
    let (core, session) = at_work();
    changes(&core, session, SELF_TIME, "self.time.later()\n");
    says_and_ends(&core, 0, "First.");
    is_written(&core);
    let later = makes_a_task(&core);
    let request = MoveBlockRequest {
        document: notes_document(),
        block: BlockNumber(1),
        to: Direction::Down,
    };
    move_block(core.documents(), &request).unwrap();
    assert_eq!(all(&core)[0], "2 text");
    gives(&core, later);
    changes_it_again(&core);

    core.undoes().unwrap();

    let expected = [
        "1 task",
        "3 answer/1",
        "2 text",
        "5 task",
        "6 answer/5",
        "4 code/5 -",
    ];
    assert_eq!(all(&core), expected);
}

fn puts(core: &BlocksCore, at: Option<u64>) {
    let request = PutCodeRequest {
        at: at.map(BlockNumber),
        file: file(A_PATH),
        node: Some(held(core.tasks.core.node(A_PATH, FN_NOW).id)),
        byte: None,
    };
    put_code(&core.notes, &request).unwrap();
}

/// The task says what it changed by its number alone: the code is in the notes already, where the person wants it.
#[test]
fn a_task_takes_no_code_away_that_a_person_put_there() {
    for at in [Some(2), None] {
        let (core, session) = at_work();
        puts(&core, at);

        changes(&core, session, SELF_TIME, "self.time.later()\n");
        says_and_ends(&core, 0, "Done.");
        is_written(&core);

        assert_eq!(all(&core), ["1 task", "4 answer/1", "2 text", "3 code"]);
        assert_eq!(changed(&core, 1), 1);
    }
}

#[test]
fn code_that_was_put_on_the_task_stays_where_it_is() {
    let core = BlocksCore::with_old_notes("- [ ] do it\nlater\n");
    core.opens();
    puts(&core, Some(1));
    gives(&core, 1);
    let session = core.tasks.connects(0).unwrap();

    changes(&core, session, SELF_TIME, "self.time.later()\n");
    says_and_ends(&core, 0, "Done.");
    is_written(&core);

    assert_eq!(all(&core), ["1 task", "4 answer/1", "3 code", "2 text"]);
}

#[test]
fn an_agent_is_told_which_task_changed_the_code() {
    let (core, session) = at_work();
    changes(&core, session, SELF_TIME, "self.time.later()\n");
    says_and_ends(&core, 0, "I did it.");
    is_written(&core);

    let seen = what_is_seen(&core.notes, None);

    let told = "task:\ndo it\n\nanswer to the task above:\nI did it.\n\n\
                code that the task above changed, src/platform/adapters/fixed_clock.rs, lines 35 to 37:\n\
                fn now(&self) -> SystemTime {\n";
    assert!(seen.contains(told), "{seen}");
}

#[test]
fn a_file_that_a_task_made_is_shown_whole() {
    let (core, session) = at_work();
    let request = CreateFileRequest {
        file: file("src/new.rs"),
        text: "fn one() {}\n\nfn two() {}\n".to_string(),
        author: Author::Session(session),
    };
    create_file(&core.tasks.core.workspace, &request).unwrap();

    says_and_ends(&core, 0, "I did it.");
    is_written(&core);

    assert_eq!(changed(&core, 1), 1);
    assert_eq!(core.shows()[2], "code/1 fn one() {}\n\nfn two() {}\n");
}

/// The end waits until the undo shows the task, and then all of it comes.
#[test]
fn a_task_that_was_taken_out_has_it_all_once_it_is_back() {
    let (core, session) = at_work();
    core.takes_out(1);
    changes_now_and_at(&core, session);
    says_and_ends(&core, 0, "I did it.");
    is_written(&core);
    assert_eq!(all(&core), ["2 text"]);

    core.undoes().unwrap();
    write_answers(&core.notes);

    assert_eq!(changed(&core, 1), 2);
    assert_eq!(all(&core).len(), 5);
}

#[test]
fn a_task_goes_with_its_code_and_comes_back_with_it() {
    let (core, session) = at_work();
    changes_now_and_at(&core, session);
    says_and_ends(&core, 0, "I did it.");
    is_written(&core);
    let before = all(&core);

    core.takes_out(1);
    assert_eq!(all(&core), ["2 text"]);
    core.undoes().unwrap();

    assert_eq!(all(&core), before);
}

#[test]
fn a_question_changes_nothing() {
    let core = BlocksCore::with_old_notes("- [?] why?\n");
    core.opens();
    gives(&core, 1);
    core.tasks.connects(0).unwrap();

    says_and_ends(&core, 0, "It is so.");
    is_written(&core);

    assert_eq!(changed(&core, 1), 0);
    assert_eq!(all(&core), ["1 question", "2 answer/1"]);
}

/// What was there at the end is said, and what a person decides since is no other count.
#[test]
fn the_count_stays_once_it_was_reviewed() {
    let (core, session) = at_work();
    changes_now_and_at(&core, session);
    says_and_ends(&core, 0, "I did it.");
    is_written(&core);

    let groups = to_review(&core.review).groups;
    let rows = groups.iter().flat_map(|group| &group.rows);
    let rows: Vec<_> = rows.map(|row| row.as_seen()).collect();
    sorcerer_ide::review::commands::accept::accept(&core.review, &rows);
    write_answers(&core.notes);

    assert!(to_review(&core.review).groups.is_empty());
    assert_eq!(changed(&core, 1), 2);
    assert_eq!(all(&core).len(), 5);
}

/// The next core reads the files that the last one had saved.
#[test]
fn the_next_start_has_all_of_it() {
    let store = TestStore::default();
    let first = BlocksCore::with_the_store(&store);
    first.tasks.core.disk.write(A_PATH, VERSION_A);
    first.opens();
    let request = MakeHereRequest {
        at: None,
        what: ToMake::ATask,
    };
    make_here(&first.notes, &request).unwrap();
    first.types(1, "do it");
    gives(&first, 1);
    let session = first.tasks.connects(0).unwrap();
    changes_now_and_at(&first, session);
    says_and_ends(&first, 0, "I did it.");
    is_written(&first);
    save_document(first.documents(), &notes_document(), Author::Person).unwrap();
    first.follows();
    let before = all(&first);
    assert_eq!(before.len(), 4);

    let next = BlocksCore::not_started(&store);
    for path in [
        A_PATH,
        ".sorcerer-ide/blocks/1.md",
        ".sorcerer-ide/blocks/2.md",
    ] {
        let kept = first.tasks.core.disk.read(path).unwrap();
        next.tasks.core.disk.write(path, &kept);
    }
    next.starts();

    assert_eq!(all(&next), before);
    assert_eq!(changed(&next, 1), 2);
}
