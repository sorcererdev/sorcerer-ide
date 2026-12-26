//! How a key finds its action: the context, the layers whose conditions hold, and the five rules a
//! sequence is looked up by. Each test has a small mapping of its own over version A of
//! `fixed_clock.rs`, whose line 1 starts at byte 0, line 2 at 56 and line 3 at 57.

mod support;

use sorcerer_ide_view::actions::action::{Action, Target};
use sorcerer_ide_view::context::Context;
use sorcerer_ide_view::keys::key::{Key, KeyPress, Modifiers};
use sorcerer_ide_view::keys::lookup::{Found, KeysSoFar, Pressed, default_action, look_up};
use sorcerer_ide_view::keys::mapping::{Layer, Mapping};
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::view::View;
use support::{press, view_with_mapping};

#[test]
fn a_later_layer_wins() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."d" = "move down"
        keys."j" = "move down"
        [[layer]]
        keys."j" = "move up"
        "#,
    );

    press(&mut view, "d d");
    assert_eq!(head(&view), 57);
    press(&mut view, "j");
    assert_eq!(head(&view), 56);
}

#[test]
fn a_layer_whose_condition_does_not_hold_is_not_looked_at() {
    let mut view = view_of(
        r#"
        context.mode = ["normal", "visual"]
        [[layer]]
        keys."j" = "move down"
        [[layer]]
        when = "mode == normal"
        keys."v" = "set mode visual"
        [[layer]]
        when = "mode == visual"
        keys."j" = "move up"
        "#,
    );

    press(&mut view, "j j");
    assert_eq!(head(&view), 57);

    press(&mut view, "v");
    assert_eq!(view.context("mode"), Some("visual"));
    press(&mut view, "j");
    assert_eq!(head(&view), 56);
}

#[test]
fn a_key_that_starts_a_longer_sequence_waits() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."j" = "move down"
        keys."g" = "move up"
        [[layer]]
        keys."g g" = "move down"
        "#,
    );
    press(&mut view, "j");

    press(&mut view, "g");
    assert_eq!(head(&view), 56);
    assert_eq!(view.keys_so_far(), "g");

    press(&mut view, "g");
    assert_eq!(head(&view), 57);
    assert_eq!(view.keys_so_far(), "");
}

#[test]
fn a_later_layer_that_binds_the_whole_sequence_does_not_wait_for_a_lower_one() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."g g" = "move up"
        [[layer]]
        keys."g" = "move down"
        "#,
    );

    press(&mut view, "g");

    assert_eq!(head(&view), 56);
    assert_eq!(view.keys_so_far(), "");
}

#[test]
fn in_one_layer_the_whole_sequence_wins_when_it_can_run_and_waits_when_it_cannot() {
    let mut runs = view_of(
        r#"
        [[layer]]
        keys."g" = "move down"
        keys."g g" = "move up"
        "#,
    );
    press(&mut runs, "g");
    assert_eq!((head(&runs), runs.keys_so_far().as_str()), (56, ""));

    let mut waits = view_of(
        r#"
        [[layer]]
        keys."g" = "prompt_accept"
        keys."g g" = "move down"
        "#,
    );
    press(&mut waits, "g");
    assert_eq!((head(&waits), waits.keys_so_far().as_str()), (0, "g"));
}

#[test]
fn a_sequence_that_leads_nowhere_is_dropped() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."g g" = "move down"
        keys."x" = "move down"
        keys."j" = "move down"
        "#,
    );

    press(&mut view, "g x");
    assert_eq!(head(&view), 0);
    assert_eq!(view.keys_so_far(), "");

    press(&mut view, "j");
    assert_eq!(head(&view), 56);
}

#[test]
fn the_layers_found_at_the_first_key_serve_the_whole_sequence() {
    let mapping = mapping_of(
        r#"
        context.mode = ["normal", "visual"]
        [[layer]]
        when = "mode == normal"
        keys."g g" = "move down"
        "#,
    );
    let normal = Context::at_the_start(&mapping);
    let visual = normal.with("mode", "visual").unwrap();

    let first = KeysSoFar::after(None, typed('g'), &normal);
    let both = KeysSoFar::after(Some(first), typed('g'), &visual);
    assert_eq!(
        look_up(&both.layers(&mapping), both.sequence(), &|_| true),
        Found::Run(&[Action::Move(Target::Down)], None)
    );

    let begun_later = KeysSoFar::after(None, typed('g'), &visual);
    assert!(begun_later.layers(&mapping).is_empty());
}

