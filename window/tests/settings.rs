//! A person's settings of the window, from the text of `window.toml`. No test reads the environment or asks macOS.
#![cfg(target_os = "macos")]

use sorcerer_ide_window::built_in_themes::{flatwhite, zenburn};
use sorcerer_ide_window::choosing_a_theme::every_theme;
use sorcerer_ide_window::settings::{Movement, Settings, settings_at_start};

fn settings_of(text: &str) -> (Settings, Option<String>) {
    settings_at_start(Some(Ok(text.to_string())))
}

fn with_movement(movement: Movement) -> Settings {
    Settings {
        movement,
        ..Settings::default()
    }
}

#[test]
fn the_movement_is_smooth_unless_the_file_says_none() {
    assert_eq!(
        settings_at_start(None),
        (with_movement(Movement::Smooth), None)
    );
    for (text, movement) in [
        ("", Movement::Smooth),
        ("# movement = \"none\"\n", Movement::Smooth),
        ("movement = \"smooth\"\n", Movement::Smooth),
        ("movement = \"none\"\n", Movement::None),
    ] {
        assert_eq!(settings_of(text), (with_movement(movement), None), "{text}");
    }
}

#[test]
fn the_theme_is_flatwhite_unless_the_file_names_another() {
    assert_eq!(Settings::default().theme, flatwhite::theme());
    for theme in every_theme() {
        let (settings, notice) = settings_of(&format!("theme = \"{}\"\n", theme.name));

        assert_eq!(settings.theme, theme);
        assert_eq!(notice, None);
    }
}

#[test]
fn the_file_can_have_both_settings_in_any_order() {
    let both = Settings {
        movement: Movement::None,
        theme: zenburn::theme(),
    };

    for text in [
        "movement = \"none\"\ntheme = \"zenburn\"\n",
        "theme = \"zenburn\"\nmovement = \"none\"\n",
    ] {
        assert_eq!(settings_of(text), (both, None), "{text}");
    }
}

/// The file is set aside whole, so a good line beside the fault is not in force either.
#[test]
fn a_file_with_a_fault_is_set_aside_with_a_notice() {
    for (text, notice) in [
        (
            "\nmovement = \"slow\"\n",
            "window.toml, line 2: movement is `slow`, and can be smooth or none",
        ),
        (
            "movement = 3\n",
            "window.toml, line 1: movement is `3`, and can be smooth or none",
        ),
        (
            "movement = \"none\"\nspeed = 2\n",
            "window.toml, line 2: there is no setting `speed`, only movement and theme",
        ),
        (
            "movement = \"a\\nb\"\n",
            r"window.toml, line 1: movement is `a\nb`, and can be smooth or none",
        ),
        (
            "movement = \"none\"\ntheme = \"Zenburn\"\n",
            "window.toml, line 2: theme is `Zenburn`, and can be flatwhite, everforest, zenburn, catppuccin or github",
        ),
    ] {
        let expected = (Settings::default(), Some(notice.to_string()));
        assert_eq!(settings_of(text), expected, "{text}");
    }
    let (settings, notice) = settings_of("movement = \"none\"\nmovement =\n");
    assert_eq!(settings, Settings::default());
    assert!(notice.unwrap().starts_with("window.toml, line 2: "));
}

#[test]
fn a_file_that_cannot_be_read_gives_its_notice() {
    let why = "window.toml cannot be read: permission denied".to_string();
    let read = settings_at_start(Some(Err(why.clone())));
    assert_eq!(read, (Settings::default(), Some(why)));
}

/// Text that is no TOML, or TOML that no one means to write: a notice of one row at most.
#[test]
fn an_odd_file_has_at_most_a_notice_of_one_row() {
    for text in [
        "\0",
        "=",
        "é = 1",
        "\"\" = 1",
        "movement",
        "movement = é",
        "movement = {}",
        "movement = nan",
        "movement = 1979-05-27",
        "movement = [\"none\",\n\"é\"]",
        "movement = \"none\"\nmovement = \"none\"",
        "movement.a = 1",
        "[movement]\nx = 1\n",
        "[movement.é.\"x\"]\n",
        "[[movement]]\n",
        "\u{feff}movement = 3",
        "theme = [\"zenburn\",\n\"github\"]",
        "[theme]\nx = 1\n",
    ] {
        let (settings, notice) = settings_of(text);
        assert_eq!(settings, Settings::default(), "{text:?}");
        let notice = notice.unwrap_or_else(|| panic!("no notice for {text:?}"));
        assert!(!notice.contains('\n'), "{notice:?}");
    }
    for text in [
        "\u{feff}movement = \"none\"",
        "movement = \"none\"\r\n",
        "\"movement\" = 'none'",
        "movement = \"\"\"none\"\"\"",
    ] {
        let expected = (with_movement(Movement::None), None);
        assert_eq!(settings_of(text), expected, "{text:?}");
    }
}
