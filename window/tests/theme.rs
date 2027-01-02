//! What holds for any theme, with no window. Each theme that comes with the window has a test file of its
//! own.
#![cfg(target_os = "macos")]

use gpui::{Hsla, Rgba, WindowAppearance};
use sorcerer_ide_view::color::colors::Color;
use sorcerer_ide_window::built_in_themes::flatwhite;
use sorcerer_ide_window::choosing_a_theme::every_theme;

#[test]
fn the_palette_goes_by_the_system() {
    let theme = flatwhite::theme();

    for light in [WindowAppearance::Light, WindowAppearance::VibrantLight] {
        assert_eq!(theme.palette_for(light), theme.light);
    }
    for dark in [WindowAppearance::Dark, WindowAppearance::VibrantDark] {
        assert_eq!(theme.palette_for(dark), theme.dark);
    }
}

#[test]
fn a_header_is_easy_to_read_on_both_its_bands_in_every_theme() {
    for theme in every_theme() {
        for (name, palette) in [("light", theme.light), ("dark", theme.dark)] {
            for band in [palette.header_band, palette.header_band_here] {
                let contrast = contrast_of(palette.header, band);

                assert!(
                    contrast >= 4.5,
                    "{} {name}: {contrast} on {band:?}",
                    theme.name
                );
            }
        }
    }
}

/// Letters on a light that moves are read a moment later where it has gone, so there the 3 of large text is enough.
#[test]
fn a_header_at_work_is_read_on_its_band_and_under_the_light_in_every_theme() {
    for theme in every_theme() {
        for (name, palette) in [("light", theme.light), ("dark", theme.dark)] {
            let band = palette.at_work_band();
            let brightest = band.blend(palette.at_work_light());
            for (behind, least) in [(band, 4.5), (brightest, 3.0)] {
                let contrast = contrast_of(palette.at_work(), behind);

                assert!(
                    contrast >= least,
                    "{} {name}: {contrast}, not {least}, on {behind:?}",
                    theme.name
                );
            }
        }
    }
}

#[test]
fn the_two_bands_are_told_apart_and_from_the_background() {
    for theme in every_theme() {
        for palette in [theme.light, theme.dark] {
            assert_ne!(palette.header_band, palette.header_band_here);
            assert_ne!(palette.header_band, palette.background);
            assert_ne!(palette.header_band_here, palette.background);
        }
    }
}

/// The web's rules ask 3 of what is no text and says something.
#[test]
fn a_mark_in_the_margin_is_seen_on_the_background_in_every_theme() {
    for theme in every_theme() {
        for (name, palette) in [("light", theme.light), ("dark", theme.dark)] {
            let contrast = contrast_of(palette.to_review, palette.background);

            assert!(contrast >= 3.0, "{} {name}: {contrast}", theme.name);
        }
    }
}

/// The quietest code, comments and marks, has less than 4.5 on the background already, so what holds for all code
/// is the 3 that the web's rules ask of large text. Plain code has the 4.5.
#[test]
fn code_is_read_on_a_match_in_every_theme() {
    for theme in every_theme() {
        for (name, palette) in [("light", theme.light), ("dark", theme.dark)] {
            for behind in [palette.found, palette.found_here] {
                let plain = contrast_of(palette.code.plain.letters, behind);
                assert!(plain >= 4.5, "{} {name}: {plain}", theme.name);
                for color in EVERY_COLOR {
                    let contrast = contrast_of(palette.style(color).letters, behind);
                    assert!(
                        contrast >= 3.0,
                        "{} {name}: {contrast} for {color:?} on {behind:?}",
                        theme.name
                    );
                }
            }
        }
    }
}

/// In a list the letters that were typed are marked. The chosen row has the color of a key's name, and the others are
/// plain.
#[test]
fn letters_are_read_on_a_match_in_every_theme() {
    for theme in every_theme() {
        for (name, palette) in [("light", theme.light), ("dark", theme.dark)] {
            for letters in [palette.key_name, palette.code.plain.letters] {
                let contrast = contrast_of(letters, palette.found);
                assert!(contrast >= 4.5, "{} {name}: {contrast}", theme.name);
            }
        }
    }
}

#[test]
fn the_match_with_the_cursor_is_told_from_the_others_and_from_the_selection() {
    for theme in every_theme() {
        for palette in [theme.light, theme.dark] {
            for other in [palette.background, palette.selection, palette.cursor_block] {
                assert_ne!(palette.found, other);
                assert_ne!(palette.found_here, other);
            }
            assert_ne!(palette.found, palette.found_here);
        }
    }
}

const EVERY_COLOR: [Color; 25] = [
    Color::Plain,
    Color::Keyword,
    Color::Control,
    Color::Myself,
    Color::Text,
    Color::Escape,
    Color::Comment,
    Color::DocComment,
    Color::Type,
    Color::BuiltInType,
    Color::Variant,
    Color::Module,
    Color::Definition,
    Color::TypeDefinition,
    Color::Function,
    Color::Macro,
    Color::Parameter,
    Color::Number,
    Color::Constant,
    Color::Property,
    Color::Label,
    Color::Operator,
    Color::Punctuation,
    Color::Attribute,
    Color::Heading,
];

/// The contrast between two colors as the web's accessibility rules count it, from 1 for the same color to 21
/// for black on white.
fn contrast_of(one: Hsla, other: Hsla) -> f32 {
    let (one, other) = (luminance_of(one), luminance_of(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// How light a color looks, from 0 for black to 1 for white.
fn luminance_of(color: Hsla) -> f32 {
    let color = Rgba::from(color);
    let linear = |part: f32| {
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}