#[test]
fn false_takes_a_key_away() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."j" = "move down"
        [[layer]]
        keys."j" = false
        "#,
    );

    press(&mut view, "j");

    assert_eq!(head(&view), 0);
    assert_eq!(view.keys_so_far(), "");
}

#[test]
fn a_binding_that_cannot_run_is_passed_over() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."j" = "move down"
        [[layer]]
        keys."j" = "prompt_accept"
        "#,
    );

    press(&mut view, "j");

    assert_eq!(head(&view), 56);
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn a_list_runs_in_order_and_stops_at_what_cannot_run() {
    let mut view = view_of(
        r#"
        [[layer]]
        keys."j" = ["move down", "prompt_accept", "move down"]
        keys."k" = "move up"
        "#,
    );

    press(&mut view, "j");
    assert_eq!(head(&view), 56);
    assert!(view.status().contains("prompt_accept"), "{}", view.status());
    assert_eq!(view.frame().status, view.status());

    press(&mut view, "k");
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn an_action_run_by_name_sets_a_context() {
    let mut view = view_of("context.mode = [\"normal\", \"visual\"]\n");
    for (name, first) in [
        ("mode", "normal"),
        ("waiting", "nothing"),
        ("count", "none"),
        ("prompt", "closed"),
    ] {
        assert_eq!(view.context(name), Some(first));
    }
    assert_eq!(view.context("pane"), None);

    view.run(Action::of_text("set mode visual").unwrap());

    assert_eq!(view.context("mode"), Some("visual"));
}

#[test]
fn a_set_the_mapping_did_not_declare_cannot_run() {
    let mut view = view_of("context.mode = [\"normal\", \"visual\"]\n");

    for text in ["set mode other", "set pane left", "set prompt open"] {
        view.run(Action::of_text(text).unwrap());
        assert!(view.status().contains(text), "{}", view.status());
    }

    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.context("pane"), None);
    assert_eq!(view.context("prompt"), Some("closed"));
}

#[test]
fn cancel_drops_the_keys_so_far() {
    let text = r#"
        [[layer]]
        keys."g g" = "move down"
        keys."escape" = "cancel"
        "#;
    let mut by_key = view_of(text);
    press(&mut by_key, "g escape");
    assert_eq!(by_key.keys_so_far(), "");

    let mut by_name = view_of(text);
    press(&mut by_name, "g");
    by_name.run(Action::Cancel);
    assert_eq!(by_name.keys_so_far(), "");
}

#[test]
fn an_unbound_key_that_types_nothing_is_cancel() {
    let mut view = view_of("[[layer]]\nkeys.\"g g\" = \"move down\"\n");

    press(&mut view, "f5");
    press(&mut view, "g f5");

    assert_eq!(view.keys_so_far(), "");
    assert_eq!(head(&view), 0);
    assert_eq!(default_action(&[named("f5", None)]), Action::Cancel);
}

#[test]
fn an_unbound_typed_character_changes_nothing_while_the_prompt_is_closed() {
    let mut view = view_of("");
    let before = view.frame();

    press(&mut view, "x space");

    assert_eq!(view.frame(), before);
    assert_eq!(view.keys_so_far(), "");
    assert_eq!(view.context("prompt"), Some("closed"));
}

#[test]
fn only_a_first_key_that_types_is_text_to_insert() {
    let text = |typed: &str| Action::InsertText(Some(typed.to_string()));

    assert_eq!(default_action(&[typed('x')]), text("x"));
    assert_eq!(default_action(&[named("space", Some(' '))]), text(" "));
    assert_eq!(default_action(&[typed('g'), typed('x')]), Action::Cancel);
}

#[test]
fn any_character_ends_a_sequence_and_is_given_to_the_action() {
    let mapping = mapping_of(
        r#"
        [[layer]]
        keys."f <character>" = "move to_character"
        keys."f a" = "quit"
        "#,
    );
    let to_character = [Action::of_text("move to_character").unwrap()];

    assert_eq!(found(&mapping, &[typed('f')]), Found::WaitForMore);
    assert_eq!(
        found(&mapping, &[typed('f'), typed('t')]),
        Found::Run(&to_character, Some('t'))
    );
    assert_eq!(
        found(&mapping, &[typed('f'), named("space", Some(' '))]),
        Found::Run(&to_character, Some(' '))
    );
    assert_eq!(
        found(&mapping, &[typed('f'), typed('a')]),
        Found::Run(&[Action::Quit], None)
    );
    assert_eq!(
        found(&mapping, &[typed('f'), named("escape", None)]),
        Found::Nothing
    );
}

