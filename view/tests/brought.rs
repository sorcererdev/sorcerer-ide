//! The blocks that agents bring into the document and take out of it, as a person sees them. Nothing that an agent does to
//! the list moves the cursor or takes a key. The messages are made by hand, and the blocks are of `src/a.rs`.

mod support;

use sorcerer_ide::protocol::messages::{Answer, WireBlock};
use sorcerer_ide_view::view::View;
use support::by_hand::{answered, list_changed};
use support::{block, document_at, press, view_of_blocks_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

/// A view of `blocks`, read when no list was told yet.
fn view_of(blocks: Vec<WireBlock>) -> View {
    view_with(BUILT_IN, blocks)
}

/// The same with the mapping `mapping`.
fn view_with(mapping: &str, blocks: Vec<WireBlock>) -> View {
    let mut view = view_of_blocks_with_mapping(mapping, Vec::new());
    view.take(document_at(0, blocks));
    view
}

fn undone(went: &[u64]) -> Answer {
    Answer::Undone {
        group: 1,
        changes: Vec::new(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: went.to_vec(),
    }
}

fn redone(went: &[u64]) -> Answer {
    Answer::Redone {
        group: 1,
        changes: Vec::new(),
        shown: Vec::new(),
        stayed_away: Vec::new(),
        went: went.to_vec(),
    }
}

// Taking it back

#[test]
fn an_undo_of_what_an_agent_brought_says_how_many_went_and_what_brings_them_back() {
    let mut view = view_of(vec![block(1, "one\n"), block(2, "two\n"), block(3, "x\n")]);

    press(&mut view, "u");
    assert!(view.next_request().is_some());
    view.take(answered(undone(&[2, 3])));
    view.take(list_changed(1, &[1], Vec::new()));

    assert_eq!(view.status(), "2 blocks went: ctrl-r brings them back");
    press(&mut view, "j");
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn a_redo_of_what_an_agent_took_out_names_the_person_s_own_key_of_the_undo() {
    let own = "parent = \"vim\"\n[[layer]]\nkeys.\"U\" = \"undo\"\nkeys.\"u\" = false\n";
    for (mapping, key) in [(BUILT_IN, "u"), (own, "U")] {
        let mut view = view_with(mapping, vec![block(1, "one\n"), block(2, "two\n")]);

        press(&mut view, "ctrl-r");
        assert!(view.next_request().is_some());
        view.take(answered(redone(&[2])));

        assert_eq!(view.status(), format!("1 block went: {key} brings it back"));
    }
}

#[test]
fn an_undo_of_a_person_s_own_step_says_nothing() {
    let mut view = view_of(vec![block(1, "one\n")]);

    press(&mut view, "u");
    assert!(view.next_request().is_some());
    view.take(answered(undone(&[])));

    assert_eq!(view.status(), "main  1 block");
}
