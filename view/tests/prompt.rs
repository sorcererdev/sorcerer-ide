//! The prompt: a line typed after `:` that runs an action by name, and a notice in the status row.
//! The view shows version A of `fixed_clock.rs`, whose line 38, the last, starts at byte 1044.

mod support;

use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::view::View;
use support::{
    VERSION_A, anchor_and_head, block, document, head, press, put_the_head_at, view_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn a_short_name_runs_what_it_names() {
    let mut view = view_of_version_a();

    press(&mut view, ": q enter");

    assert_eq!(view.next_effect(), Some(Effect::CloseWindow));
    assert_eq!(view.next_effect(), None);
    assert_closed(&view);
}

#[test]
fn what_is_typed_is_the_prompts_line() {
    let mut view = view_of_version_a();
    assert_closed(&view);

    for (keys, line) in [
        (":", ""),
        ("m o", "mo"),
        ("backspace", "m"),
        ("space x", "m x"),
        (": 0 3 \" y", "m x:03\"y"),
    ] {
        press(&mut view, keys);
        assert_eq!(view.context("prompt"), Some("open"), "{keys}");
        assert_eq!(view.frame().prompt.as_deref(), Some(line), "{keys}");
    }

    press(&mut view, "escape");
    assert_closed(&view);
    assert_eq!(view.next_effect(), None);
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn an_action_is_run_by_its_text() {
    let mut view = view_of_version_a();

    press(&mut view, ": m o v e space l i n e enter");

    assert_eq!(head(&view), 1044);
    assert_eq!(view.frame().cursor.unwrap().row, 19);
    assert_closed(&view);
}

#[test]
fn spaces_around_a_line_do_not_matter_but_one_that_is_an_argument_does() {
    let mut view = view_of_version_a();
    press(&mut view, ": space q space enter");
    assert_eq!(view.next_effect(), Some(Effect::CloseWindow));

    press(&mut view, &typed_line("move to_character  "));
    let first_space = VERSION_A.find(' ').unwrap();
    assert_eq!(head(&view), first_space);
}

#[test]
fn a_line_that_is_no_action_is_said_until_the_next_key() {
    let mut view = view_of_version_a();

    press(&mut view, ": z enter");
    assert_eq!(view.status(), "no action named z");
    assert_closed(&view);

    press(&mut view, "j");
    assert_eq!(view.status(), "main  1 block");
}

#[test]
fn an_action_that_cannot_run_says_why() {
    for (line, status) in [
        (
            "move to_character",
            "move to_character wants a character, which was not given",
        ),
        ("copy", "copy cannot run now"),
        ("prompt_accept", "prompt_accept cannot run now"),
        ("place_cursor", "place_cursor cannot run now"),
        ("scroll_with_wheel", "scroll_with_wheel cannot run now"),
    ] {
        let mut view = view_of_version_a();
        press(&mut view, &typed_line(line));
        assert_eq!(view.status(), status);
        assert_closed(&view);
    }
}

#[test]
fn an_empty_line_closes_the_prompt_and_says_nothing() {
    for keys in [": enter", ": space space enter", ": backspace"] {
        let mut view = view_of_version_a();
        press(&mut view, keys);
        assert_closed(&view);
        assert_eq!(view.status(), "main  1 block", "{keys}");
        assert_eq!(head(&view), 0, "{keys}");
    }
}

#[test]
fn the_last_character_goes_whole() {
    let mut view = view_of_version_a();

    press(&mut view, ": a é backspace");

    assert_eq!(view.frame().prompt.as_deref(), Some("a"));
}

#[test]
fn a_key_typed_in_the_prompt_does_nothing_in_the_document() {
    let mut view = view_of_version_a();
    press(&mut view, "j :");
    let cursor = view.frame().cursor;

    press(&mut view, "j G v y f1");

    assert_eq!(view.frame().prompt.as_deref(), Some("jGvy"));
    assert_eq!(head(&view), 56);
    assert_eq!(view.frame().cursor, cursor);
    assert_eq!(view.context("mode"), Some("normal"));
    assert_eq!(view.context("waiting"), Some("nothing"));
    assert_eq!(view.frame().keys, None);
}

/// A selection looks the same while a line is typed: only the keys of its mode are held back.
#[test]
fn a_selection_stays_as_it_is_while_a_line_is_typed() {
    for keys in ["v l l", "V j"] {
        let mut view = view_of_version_a();
        press(&mut view, keys);
        let (before, covered) = (view.frame(), view.covered());

        press(&mut view, ": x");

        assert_eq!(view.covered(), covered, "{keys}");
        assert_eq!(view.frame().rows, before.rows, "{keys}");
        assert_eq!(view.frame().cursor, before.cursor, "{keys}");
    }
}

/// `3 :` keeps the count for the line's action. A prompt closed with nothing run drops it, as in
/// `nvim --clean`.
#[test]
fn a_count_is_used_by_the_line_or_dropped_with_it() {
    let mut view = view_of_version_a();
    press(&mut view, &format!("3 {}", typed_line("move down")));
    assert_eq!(line_of_the_head(&view), 4);

    for keys in ["3 : escape", "3 : enter", "3 : backspace", "3 : z enter"] {
        let mut view = view_of_version_a();
        press(&mut view, keys);
        assert_eq!(view.context("count"), Some("none"), "{keys}");
        press(&mut view, "j");
        assert_eq!(line_of_the_head(&view), 2, "{keys}");
    }
}

#[test]
fn a_line_may_leave_an_operator_waiting() {
    let mut view = view_of_version_a();
    put_the_head_at(&mut view, 1033);

    press(&mut view, &typed_line("operator copy"));
    assert_eq!(view.context("waiting"), Some("operator"));
    press(&mut view, "i w");

    assert_eq!(view.register().unwrap().text, "time");
    assert_eq!(anchor_and_head(&view), (1033, 1033));
}

/// The line's action is one of the row, so what comes after `prompt_accept` runs only if it can run.
#[test]
fn what_follows_the_line_in_its_row_waits_on_the_lines_action() {
    let toml = format!(
        "{BUILT_IN}[[layer]]\nwhen = \"prompt == open\"\nkeys.\"enter\" = [\"prompt_accept\", \"move down\"]\n"
    );
    for (line, line_after) in [("move down", 3), ("copy", 1)] {
        let mut view = view_with_mapping(&toml, 20);
        press(&mut view, &typed_line(line));
        assert_eq!(line_of_the_head(&view), line_after, "{line}");
    }
}

#[test]
fn a_notice_stays_until_a_key_is_pressed() {
    let notice = "keys.toml, line 3: no action named moov";
    let mut view = view_of_version_a().with_notice(notice.to_string());
    assert_eq!(view.status(), notice);

    view.take(document(vec![block(1, "a\nb\n")]));
    assert_eq!(view.status(), notice);
    assert_eq!(view.frame().status, notice);

    press(&mut view, "x");
    assert_eq!(view.status(), "main  1 block");
}

fn view_of_version_a() -> View {
    view_with_mapping(BUILT_IN, 20)
}

/// The keys that open the prompt, type `line` and run it, as `press` takes them.
fn typed_line(line: &str) -> String {
    let typed: Vec<String> = line
        .chars()
        .map(|character| match character {
            ' ' => "space".to_string(),
            other => other.to_string(),
        })
        .collect();
    format!(": {} enter", typed.join(" "))
}

fn assert_closed(view: &View) {
    assert_eq!(view.context("prompt"), Some("closed"));
    assert_eq!(view.frame().prompt, None);
}

/// The number of the head's line, from 1.
fn line_of_the_head(view: &View) -> usize {
    VERSION_A[..head(view)].matches('\n').count() + 1
}
