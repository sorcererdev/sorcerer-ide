//! The list of keys: which bindings it has, in which order, and what it says of each.

mod support;

use sorcerer_ide_view::actions::action::Action;
use sorcerer_ide_view::actions::registry::sentence_of;
use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::{KeyHint, Row};
use sorcerer_ide_view::input::{Input, Pointer};
use sorcerer_ide_view::keys::key_list::key_list;
use sorcerer_ide_view::keys::mapping::Layer;
use sorcerer_ide_view::keys::read_mapping::read_mapping;
use sorcerer_ide_view::sorcerer_ide::protocol::messages::WireWhat;
use sorcerer_ide_view::view::View;
use support::{VERSION_A, head, lost_block, press, view_of_blocks_with_mapping, view_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn space_questionmark_opens_and_closes_the_list() {
    let mut view = view_of(BUILT_IN);
    assert_eq!(view.frame().keys, None);

    press(&mut view, "space ?");
    assert_eq!(
        line_for(&view, "w"),
        Some(KeyHint {
            keys: "w".to_string(),
            name: None,
            actions: "move next_word_start".to_string(),
            sentence: sentence_of(&Action::of_text("move next_word_start").unwrap()).to_string(),
        })
    );

    press(&mut view, "space ?");
    assert_eq!(view.frame().keys, None);
}

#[test]
fn escape_closes_the_list() {
    let mut view = opened(BUILT_IN);

    press(&mut view, "escape");
    assert_eq!(view.frame().keys, None);

    press(&mut view, "escape");
    assert_eq!(view.frame().keys, None);
}

/// What has begun is given up first, and the next `escape` closes the list.
#[test]
fn escape_gives_up_what_has_begun_before_it_closes_the_list() {
    for begun in ["g", "d", "3", "v", "V", "i", ":"] {
        let mut view = opened(BUILT_IN);

        press(&mut view, begun);
        press(&mut view, "escape");
        assert!(view.frame().keys.is_some(), "{begun}");

        press(&mut view, "escape");
        assert_eq!(view.frame().keys, None, "{begun}");
    }
}

/// A window of 20 rows shows 17 rows of the list, the last of them for what is left out.
#[test]
fn the_first_lines_have_the_word_motion_and_how_to_close_the_list() {
    let lines = listed(BUILT_IN, "space ?");

    let first: Vec<&str> = lines[..16].iter().map(|line| line.keys.as_str()).collect();
    for keys in ["escape", "space ?", ":", "w"] {
        assert!(first.contains(&keys), "{keys} is not in {first:?}");
    }
}

/// Where characters are not typed, whatever is selected.
#[test]
fn the_keys_that_add_a_block_and_take_one_out_are_listed() {
    for (added, action) in [
        ("space a", Action::Find(WireWhat::Definitions)),
        ("space f", Action::Find(WireWhat::Files)),
        ("space s p", Action::Find(WireWhat::Lines)),
        ("space n", Action::NewFile),
        ("space x", Action::RemoveFromDocument),
        ("space X", Action::RemoveAllFromDocument),
        ("space z", Action::WholeFile),
        ("space d", Action::DeleteDefinition),
        ("space t", Action::GiveTask),
    ] {
        for keys in ["space ?", "space ? v", "space ? V"] {
            let lines = listed(BUILT_IN, keys);
            let line = lines.iter().find(|line| line.keys == added).unwrap();
            // Out of a visual mode `space n` and `space X` leave that too.
            let leaves_the_mode = ["space n", "space X"].contains(&added) && keys != "space ?";
            let set = Action::of_text("set mode normal").unwrap();
            let then = leaves_the_mode.then_some(&set);
            let actions: Vec<&Action> = std::iter::once(&action).chain(then).collect();
            let texts: Vec<String> = actions.iter().map(|action| action.text()).collect();
            let sentences: Vec<&str> = actions.iter().map(|action| sentence_of(action)).collect();
            assert_eq!(line.actions, texts.join(", "), "{keys}");
            assert_eq!(line.sentence, sentences.join(" "), "{keys}");
        }
        let typing = listed(BUILT_IN, "space ? i");
        assert!(typing.iter().all(|line| line.keys != added));
    }
}

#[test]
fn the_keys_that_shift_a_line_have_their_names() {
    for (shifting, name) in [("space > >", "shift right"), ("space < <", "shift left")] {
        for keys in ["space ?", "space ? v", "space ? V"] {
            let lines = listed(BUILT_IN, keys);
            let line = lines.iter().find(|line| line.keys == shifting).unwrap();
            assert_eq!(line.label(), name, "{keys}");
        }
    }
}

#[test]
fn the_first_lines_say_how_to_close_the_list_in_every_mode() {
    for keys in ["space ? v", "space ? V", "space ? y"] {
        let lines = listed(BUILT_IN, keys);
        assert!(keys_of(&lines[..11]).contains(&"space ?"), "{keys}");
    }
}

#[test]
fn a_binding_that_cannot_run_gives_way_to_the_one_below() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "space ?");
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

    press(&mut view, "space ? y");

    for (keys, actions) in [
        ("i w", "select inside_word_or_whole_lines"),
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

/// `v` could run, but a waiting operator is only given up by it. By `:` it is too, and the prompt opens.
#[test]
fn after_an_operator_the_list_leaves_out_what_would_only_give_it_up() {
    let given_up_by = ["v", "ctrl-d", "ctrl-u"];
    let mut view = view_of(BUILT_IN);
    press(&mut view, "space ?");
    for keys in given_up_by {
        assert_eq!(count_of(&view, keys), 1, "{keys} before the operator");
    }

    press(&mut view, "y");

    for keys in given_up_by {
        assert_eq!(count_of(&view, keys), 0, "{keys}");
    }
    for keys in [
        "i w",
        "w",
        "3",
        "\" <character>",
        "escape",
        "space ?",
        "/",
        ":",
        "space t",
    ] {
        assert_eq!(count_of(&view, keys), 1, "{keys}");
    }
}

/// The later `w` is the one a press would run, so the list does not offer the motion below it.
#[test]
fn what_is_left_out_after_an_operator_still_hides_the_binding_below() {
    let mapping = format!("{BUILT_IN}[[layer]]\nkeys.\"w\" = \"set mode visual\"\n");
    let mut view = view_of(&mapping);

    press(&mut view, "space ? y");

    assert_eq!(count_of(&view, "w"), 0);
}

#[test]
fn a_begun_sequence_leaves_what_can_follow() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "space ? g");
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
        "space ?",
    );

    assert!(lines.iter().all(|line| line.keys != "w"));
    assert!(lines.iter().any(|line| line.keys == "b"));
}

