//! What holds for any theme, with no window. Each theme that comes with the window has a test file of its
//! own.
#![cfg(target_os = "macos")]

use gpui::{Hsla, Rgba, WindowAppearance};
use sorcerer_ide_window::built_in_themes::{flatwhite, github};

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
    for theme in [flatwhite::theme(), github::theme()] {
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

#[test]
fn the_two_bands_are_told_apart_and_from_the_background() {
    for theme in [flatwhite::theme(), github::theme()] {
        for palette in [theme.light, theme.dark] {
            assert_ne!(palette.header_band, palette.header_band_here);
            assert_ne!(palette.header_band, palette.background);
            assert_ne!(palette.header_band_here, palette.background);
        }
    }
}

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
