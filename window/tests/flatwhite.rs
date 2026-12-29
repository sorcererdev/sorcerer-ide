//! The theme flatwhite, with no window.
#![cfg(target_os = "macos")]

use sorcerer_ide_view::color::colors::Color;
use sorcerer_ide_window::built_in_themes::flatwhite;

#[test]
fn what_is_to_be_found_at_a_glance_has_a_color_behind_it_in_light_and_in_dark() {
    let theme = flatwhite::theme();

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

        assert!(light.is_some(), "{color:?}");
        assert!(dark.is_some(), "{color:?}");
        assert_ne!(light, dark, "{color:?}");
    }
}

#[test]
fn most_code_has_colored_letters_and_nothing_behind_them() {
    let theme = flatwhite::theme();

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

            assert_eq!(style.behind, None, "{color:?}");
            assert_ne!(style, palette.style(Color::Plain), "{color:?}");
        }
    }
}

#[test]
fn plain_text_has_no_color_behind_it() {
    let theme = flatwhite::theme();

    assert_eq!(theme.light.style(Color::Plain).behind, None);
    assert_eq!(theme.dark.style(Color::Plain).behind, None);
}