#[test]
fn a_list_of_actions_has_all_their_texts_and_sentences() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "v l space ?");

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
fn the_keys_of_the_clipboard_are_listed() {
    let view = opened(BUILT_IN);

    for (keys, actions) in [
        ("cmd-c", "operator copy, select line"),
        ("cmd-x", "operator delete, select line"),
        ("cmd-v", "insert_clipboard"),
    ] {
        let listed = actions_for(&view, keys);
        assert_eq!(listed.as_deref(), Some(actions), "{keys}");
    }
}

#[test]
fn the_open_prompt_lists_its_own_keys() {
    let mut view = opened(BUILT_IN);

    press(&mut view, ":");

    let lines = view.frame().keys.unwrap();
    let keys: Vec<&str> = lines.iter().map(|line| line.keys.as_str()).collect();
    assert_eq!(keys, ["enter", "escape", "backspace", "wheel", "cmd-v"]);
}

#[test]
fn with_no_text_the_list_still_opens() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);
    assert!(view.selections().is_empty());

    press(&mut view, "space ?");

    assert_eq!(actions_for(&view, ":"), Some("ask_action".to_string()));
    assert_eq!(actions_for(&view, "space ?"), Some("show_keys".to_string()));
    assert_eq!(actions_for(&view, "w"), None);
    assert_eq!(actions_for(&view, "click"), None);
}

