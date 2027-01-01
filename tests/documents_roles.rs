//! Blocks with a role: how one is made and given another, and what an undo makes of both (section 4 of the design "One
//! buffer of blocks for work with agents").

mod support;

use std::time::{Duration, SystemTime};

use sorcerer_ide::documents::commands::add_block::{AddBlockRequest, Added};
use sorcerer_ide::documents::commands::make_block::{MadeBy, MakeBlockRequest, make_block};
use sorcerer_ide::documents::commands::set_role::{SetRoleRequest, set_role};
use sorcerer_ide::documents::{
    Asking, AskingState, Begins, BlockNow, BlockNumber, BlockState, BlocksInside, DocumentEvent,
    DocumentName, DocumentsRefusal, Place, PlaceAsked, Role, RoleKind,
};
use support::document_core::{Core, FN_AT, FN_NOW, IMPL_CLOCK, assert_turned, file};
use support::{A_PATH, VERSION_A, told};

const NOTE: &str = "note.txt";
const QUESTION: &str = "question.txt";

fn a_note() -> Role {
    Role {
        kind: RoleKind::Note,
        depth: 0,
    }
}

/// A question below a note, which was asked at `now` of version A.
fn a_question(state: AskingState) -> Role {
    let place = PlaceAsked {
        file: file(A_PATH),
        lines: (35, 37),
    };
    Role {
        kind: RoleKind::Question(Asking {
            state,
            place: Some(place),
            begins: Begins::Anew,
            changed: 0,
            sent: None,
        }),
        depth: 1,
    }
}

