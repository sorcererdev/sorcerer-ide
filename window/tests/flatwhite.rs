//! The theme flatwhite, with no window.
#![cfg(target_os = "macos")]

use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_window::built_in_themes::flatwhite;

#[test]
fn what_is_to_be_found_at_a_glance_has_a_colour_behind_it_in_light_and_in_dark() {
    let theme = flatwhite::theme();

    for colour in [
        Colour::Control,
        Colour::Definition,
        Colour::TypeDefinition,
        Colour::Text,
        Colour::Number,
        Colour::Constant,
        Colour::Heading,
    ] {
        let light = theme.light.style(colour).behind;
        let dark = theme.dark.style(colour).behind;

        assert!(light.is_some(), "{colour:?}");
        assert!(dark.is_some(), "{colour:?}");
        assert_ne!(light, dark, "{colour:?}");
    }
}

#[test]
fn most_code_has_coloured_letters_and_nothing_behind_them() {
    let theme = flatwhite::theme();

    for palette in [theme.light, theme.dark] {
        for colour in [
            Colour::Keyword,
            Colour::Type,
            Colour::Variant,
            Colour::Function,
            Colour::Macro,
            Colour::Property,
            Colour::Operator,
        ] {
            let style = palette.style(colour);

            assert_eq!(style.behind, None, "{colour:?}");
            assert_ne!(style, palette.style(Colour::Plain), "{colour:?}");
        }
    }
}

#[test]
fn plain_text_has_no_colour_behind_it() {
    let theme = flatwhite::theme();

    assert_eq!(theme.light.style(Colour::Plain).behind, None);
    assert_eq!(theme.dark.style(Colour::Plain).behind, None);
}