/// A document with no text can still be left: `space ?` says how, and `:q` closes the window.
#[test]
fn with_no_text_the_prompt_opens_and_closes_the_window() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![lost_block(1)]);

    press(&mut view, "space ? :");
    assert_eq!(view.frame().prompt.as_deref(), Some(""));
    assert_eq!(
        actions_for(&view, "enter"),
        Some("prompt_accept".to_string())
    );

    press(&mut view, "q enter");
    assert_eq!(view.next_effect(), Some(Effect::CloseWindow));
    assert_eq!(view.frame().prompt, None);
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

/// The window has 20 rows and the list has more keys than that.
#[test]
fn the_full_list_leaves_the_text_3_rows() {
    let mut view = opened(BUILT_IN);
    assert_eq!(view.frame().key_rows, 17);
    assert_eq!(view.frame().rows.len(), 3);

    press(&mut view, "space ?");
    assert_eq!(view.frame().key_rows, 0);
    assert_eq!(view.frame().rows.len(), 20);
}

#[test]
fn in_a_tall_window_every_key_is_shown() {
    let mut view = view_with_mapping(BUILT_IN, 100);

    press(&mut view, "space ?");

    let frame = view.frame();
    assert_eq!(frame.key_rows, frame.keys.unwrap().len());
}

#[test]
fn a_list_shorter_than_its_most_rows_takes_as_many_as_it_has() {
    let mut view = opened(BUILT_IN);

    press(&mut view, "g");

    let frame = view.frame();
    assert_eq!(frame.keys.unwrap().len(), 1);
    assert_eq!(frame.key_rows, 1);
    assert_eq!(frame.rows.len(), 19);
}

#[test]
fn a_move_with_the_list_open_keeps_the_head_above_it() {
    let mut view = opened(BUILT_IN);

    for row in [2, 2, 2] {
        press(&mut view, "j");
        assert_eq!(row_of_the_cursor(&view), Some(row));
    }
    press(&mut view, "G");
    assert_eq!(row_of_the_cursor(&view), Some(2));
    assert_eq!(last_line(&view), 38);
}

#[test]
fn the_wheel_reaches_the_last_line_above_the_open_list() {
    let mut view = opened(BUILT_IN);

    view.take(Input::Wheel { rows: 100 });

    assert_eq!(view.frame().rows.len(), 3);
    assert_eq!(last_line(&view), 38);
}

#[test]
fn opening_the_list_scrolls_just_enough_to_keep_the_head_in_view() {
    let mut view = view_of(BUILT_IN);
    press(&mut view, "1 9 G");
    assert_eq!(row_of_the_cursor(&view), Some(19));

    press(&mut view, "space ?");
    assert_eq!(row_of_the_cursor(&view), Some(2));
    assert_eq!(first_line(&view), 18);

    press(&mut view, "space ?");
    assert_eq!(row_of_the_cursor(&view), Some(2));
    assert_eq!(first_line(&view), 18);
}

/// After `g` the list has one row, so of 20 rows the text has 19 above it, and of 15 it has 14.
#[test]
fn a_smaller_window_keeps_the_head_above_the_open_list() {
    let mut view = opened(BUILT_IN);
    press(&mut view, "G g");
    assert_eq!(row_of_the_cursor(&view), Some(18));

    view.take(Input::Resize { rows: 15 });

    assert_eq!(row_of_the_cursor(&view), Some(13));
    assert_eq!(last_line(&view), 38);
}

/// Of the 39 rows the last 3 are above the list, and 20 are in the window once it is closed.
#[test]
fn closing_the_list_at_the_end_fills_the_window() {
    let mut view = opened(BUILT_IN);
    press(&mut view, "G");
    assert_eq!(first_line(&view), 37);

    press(&mut view, "space ?");

    assert_eq!(first_line(&view), 20);
    assert_eq!(last_line(&view), 38);
}

