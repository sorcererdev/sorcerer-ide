//! The list of keys: which bindings it has, in which order, and what it says of each.

mod support;

use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::actions::registry::sentence_of;
use sorcerer_ide_view::frame::KeyLine;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::key_list::key_list;
use sorcerer_ide_view::keys::mapping::Layer;
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::view::View;
use support::{lost_block, press, view_of_blocks_with_mapping, view_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn f1_opens_and_closes_the_list() {
    let mut view = view_of(BUILT_IN);
    assert_eq!(view.frame().keys, None);

    press(&mut view, "f1");
    assert_eq!(
        line_for(&view, "w"),
        Some(KeyLine {
            keys: "w".to_string(),
            actions: "move next_word_start".to_string(),
            sentence: sentence_of(&Action::of_text("move next_word_start").unwrap()).to_string(),
        })
    );

    press(&mut view, "f1");
    assert_eq!(view.frame().keys, None);
}

/// The window shows 12 rows of the list, the last of them for what is left out.
#[test]
fn the_first_lines_have_the_word_motion_and_how_to_close_the_list() {
    let lines = listed(BUILT_IN, "f1");

    let first: Vec<&str> = lines[..11].iter().map(|line| line.keys.as_str()).collect();
    for keys in ["f1", ":", "w"] {
        assert!(first.contains(&keys), "{keys} is not in {first:?}");
    }
}

#[test]
fn the_first_lines_say_how_to_close_the_list_in_every_mode() {
    for keys in ["f1 v", "f1 V", "f1 y"] {
        let lines = listed(BUILT_IN, keys);
        assert!(keys_of(&lines[..11]).contains(&"f1"), "{keys}");
    }
}

#[test]
fn a_binding_that_cannot_run_gives_way_to_the_one_below() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "f1");
    assert_eq!(actions_for(&view, "0"), Some("move line_start".to_string()));
    assert!(
        all_actions(&view)
            .iter()
            .all(|text| text != "count_digit 0")
    );

    press(&mut view, "3");
    assert_eq!(actions_for(&view, "0"), Some("count_digit 0".to_string()));
}

#[test]
fn after_an_operator_the_list_has_the_keys_that_finish_it() {
    let mut view = view_of(BUILT_IN);

    press(&mut view, "f1 y");

    for (keys, actions) in [
        ("i w", "select inside_word_before_line_end"),
        ("y", "select line"),
        ("w", "move next_word_start_or_line_end"),
    ] {
        assert_eq!(
            actions_for(&view, keys),
            Some(actions.to_string()),
            "{keys}"
        );
        assert_eq!(count_of(&view, keys), 1, "{keys}");
    }
}

/// `v` and `:` could run, but a waiting operator is only given up by them.
#[test]
fn after_an_operator_the_list_leaves_out_what_would_only_give_it_up() {
    let given_up_by = ["v", ":", "ctrl-d", "ctrl-u"];
    let mut view = view_of(BUILT_IN);
    press(&mut view, "f1");
    for keys in given_up_by {
        assert_eq!(count_of(&view, keys), 1, "{keys} before the operator");
    }

    press(&mut view, "y");

    for keys in given_up_by {
        assert_eq!(count_of(&view, keys), 0, "{keys}");
    }
    for keys in ["i w", "w", "3", "\" <character>", "escape", "f1"] {
        assert_eq!(count_of(&view, keys), 1, "{keys}");
    }
}

/// The later `w` is the one a press would run, so the list does not offer the motion below it.
#[test]
fn what_is_left_out_after_an_operator_still_hides_the_binding_below() {
    let mapping = format!("{BUILT_IN}[[layer]]\nkeys.\"w\" = \"set mode visual\"\n");
    let mut view = view_of(&mapping);

    press(&mut view, "f1 y");

    assert_eq!(count_of(&view, "w"), 0);
}

#[test]
fn a_begun_sequence_leaves_what_can_follow() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "f1 g");
    assert_eq!(
        keys_and_actions(&view.frame().keys.unwrap()),
        [("g g", "move first_line")]
    );

    press(&mut view, "g f");
    assert_eq!(
        keys_and_actions(&view.frame().keys.unwrap()),
        [("f <character>", "move to_character")]
    );
}

#[test]
fn a_key_bound_to_false_is_left_out() {
    let lines = listed(
        "name = \"test\"\nparent = \"vim\"\n[[layer]]\nkeys.\"w\" = false\n",
        "f1",
    );

    assert!(lines.iter().all(|line| line.keys != "w"));
    assert!(lines.iter().any(|line| line.keys == "b"));
}

#[test]
fn a_list_of_actions_has_all_their_texts_and_sentences() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "v l f1");

    let line = line_for(&view, "y").unwrap();

    assert_eq!(line.actions, "copy, collapse start, set mode normal");
    assert!(line.sentence.starts_with(sentence_of(&Action::Copy)));
    assert!(
        line.sentence
            .ends_with("Sets a context that the mapping declared.")
    );
}

#[test]
fn the_pointers_bindings_are_listed_by_name() {
    let view = opened(BUILT_IN);

    for (keys, actions) in [
        ("click", "place_cursor, cancel"),
        ("drag", "drag_selection, set mode visual"),
        ("wheel", "scroll_with_wheel"),
        ("\" <character>", "register"),
    ] {
        assert_eq!(
            actions_for(&view, keys),
            Some(actions.to_string()),
            "{keys}"
        );
    }
}

