//! The theme github, with no window.
#![cfg(target_os = "macos")]

use sorcerer_ide_view::color::colors::Color;
use sorcerer_ide_window::built_in_themes::github;

#[test]
fn a_keyword_has_no_color_behind_it() {
    let theme = github::theme();

    assert_eq!(theme.light.style(Color::Keyword).behind, None);
    assert_eq!(theme.dark.style(Color::Keyword).behind, None);
}

#[test]
fn a_keyword_does_not_look_like_plain_text() {
    let theme = github::theme();

    for palette in [theme.light, theme.dark] {
        assert_ne!(palette.style(Color::Keyword), palette.style(Color::Plain));
    }
}