#[test]
fn opening_the_list_leaves_a_head_that_was_out_of_view_there() {
    let mut view = view_of(BUILT_IN);
    view.take(Input::Wheel { rows: 10 });

    press(&mut view, "space ?");

    assert_eq!(first_line(&view), 11);
    assert_eq!(row_of_the_cursor(&view), None);
}

/// After `g` the list is short, and a click drops the `g`, so the list is long again.
#[test]
fn a_list_that_grows_keeps_the_head_in_view() {
    let mut view = opened(BUILT_IN);
    press(&mut view, "g");

    view.take(Input::Click(Pointer { row: 15, column: 0 }));

    assert_eq!(view.frame().rows.len(), 3);
    assert_eq!(row_of_the_cursor(&view), Some(2));
}

#[test]
fn in_a_small_window_the_text_keeps_3_rows() {
    let mut view = view_with_mapping(BUILT_IN, 5);
    press(&mut view, "space ?");
    assert_eq!(view.frame().key_rows, 2);
    assert_eq!(view.frame().rows.len(), 3);

    for rows in 0..=3 {
        let mut view = view_with_mapping(BUILT_IN, rows);
        press(&mut view, "space ? j G ctrl-d");
        assert_eq!(view.frame().key_rows, 0, "{rows} rows");
        assert_eq!(view.frame().rows.len(), rows, "{rows} rows");
    }
}

#[test]
fn a_half_window_set_by_a_count_outlives_the_list() {
    let mut view = view_of(BUILT_IN);

    press(&mut view, "3 ctrl-d");
    assert_eq!(line_of_the_head(&view), 4);
    press(&mut view, "space ? ctrl-d");
    assert_eq!(line_of_the_head(&view), 7);
    press(&mut view, "space ? ctrl-d");
    assert_eq!(line_of_the_head(&view), 10);
}

fn row_of_the_cursor(view: &View) -> Option<usize> {
    view.frame().cursor.map(|cursor| cursor.row)
}

/// The number of the head's line, from 1.
fn line_of_the_head(view: &View) -> usize {
    VERSION_A[..head(view)].matches('\n').count() + 1
}

fn first_line(view: &View) -> usize {
    lines_shown(view)[0]
}

fn last_line(view: &View) -> usize {
    *lines_shown(view).last().unwrap()
}

/// The numbers of the lines among the rows shown.
fn lines_shown(view: &View) -> Vec<usize> {
    let line_of = |row: &Row| match row {
        Row::Line { line, .. } => Some(*line),
        Row::Gap | Row::Doing { .. } | Row::Header { .. } => None,
    };
    view.frame().rows.iter().filter_map(line_of).collect()
}

/// The lines for every layer of a mapping with the layers `text` gives, when every action can run.
fn lines_of(text: &str) -> Vec<KeyHint> {
    let mapping = read_mapping(&format!("name = \"test\"\n{text}"), &|_| None).unwrap();
    let layers: Vec<&Layer> = mapping.layers().iter().rev().collect();
    key_list(&layers, &|_| true)
}

fn view_of(mapping: &str) -> View {
    view_with_mapping(mapping, 20)
}

fn opened(mapping: &str) -> View {
    let mut view = view_of(mapping);
    press(&mut view, "space ?");
    view
}

fn listed(mapping: &str, keys: &str) -> Vec<KeyHint> {
    let mut view = view_of(mapping);
    press(&mut view, keys);
    view.frame().keys.unwrap()
}

fn line_for(view: &View, keys: &str) -> Option<KeyHint> {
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

fn keys_and_actions(lines: &[KeyHint]) -> Vec<(&str, &str)> {
    lines
        .iter()
        .map(|line| (line.keys.as_str(), line.actions.as_str()))
        .collect()
}

fn keys_of(lines: &[KeyHint]) -> Vec<&str> {
    lines.iter().map(|line| line.keys.as_str()).collect()
}