#[test]
fn the_open_prompt_lists_its_own_keys() {
    let mut view = opened(BUILT_IN);

    press(&mut view, ":");

    let lines = view.frame().keys.unwrap();
    let keys: Vec<&str> = lines.iter().map(|line| line.keys.as_str()).collect();
    assert_eq!(keys, ["enter", "escape", "backspace", "wheel"]);
}

#[test]
fn with_no_text_the_list_still_opens() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);
    assert!(view.selections().is_empty());

    press(&mut view, "f1");

    assert_eq!(actions_for(&view, ":"), Some("ask_action".to_string()));
    assert_eq!(actions_for(&view, "f1"), Some("show_keys".to_string()));
    assert_eq!(actions_for(&view, "w"), None);
    assert_eq!(actions_for(&view, "click"), None);
}

#[test]
fn later_layers_come_first_and_a_layer_keeps_its_order() {
    let lines = lines_of(
        r#"
        [[layer]]
        keys."b" = "quit"
        keys."a" = "cancel"
        [[layer]]
        keys."d" = "quit"
        keys."c" = "cancel"
        "#,
    );

    assert_eq!(keys_of(&lines), ["d", "c", "b", "a"]);
}

/// Each row is two layers, the later one last, and the keys that can be reached.
#[test]
fn keys_that_can_never_be_reached_are_left_out() {
    for (lower, later, reached) in [
        // A shorter start that runs, in the later layer and in the same one.
        (
            r#"keys."g g" = "quit""#,
            r#"keys."g" = "cancel""#,
            vec!["g"],
        ),
        (
            "",
            "keys.\"g g\" = \"quit\"\nkeys.\"g\" = \"cancel\"",
            vec!["g"],
        ),
        // A longer one in the later layer is waited for, so the shorter one below never runs.
        (
            r#"keys."g" = "cancel""#,
            r#"keys."g g" = "quit""#,
            vec!["g g"],
        ),
        // A start bound to `false` in a later layer ends the search.
        (r#"keys."g g" = "quit""#, r#"keys."g" = false"#, vec![]),
        // In one layer the longer one is looked for before `false`.
        (
            "",
            "keys.\"g g\" = \"quit\"\nkeys.\"g\" = false",
            vec!["g g"],
        ),
        // The whole of it bound to `false` in a later layer.
        (r#"keys."g g" = "quit""#, r#"keys."g g" = false"#, vec![]),
        // Any character takes every named one below it, and not the other way round.
        (
            r#"keys."f a" = "quit""#,
            r#"keys."f <character>" = "move to_character""#,
            vec!["f <character>"],
        ),
        (
            r#"keys."f <character>" = "move to_character""#,
            r#"keys."f a" = "quit""#,
            vec!["f a", "f <character>"],
        ),
        // `space` types a space, and `ctrl-space` types nothing.
        (
            "keys.\"f space\" = \"quit\"\nkeys.\"f ctrl-space\" = \"quit\"",
            r#"keys."f <character>" = "move to_character""#,
            vec!["f <character>", "f ctrl-space"],
        ),
        // The same key twice, bound to the same action.
        (r#"keys."g" = "quit""#, r#"keys."g" = "quit""#, vec!["g"]),
    ] {
        let lines = lines_of(&format!("[[layer]]\n{lower}\n[[layer]]\n{later}\n"));
        assert_eq!(keys_of(&lines), reached, "{lower} below {later}");
    }
}

#[test]
fn the_pointer_leaves_the_list_open() {
    let mut view = opened(BUILT_IN);

    view.take(Input::Wheel { rows: 3 });

    assert!(view.frame().keys.is_some());
}

/// The lines for every layer of a mapping with the layers `text` gives, when every action can run.
fn lines_of(text: &str) -> Vec<KeyLine> {
    let mapping = read_mapping(&format!("name = \"test\"\n{text}"), &|_| None).unwrap();
    let layers: Vec<&Layer> = mapping.layers().iter().rev().collect();
    key_list(&layers, &|_| true)
}

fn view_of(mapping: &str) -> View {
    view_with_mapping(mapping, 20)
}

fn opened(mapping: &str) -> View {
    let mut view = view_of(mapping);
    press(&mut view, "f1");
    view
}

fn listed(mapping: &str, keys: &str) -> Vec<KeyLine> {
    let mut view = view_of(mapping);
    press(&mut view, keys);
    view.frame().keys.unwrap()
}

fn line_for(view: &View, keys: &str) -> Option<KeyLine> {
    let lines = view.frame().keys.unwrap();
    lines.into_iter().find(|line| line.keys == keys)
}

fn actions_for(view: &View, keys: &str) -> Option<String> {
    line_for(view, keys).map(|line| line.actions)
}

fn count_of(view: &View, keys: &str) -> usize {
    let lines = view.frame().keys.unwrap();
    lines.iter().filter(|line| line.keys == keys).count()
}

fn all_actions(view: &View) -> Vec<String> {
    let lines = view.frame().keys.unwrap();
    lines.into_iter().map(|line| line.actions).collect()
}

fn keys_and_actions(lines: &[KeyLine]) -> Vec<(&str, &str)> {
    lines
        .iter()
        .map(|line| (line.keys.as_str(), line.actions.as_str()))
        .collect()
}

fn keys_of(lines: &[KeyLine]) -> Vec<&str> {
    lines.iter().map(|line| line.keys.as_str()).collect()
}
