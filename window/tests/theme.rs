//! What holds for any theme, with no window. Each theme that comes with the window has a test file of its
//! own.
#![cfg(target_os = "macos")]

use gpui::WindowAppearance;
use sorcerer_ide_window::built_in_themes::flatwhite;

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
