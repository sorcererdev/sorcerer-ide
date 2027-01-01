//! The themes that a person can choose from, and the list that they choose in.
#![cfg(target_os = "macos")]

mod support;

use gpui::{Entity, TestAppContext, VisualTestContext, WindowAppearance};
use sorcerer_ide_window::choosing_a_theme::{every_theme, theme_named};
use sorcerer_ide_window::document_window::DocumentWindow;
use support::{
    A_PATH, TestCore, all_rows_painted, last_painted, text_of_the_last_row, window_over,
};

#[test]
fn the_themes_come_in_order_and_each_is_found_by_its_name() {
    let names = every_theme().map(|theme| theme.name);

    assert_eq!(
        names,
        ["flatwhite", "everforest", "zenburn", "catppuccin", "github"]
    );
    for theme in every_theme() {
        assert_eq!(theme_named(theme.name), Some(theme));
    }
    assert_eq!(theme_named("solarized"), None);
}

#[gpui::test]
fn each_theme_is_in_the_list_and_is_painted_once_it_is_taken(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);

    for theme in every_theme() {
        cx.simulate_keystrokes("space c");
        let listed = all_rows_painted(&window, cx);
        for other in every_theme() {
            assert!(listed.contains(other.name), "{} in {listed}", other.name);
        }

        cx.simulate_input(theme.name);
        cx.simulate_keystrokes("enter");

        for (appearance, palette) in [
            (WindowAppearance::Dark, theme.dark),
            (WindowAppearance::Light, theme.light),
        ] {
            window.update(cx, |window, cx| window.appearance_changed(appearance, cx));
            cx.run_until_parked();

            let painted = last_painted(&window, cx);
            assert_eq!(painted.background, palette.background, "{}", theme.name);
            let status = text_of_the_last_row(&painted);
            assert!(status.starts_with(theme.name), "{status}");
        }
    }
}

/// So `ctrl-n` goes to the one behind it.
#[gpui::test]
fn the_list_begins_at_the_theme_that_is_painted(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    let [_, everforest, zenburn, catppuccin, _] = every_theme();
    window.update(cx, |window, cx| {
        window.appearance_changed(WindowAppearance::Dark, cx);
        window.paint_in(everforest, cx);
    });
    cx.run_until_parked();
    assert_eq!(background(&window, cx), everforest.dark.background);

    for next in [zenburn, catppuccin] {
        cx.simulate_keystrokes("space c ctrl-n enter");

        assert_eq!(background(&window, cx), next.dark.background);
    }
}

#[gpui::test]
fn the_window_tries_on_the_chosen_theme_while_the_list_is_open(cx: &mut TestAppContext) {
    let core = TestCore::with_version_a();
    let (window, cx) = window_over(core.settled_view(A_PATH), cx);
    window.update(cx, |window, cx| {
        window.appearance_changed(WindowAppearance::Dark, cx);
    });
    let [flatwhite, everforest, zenburn, catppuccin, _] = every_theme();

    for (keys, painted_in) in [
        ("space c", flatwhite),
        ("ctrl-n", everforest),
        ("down", zenburn),
        ("up", everforest),
        ("c a t", catppuccin),
        // No theme is left.
        ("q", flatwhite),
        ("backspace", catppuccin),
        ("escape", flatwhite),
        ("space c ctrl-n enter", everforest),
        ("space c ctrl-n", zenburn),
        ("escape", everforest),
    ] {
        cx.simulate_keystrokes(keys);

        assert_eq!(
            background(&window, cx),
            painted_in.dark.background,
            "{keys}"
        );
    }
}

fn background(window: &Entity<DocumentWindow>, cx: &mut VisualTestContext) -> gpui::Hsla {
    last_painted(window, cx).background
}
