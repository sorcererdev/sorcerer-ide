//! Taking a block out with all that is under it (section 4 of the design "One buffer of blocks for work with agents").

mod support;

use sorcerer_ide::documents::Place;
use sorcerer_ide::documents::commands::make_block::MadeBy;
use support::document_core::{Core, FN_AT, FN_NOW, file};
use support::tree_core::{TreeCore, path_of};
use support::{A_PATH, VERSION_A};

#[test]
fn a_block_is_taken_out_with_all_that_is_under_it() {
    for (taken_out, left) in [
        ('a', "e"),
        ('b', "a(d) e"),
        ('c', "a(b d) e"),
        ('e', "a(b(c) d)"),
    ] {
        let tree = TreeCore::of("a(b(c) d) e");

        tree.takes_out(taken_out);

        assert_eq!(tree.shows(), left);
        assert_eq!(tree.lists_told().len(), 1, "one list is told");
        tree.core.undo();
        assert_eq!(tree.shows(), "a(b(c) d) e");
        tree.core.redo();
        assert_eq!(tree.shows(), left);
        tree.core.undo();
        assert_eq!(tree.shows(), "a(b(c) d) e");
    }
}

/// One that was taken out by itself before is not brought back by the undo of the other.
#[test]
fn what_was_away_before_stays_away() {
    let tree = TreeCore::of("a(b c) d");
    tree.takes_out('b');
    tree.takes_out('a');

    tree.core.undo();
    assert_eq!(tree.shows(), "a(c) d");
    tree.core.undo();
    assert_eq!(tree.shows(), "a(b c) d");
}

/// An answer comes by itself below the question that a person made. Left alone it would be an answer to nothing.
#[test]
fn the_undo_of_a_made_block_takes_what_came_under_it_too() {
    let tree = TreeCore::of("a d");
    let below = |letter| Place::Below(tree.number(letter));
    tree.makes('b', below('a'), MadeBy::ThePerson);
    tree.makes('c', below('b'), MadeBy::Itself);
    // Given under `b`, as an answer is.
    give_depth(&tree, 'c', 1);
    assert_eq!(tree.shows(), "a b(c) d");

    tree.core.undo();
    assert_eq!(tree.shows(), "a d");
    tree.core.redo();
    assert_eq!(tree.shows(), "a b(c) d");
    tree.core.undo();
    assert_eq!(tree.shows(), "a d");
}

/// What came under a block between the undo and the redo goes with it.
#[test]
fn a_redo_takes_out_what_came_meanwhile_too() {
    let tree = TreeCore::of("a b");
    tree.takes_out('a');
    tree.core.undo();
    tree.makes('c', Place::Below(tree.number('a')), MadeBy::Itself);
    give_depth(&tree, 'c', 1);
    assert_eq!(tree.shows(), "a(c) b");

    tree.core.redo();
    assert_eq!(tree.shows(), "b");
    tree.core.undo();
    assert_eq!(tree.shows(), "a(c) b");
}

fn give_depth(tree: &TreeCore, letter: char, depth: usize) {
    use sorcerer_ide::documents::commands::set_role::{SetRoleRequest, set_role};
    use sorcerer_ide::documents::{DocumentName, Role, RoleKind};
    let request = SetRoleRequest {
        document: DocumentName::main(),
        block: tree.number(letter),
        role: Role {
            kind: RoleKind::Answer,
            depth,
        },
    };
    set_role(&tree.core.documents, &request).unwrap();
}

/// Its text is there, and is saved.
#[test]
fn a_run_that_was_taken_out_is_saved_with_the_rest() {
    let tree = TreeCore::of("a(b) c");
    let number = tree.number('b').0;
    tree.core.type_in(number, 0..0, "more ");
    tree.takes_out('a');

    assert_eq!(tree.core.space_w(), [path_of('b')]);
    assert_eq!(tree.core.text(&path_of('b')), "more b\n");
}

/// The blocks of the code buffer have no role, and nothing is under any of them.
#[test]
fn a_block_of_the_code_goes_alone() {
    let core = Core::over(A_PATH, VERSION_A);
    core.add(A_PATH, FN_AT);
    core.add(A_PATH, FN_NOW);

    core.take_out(1);

    assert_eq!(core.order(), [2]);
    assert!(core.text(file(A_PATH).as_str()).contains("fn at"));
}