#[test]
fn a_named_key_that_cannot_run_leaves_the_sequence_to_any_character() {
    let mapping = mapping_of(
        r#"
        [[layer]]
        keys."f <character>" = "move to_character"
        keys."f a" = "quit"
        "#,
    );
    let to_character = [Action::of_text("move to_character").unwrap()];

    assert_eq!(
        found_when(&mapping, &[typed('f'), typed('a')], &|action| {
            *action != Action::Quit
        }),
        Found::Run(&to_character, Some('a'))
    );
}

#[test]
fn a_named_key_bound_to_false_is_not_left_to_any_character() {
    let mapping = mapping_of(
        r#"
        [[layer]]
        keys."f <character>" = "move to_character"
        keys."f a" = false
        "#,
    );

    assert_eq!(found(&mapping, &[typed('f'), typed('a')]), Found::Nothing);
    assert!(matches!(
        found(&mapping, &[typed('f'), typed('b')]),
        Found::Run(_, Some('b'))
    ));
}

/// In one layer a longer binding is looked for before `false`, so `g` still begins `g g`.
#[test]
fn false_beside_a_longer_binding_of_its_layer_waits_for_it() {
    let mapping = mapping_of(
        r#"
        [[layer]]
        keys."g" = "quit"
        [[layer]]
        keys."g" = false
        keys."g g" = "cancel"
        "#,
    );

    assert_eq!(found(&mapping, &[typed('g')]), Found::WaitForMore);
    assert_eq!(
        found(&mapping, &[typed('g'), typed('g')]),
        Found::Run(&[Action::Cancel], None)
    );
}

/// A sequence bound to `false` is a binding too: its first key waits, though a lower layer binds
/// that key alone, and the whole of it does nothing.
#[test]
fn a_longer_sequence_bound_to_false_is_waited_for() {
    let mapping = mapping_of(
        r#"
        [[layer]]
        keys."g" = "quit"
        [[layer]]
        keys."g g" = false
        "#,
    );

    assert_eq!(found(&mapping, &[typed('g')]), Found::WaitForMore);
    assert_eq!(found(&mapping, &[typed('g'), typed('g')]), Found::Nothing);
}

#[test]
fn the_pointer_is_looked_up_as_a_key_is() {
    let mapping = mapping_of("[[layer]]\nclick = \"place_cursor\"\n");

    assert_eq!(
        found(&mapping, &[Pressed::Click]),
        Found::Run(&[Action::PlaceCursor], None)
    );
    assert_eq!(found(&mapping, &[Pressed::Wheel]), Found::Nothing);
}

/// A view of version A with 20 rows, whose mapping has the contexts and layers `text` gives.
fn view_of(text: &str) -> View {
    view_with_mapping(&named_mapping_text(text), 20)
}

fn mapping_of(text: &str) -> Mapping {
    read_mapping(&named_mapping_text(text), &|_| None).unwrap()
}

fn named_mapping_text(text: &str) -> String {
    format!("name = \"test\"\n{text}")
}

/// What `sequence` finds in every layer of `mapping`, when every action can run.
fn found<'m>(mapping: &'m Mapping, sequence: &[Pressed]) -> Found<'m> {
    found_when(mapping, sequence, &|_| true)
}

/// What `sequence` finds in every layer of `mapping`, when `can_run` says which actions can run.
fn found_when<'m>(
    mapping: &'m Mapping,
    sequence: &[Pressed],
    can_run: &dyn Fn(&Action) -> bool,
) -> Found<'m> {
    let layers: Vec<&Layer> = mapping.layers().iter().rev().collect();
    look_up(&layers, sequence, can_run)
}

fn head(view: &View) -> usize {
    view.selections()[0].head().byte
}

fn typed(character: char) -> Pressed {
    Pressed::Key {
        key: Key::Typed(character),
        typed: Some(character),
    }
}

fn named(name: &str, typed: Option<char>) -> Pressed {
    Pressed::of(&KeyPress {
        name: name.to_string(),
        modifiers: Modifiers::default(),
        typed,
    })
}
