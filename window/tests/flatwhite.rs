//! Flatwhite and the themes that show code as it does, in colors of their own, with no window.
#![cfg(target_os = "macos")]

use sorcerer_ide_view::color::colors::Color;
use sorcerer_ide_window::built_in_themes::{catppuccin, everforest, flatwhite, zenburn};
use sorcerer_ide_window::theme::Theme;

fn flatwhite_and_its_like() -> [Theme; 4] {
    [
        flatwhite::theme(),
        everforest::theme(),
        zenburn::theme(),
        catppuccin::theme(),
    ]
}

#[test]
fn what_is_to_be_found_at_a_glance_has_a_color_behind_it_in_light_and_in_dark() {
    for theme in flatwhite_and_its_like() {
        for color in [
            Color::Control,
            Color::Definition,
            Color::TypeDefinition,
            Color::Text,
            Color::Number,
            Color::Constant,
            Color::Heading,
        ] {
            let light = theme.light.style(color).behind;
            let dark = theme.dark.style(color).behind;

            assert!(light.is_some(), "{} {color:?}", theme.name);
            assert!(dark.is_some(), "{} {color:?}", theme.name);
            assert_ne!(light, dark, "{} {color:?}", theme.name);
        }
    }
}

#[test]
fn most_code_has_colored_letters_and_nothing_behind_them() {
    for theme in flatwhite_and_its_like() {
        for palette in [theme.light, theme.dark] {
            for color in [
                Color::Keyword,
                Color::Type,
                Color::Variant,
                Color::Function,
                Color::Macro,
                Color::Property,
                Color::Operator,
            ] {
                let style = palette.style(color);

                assert_eq!(style.behind, None, "{} {color:?}", theme.name);
                assert_ne!(
                    style,
                    palette.style(Color::Plain),
                    "{} {color:?}",
                    theme.name
                );
            }
        }
    }
}

#[test]
fn plain_text_has_no_color_behind_it() {
    for theme in flatwhite_and_its_like() {
        assert_eq!(theme.light.style(Color::Plain).behind, None);
        assert_eq!(theme.dark.style(Color::Plain).behind, None);
    }
}
