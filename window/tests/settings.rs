//! A person's settings of the window, from the text of `window.toml`. No test reads the environment or asks macOS.
#![cfg(target_os = "macos")]

use sorcerer_ide_window::settings::{Movement, movement_at_start};

fn movement_of(text: &str) -> (Movement, Option<String>) {
    movement_at_start(Some(Ok(text.to_string())))
}

#[test]
fn the_movement_is_smooth_unless_the_file_says_none() {
    assert_eq!(movement_at_start(None), (Movement::Smooth, None));
    for (text, movement) in [
        ("", Movement::Smooth),
        ("# movement = \"none\"\n", Movement::Smooth),
        ("movement = \"smooth\"\n", Movement::Smooth),
        ("movement = \"none\"\n", Movement::None),
    ] {
        assert_eq!(movement_of(text), (movement, None), "{text}");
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
            "window.toml, line 2: there is no setting `speed`, only movement",
        ),
        (
            "movement = \"a\\nb\"\n",
            r"window.toml, line 1: movement is `a\nb`, and can be smooth or none",
        ),
    ] {
        let expected = (Movement::Smooth, Some(notice.to_string()));
        assert_eq!(movement_of(text), expected, "{text}");
    }
    let (movement, notice) = movement_of("movement = \"none\"\nmovement =\n");
    assert_eq!(movement, Movement::Smooth);
    assert!(notice.unwrap().starts_with("window.toml, line 2: "));
}

#[test]
fn a_file_that_cannot_be_read_gives_its_notice() {
    let why = "window.toml cannot be read: permission denied".to_string();
    let read = movement_at_start(Some(Err(why.clone())));
    assert_eq!(read, (Movement::Smooth, Some(why)));
}