fn code_below() -> Role {
    Role {
        kind: RoleKind::Code,
        depth: 1,
    }
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn done() -> AskingState {
    AskingState::Done {
        at: Some(at(120)),
        conversation: None,
    }
}

/// A core with a file for a note and one for a question, and no block.
fn with_two_files() -> Core {
    let core = Core::over(NOTE, "Ideas for the start page.\n");
    core.disk.write(QUESTION, "what draws the stars?\n");
    core
}

/// The same with a note as block 1 and a question, open, as block 2.
fn with_a_note_and_a_question() -> Core {
    let core = with_two_files();
    make(&core, NOTE, "file", a_note());
    make(&core, QUESTION, "file", a_question(AskingState::Open));
    told(&core.documents);
    core
}

/// Makes the node of the file that begins with `first_line` a block at the bottom.
fn make(core: &Core, path: &str, first_line: &str, role: Role) -> Added {
    make_by(MadeBy::ThePerson, core, path, first_line, role)
}

fn make_by(made_by: MadeBy, core: &Core, path: &str, first_line: &str, role: Role) -> Added {
    let node = core.node(path, first_line);
    let add = AddBlockRequest {
        document: DocumentName::main(),
        file: file(path),
        node: Some(support::held(node.id)),
        at: None,
        place: Place::Bottom,
    };
    let request = MakeBlockRequest {
        add,
        role,
        made_by,
        inside: BlocksInside::GoAway,
    };
    make_block(&core.documents, &request).unwrap()
}

/// The blocks that the lists told of since have in full, each list by itself.
fn lists_told(core: &Core) -> Vec<Vec<BlockNow>> {
    let events = told(&core.documents).into_iter();
    let lists = events.filter_map(|event| match event {
        DocumentEvent::BlocksChanged { blocks, .. } => Some(blocks),
        _ => None,
    });
    lists.collect()
}

fn each_state() -> [AskingState; 4] {
    let why = "claude ended with no answer".to_string();
    [
        AskingState::Open,
        AskingState::AtWork { since: at(60) },
        done(),
        AskingState::Failed {
            at: Some(at(180)),
            why,
        },
    ]
}

fn try_to_set(core: &Core, block: u64, role: Role) -> Result<(), DocumentsRefusal> {
    let request = SetRoleRequest {
        document: DocumentName::main(),
        block: BlockNumber(block),
        kind: role.kind,
    };
    set_role(&core.documents, &request)
}

fn set(core: &Core, block: u64, role: Role) {
    try_to_set(core, block, role).unwrap();
}

fn role_of(core: &Core, block: u64) -> Option<Role> {
    core.block(block).role
}

// A block is made

#[test]
fn a_block_is_made_with_its_role() {
    let core = with_two_files();
    make(&core, NOTE, "file", a_note());
    told(&core.documents);

    let question = a_question(AskingState::Open);
    let made = make(&core, QUESTION, "file", question.clone());

    assert!(!made.was_there);
    assert_eq!(made.block.number, BlockNumber(2));
    assert_eq!(made.block.role, Some(question));
    assert_eq!(core.blocks()[1], made.block);
    assert_eq!(role_of(&core, 1), Some(a_note()));
    assert_eq!(lists_told(&core), [[made.block]]);
}

/// The code buffer is as it was: adding is not in its history.
#[test]
fn a_block_that_is_added_has_no_role() {
    let core = Core::with_at_and_now();

    assert_eq!(role_of(&core, 1), None);
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

#[test]
fn one_undo_takes_a_made_block_out_and_a_redo_shows_it_again() {
    let core = with_two_files();
    core.disk.write("empty.txt", "");
    make(&core, NOTE, "file", a_note());
    for path in [QUESTION, "empty.txt"] {
        make(&core, path, "file", a_question(AskingState::Open));
    }
    let all = core.blocks();

    for _ in 0..2 {
        assert_turned(&core.undo(), &[], &[]);
        assert_eq!(core.order(), [1, 2]);
        core.undo();
        assert_eq!(core.order(), [1]);
        assert_turned(&core.redo(), &[2], &[]);
        assert_turned(&core.redo(), &[3], &[]);
        assert_eq!(core.blocks(), all);
    }
}

#[test]
fn what_was_typed_in_a_made_block_is_undone_before_it() {
    let core = with_two_files();
    make(&core, NOTE, "file", a_note());
    core.type_in(1, 0..0, "Two ");
    let typed = core.blocks();

    core.undo();
    assert_eq!(core.shows()[0].1, "Ideas for the start page.\n");
    core.undo();
    assert!(core.blocks().is_empty());
    core.redo();
    core.redo();

    assert_eq!(core.shows()[0].1, typed[0].text);
    assert_eq!(role_of(&core, 1), Some(a_note()));
}

/// An answer comes while the person types: `u` is about what they did themselves.
#[test]
fn a_block_that_was_made_by_itself_is_no_step() {
    let core = with_two_files();
    make(&core, NOTE, "file", a_note());
    core.type_in(1, 0..0, "Two ");
    core.undo();

    make_by(MadeBy::Itself, &core, QUESTION, "file", a_note());

    core.redo();
    assert_eq!(core.shows()[0].1, "Two Ideas for the start page.\n");
    core.undo();
    assert_eq!(core.shows()[0].1, "Ideas for the start page.\n");
    core.undo();
    assert_eq!(core.order(), [2]);
}

#[test]
fn lines_that_are_shown_already_make_no_block() {
    let core = with_two_files();
    make(&core, NOTE, "file", a_note());
    told(&core.documents);

    let again = make(&core, NOTE, "file", a_question(AskingState::Open));

    assert!(again.was_there);
    assert_eq!(again.block.role, Some(a_note()));
    assert!(told(&core.documents).is_empty());
    core.undo();
    assert_eq!(core.try_to_undo(), Err(DocumentsRefusal::NothingToUndo));
}

#[test]
fn the_blocks_that_a_made_one_took_the_place_of_come_back_with_its_undo() {
    let core = Core::with_at_and_now();
    let before = core.shows();

    make(&core, A_PATH, "file", code_below());
    assert_eq!(core.shows(), [(3, VERSION_A.to_string())]);

    for _ in 0..2 {
        assert_turned(&core.undo(), &[1, 2], &[]);
        assert_eq!(core.shows(), before);
        assert_turned(&core.redo(), &[3], &[]);
        assert_eq!(core.order(), [3]);
        assert_eq!(role_of(&core, 3), Some(code_below()));
    }
}

/// Code below a task stays below it when the person opens its whole file.
#[test]
fn a_block_that_takes_the_place_of_another_has_its_role() {
    let core = Core::over(A_PATH, VERSION_A);
    make(&core, A_PATH, FN_NOW, code_below());

    let whole = core.show_the_whole_file(A_PATH);

    assert_eq!(core.order(), [whole]);
    assert_eq!(role_of(&core, whole), Some(code_below()));
}

#[test]
fn a_made_block_has_its_own_role_and_not_that_of_the_one_it_took_the_place_of() {
    let core = Core::over(A_PATH, VERSION_A);
    make(&core, A_PATH, FN_NOW, code_below());

    let made = make(&core, A_PATH, IMPL_CLOCK, a_note());

    assert_eq!(made.block.role, Some(a_note()));
}

#[test]
fn each_part_of_a_divided_block_has_its_role() {
    let core = Core::over(A_PATH, VERSION_A);
    make(&core, A_PATH, FN_AT, code_below());
    make(&core, A_PATH, FN_NOW, code_below());

    core.type_in(2, 58..58, "\n    fn later(&self) {}\n");
    core.settle(A_PATH);

    assert_eq!(core.order(), [1, 2, 3]);
    for block in 1..=3 {
        assert_eq!(role_of(&core, block), Some(code_below()), "block {block}");
    }
}

#[test]
fn a_note_becomes_a_question_and_then_is_done() {
    let core = with_a_note_and_a_question();

    for role in each_state().map(a_question) {
        set(
            &core,
            1,
            Role {
                depth: 7,
                ..role.clone()
            },
        );
        set(&core, 2, role.clone());

        // How deep they are is of their place, and no caller of this knows it.
        assert_eq!(role_of(&core, 2), Some(role.clone()));
        assert_eq!(role_of(&core, 1), Some(Role { depth: 0, ..role }));
    }
}

/// A state is a fact of the core: no undo has an agent go on that has ended.
#[test]
fn another_role_is_no_step() {
    let core = with_a_note_and_a_question();
    let [_, _, _, failed] = each_state().map(a_question);
    core.type_in(2, 0..0, "And ");

    set(&core, 2, failed.clone());
    core.undo();
    assert_eq!(core.shows()[1].1, "what draws the stars?\n");
    assert_eq!(role_of(&core, 2), Some(failed));

    set(&core, 2, a_question(AskingState::Open));
    core.redo();
    assert_eq!(core.shows()[1].1, "And what draws the stars?\n");
    assert_eq!(role_of(&core, 2), Some(a_question(AskingState::Open)));
}

/// An agent ends while the person has its question taken out.
#[test]
fn a_block_that_is_away_gets_its_role_and_nobody_is_told() {
    let core = with_a_note_and_a_question();
    set(&core, 2, a_question(AskingState::AtWork { since: at(60) }));
    core.take_out(2);
    told(&core.documents);

    let done = a_question(done());
    set(&core, 2, done.clone());

    assert!(told(&core.documents).is_empty());
    assert_eq!(core.order(), [1]);
    assert_turned(&core.undo(), &[2], &[]);
    assert_eq!(role_of(&core, 2), Some(done));
}

#[test]
fn the_same_role_again_tells_nothing() {
    let core = with_a_note_and_a_question();

    set(&core, 1, a_note());

    assert!(told(&core.documents).is_empty());
}

#[test]
fn a_block_that_never_was_is_refused() {
    let core = with_a_note_and_a_question();

    let refusal = DocumentsRefusal::NoSuchBlock {
        block: BlockNumber(3),
    };
    assert_eq!(try_to_set(&core, 3, a_note()), Err(refusal));
}

#[test]
fn a_lost_block_gets_its_role() {
    let core = with_a_note_and_a_question();
    core.rename(QUESTION, "elsewhere.txt");
    told(&core.documents);

    let done = a_question(done());
    set(&core, 2, done.clone());

    let lost = core.block(2);
    assert_eq!((&lost.state, &lost.role), (&BlockState::Lost, &Some(done)));
    assert_eq!(lists_told(&core), [[lost]]);
}

/// The list has the text in full, so a window has to hear first of the change that led to it.
#[test]
fn a_change_that_waits_is_told_before_the_role() {
    let core = with_a_note_and_a_question();
    core.agent_types(QUESTION, 0..4, "who");

    set(&core, 2, a_question(AskingState::AtWork { since: at(60) }));

    let told = told(&core.documents);
    let [
        DocumentEvent::BlockChanged { .. },
        DocumentEvent::BlocksChanged { blocks, .. },
    ] = &told[..]
    else {
        panic!("expected the change and then the list, got {told:?}");
    };
    assert_eq!(blocks, &[core.block(2)]);
    assert_eq!(blocks[0].text, "who draws the stars?\n");
}
