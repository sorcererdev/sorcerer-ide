//! The list of color themes: the window says which there are, and is asked for the one that is chosen.

mod support;

use sorcerer_ide_view::effect::Effect;
use sorcerer_ide_view::frame::ChoiceIs;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::theme_list::Themes;
use sorcerer_ide_view::view::View;
use support::{head, press, view_with_mapping};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn a_key_lists_the_themes_wherever_no_text_is_typed() {
    for keys in ["space c", "v space c", "V space c", ": t h e m e enter"] {
        let mut view = in_everforest();

        press(&mut view, keys);

        let list = view.frame().choices.expect("the list is open");
        assert_eq!(list.label, "theme: ", "{keys}");
        assert_eq!(rows(&view), ["flatwhite", "everforest", "zenburn"]);
        assert_eq!(view.context("list"), Some("open"), "{keys}");
        assert_eq!(view.next_effect(), None, "{keys}");
    }
}

#[test]
fn the_theme_that_is_shown_is_chosen_at_first() {
    let mut view = in_everforest();

    press(&mut view, "space c");

    assert_eq!(chosen(&view).as_deref(), Some("everforest"));
}

#[test]
fn enter_asks_the_window_for_the_chosen_theme_and_closes_the_list() {
    for (keys, name) in [
        ("enter", "everforest"),
        ("ctrl-n enter", "zenburn"),
        ("down down enter", "zenburn"),
        ("ctrl-p enter", "flatwhite"),
        ("up up enter", "flatwhite"),
        ("z b enter", "zenburn"),
        ("z backspace enter", "flatwhite"),
    ] {
        let mut view = in_everforest();
        let head_before = head(&view);

        press(&mut view, &format!("space c {keys}"));

        let asked = Effect::PaintIn(name.to_string());
        assert_eq!(view.next_effect(), Some(asked), "{keys}");
        assert_eq!(view.next_effect(), None, "{keys}");
        assert_eq!(view.context("prompt"), Some("closed"), "{keys}");
        assert_eq!(head(&view), head_before, "{keys}");
    }
}

#[test]
fn with_no_theme_left_enter_does_nothing() {
    let mut view = in_everforest();

    press(&mut view, "space c q enter");

    assert!(rows(&view).is_empty());
    assert_eq!(view.next_effect(), None);
    assert_eq!(view.context("prompt"), Some("open"));
}

#[test]
fn escape_closes_the_list_and_leaves_the_theme() {
    let mut view = in_everforest();

    press(&mut view, "space c ctrl-n escape");

    assert_eq!(view.frame().choices, None);
    assert_eq!(view.next_effect(), None);
}

#[test]
fn what_the_window_says_is_shown_until_the_next_key() {
    let mut view = in_everforest();

    view.take(Input::Notice("everforest".to_string()));
    assert_eq!(view.status(), "everforest");

    press(&mut view, "j");
    assert_eq!(view.status(), "main  1 block");
}

/// A view in a window that has three themes and paints in the second.
fn in_everforest() -> View {
    let mut view = view_with_mapping(BUILT_IN, 20);
    let names = ["flatwhite", "everforest", "zenburn"];
    view.take(Input::Themes(Themes {
        names: names.map(String::from).to_vec(),
        shown: "everforest".to_string(),
    }));
    view
}

fn rows(view: &View) -> Vec<String> {
    let list = view.frame().choices.expect("the list is open");
    list.rows.into_iter().map(|row| row.text).collect()
}

fn chosen(view: &View) -> Option<String> {
    let list = view.frame().choices?;
    let mut rows = list.rows.into_iter();
    Some(rows.find(|row| row.is == ChoiceIs::Chosen)?.text)
}
