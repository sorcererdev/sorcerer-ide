//! A person's own mapping: where its file is, how it is read, and what the view starts with when
//! the file has a fault. No test reads or sets the environment.

mod support;

use std::ffi::OsStr;

use std::path::PathBuf;

use sorcerer_ide_view::color::colors::NoColors;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::built_in;
use sorcerer_ide_view::keys::mapping::Mapping;
use sorcerer_ide_view::keys::mapping_at_start::mapping_at_start;
use sorcerer_ide_view::link::own_files::{own_file_path, own_file_text_at};
use sorcerer_ide_view::view::View;
use support::keys::assert_typed;
use support::{Desk, block, document, head, press, put_the_head_at, view_with_mapping};

const REBINDS_ONE_KEY: &str = r#"
name = "mine"
parent = "vim"
[[layer]]
keys."H" = "move first_non_blank"
keys."w" = false
"#;

#[test]
fn the_file_is_in_the_folder_for_settings() {
    for (config_home, home, app_data, expected) in [
        (Some("/c"), Some("/h"), None, Some("/c/sorcerer-ide")),
        (None, Some("/h"), None, Some("/h/.config/sorcerer-ide")),
        (Some(""), Some("/h"), None, Some("/h/.config/sorcerer-ide")),
        (Some("/c"), Some("/h"), Some("/a"), Some("/a/sorcerer-ide")),
        (None, Some(""), None, None),
        (None, None, None, None),
    ] {
        for file_name in ["keys.toml", "window.toml"] {
            assert_eq!(
                own_file_path(
                    file_name,
                    config_home.map(OsStr::new),
                    home.map(OsStr::new),
                    app_data.map(OsStr::new)
                ),
                expected.map(|folder| PathBuf::from(folder).join(file_name)),
                "{config_home:?} {home:?} {app_data:?}"
            );
        }
    }
}

/// A folder's name need not be UTF-8, and is not taken for one that is not set.
#[cfg(unix)]
#[test]
fn a_folder_whose_name_is_not_utf_8_is_found() {
    use std::os::unix::ffi::OsStrExt;
    let config_home = OsStr::from_bytes(b"/c\xff");

    let home = Some(OsStr::new("/h"));
    let path = own_file_path("keys.toml", Some(config_home), home, None).unwrap();

    assert!(path.starts_with(config_home), "{path:?}");
}

#[test]
fn a_file_with_a_parent_rebinds_one_key_and_takes_one_away() {
    let (mapping, notice) = mapping_at_start(Some(REBINDS_ONE_KEY));
    assert_eq!((mapping.name(), notice), ("mine", None));

    for (keys, from, expected) in [("H", 1020, 1028), ("w", 1028, 1028)] {
        let mut view = view_with_mapping(REBINDS_ONE_KEY, 20);
        put_the_head_at(&mut view, from);
        press(&mut view, keys);
        assert_eq!(head(&view), expected, "{keys}");
    }
    assert_eq!(head_after(mapping, "j"), 4, "j is the parent's");
}

/// The least a person may write: a parent, and one layer with one key.
#[test]
fn a_file_with_a_parent_needs_no_name() {
    let own = "parent = \"vim\"\n[[layer]]\nkeys.\"H\" = \"move first_non_blank\"\n";
    let (mapping, notice) = mapping_at_start(Some(own));
    assert_eq!((mapping.name(), notice), ("vim", None));

    let mut view = view_with_mapping(own, 20);
    put_the_head_at(&mut view, 1020);
    press(&mut view, "H");
    assert_eq!(head(&view), 1028);
    assert_eq!(head_after(mapping, "j"), 4, "j is the parent's");
}

/// The file that CONTRIBUTING.md shows, as it stands there. Its keys work, and none of them is taken from
/// what is typed.
#[test]
fn the_example_of_contributing_works() {
    let guide = include_str!("../../CONTRIBUTING.md");
    let from_the_example = guide.split_once("```toml\n").unwrap().1;
    let (example, _) = from_the_example.split_once("```").unwrap();
    assert_eq!(mapping_at_start(Some(example)).1, None);

    for (keys, text, at) in [
        ("$ H", "  one\ntwo\n", 2),
        ("i j a H j k", "jaH  one\ntwo\n", 2),
        ("i a j escape", "aj  one\ntwo\n", 1),
    ] {
        let mut desk = Desk::with_mapping(example, "  one\ntwo\n");
        desk.press(keys);
        assert_typed(&desk, text, at, "normal");
    }
}

#[test]
fn a_file_with_a_fault_is_set_aside_whole() {
    let good_lines = REBINDS_ONE_KEY.trim_start();
    for (fault, line, named) in [
        ("keys = [", 6, ""),
        ("[[layer]]\nkeys.\"x\" = \"moov left\"", 7, "moov"),
        ("[[layer]]\nwhen = \"moood == normal\"", 7, "moood"),
    ] {
        assert_set_aside(&format!("{good_lines}{fault}\n"), line, named);
    }
    assert_set_aside("name = \"mine\"\nparent = \"emacs\"\n", 2, "emacs");
}

/// The notice is one row, so what would break it or hide in it is written as an escape.
#[test]
fn a_notice_is_one_row_whatever_the_file_holds() {
    for (written, shown) in [
        (r"a\nb", r"a\nb"),
        (r"a\r\tb", r"a\r\tb"),
        (r"a\u001Bb", r"a\u{1b}b"),
        (r"a\u0085b", r"a\u{85}b"),
        (r"a\U00002028b", r"a\u{2028}b"),
        (r"a\U00002029b", r"a\u{2029}b"),
        ("é日", "é日"),
    ] {
        let text = format!("name = \"mine\"\nparent = \"{written}\"\n");
        let (_, notice) = mapping_at_start(Some(&text));
        let expected = format!("keys.toml, line 2: no mapping named `{shown}`");
        assert_eq!(notice, Some(expected));
    }
}

#[test]
fn with_no_file_the_view_starts_with_the_built_in_mapping() {
    let (mapping, notice) = mapping_at_start(None);
    assert_eq!((mapping.name(), notice), ("vim", None));
}

#[test]
fn the_file_is_read_as_text() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("keys.toml");
    assert_eq!(own_file_text_at(&path), None);

    std::fs::write(&path, REBINDS_ONE_KEY).unwrap();
    assert_eq!(
        own_file_text_at(&path),
        Some(Ok(REBINDS_ONE_KEY.to_string()))
    );
}

/// There is no line to name, so the notice names the file alone.
#[test]
fn a_file_that_is_no_text_gives_a_notice() {
    let folder = tempfile::TempDir::new().unwrap();
    let path = folder.path().join("keys.toml");
    std::fs::write(&path, b"name = \"\xff\"\n").unwrap();

    let notice = own_file_text_at(&path).unwrap().unwrap_err();
    assert!(notice.starts_with("keys.toml cannot be read: "), "{notice}");

    let a_folder = own_file_text_at(folder.path()).unwrap();
    assert!(a_folder.is_err(), "{a_folder:?}");
}

/// The window has a file of its own beside this one. A fault in each is told, that of the keys first.
#[test]
fn two_files_with_a_fault_are_both_told() {
    let view = View::opening(None, Box::new(NoColors), built_in("vim").unwrap());
    let view = view.with_notice("keys.toml, line 1: a".to_string());
    let view = view.with_notice("window.toml, line 2: b".to_string());
    assert_eq!(
        view.status(),
        "keys.toml, line 1: a; window.toml, line 2: b"
    );
}

/// The mapping is the built-in one, with none of the file's own keys, and the notice names the
/// `line` and has the word `named` in it.
fn assert_set_aside(text: &str, line: usize, named: &str) {
    let (mapping, notice) = mapping_at_start(Some(text));
    let notice = notice.unwrap();

    assert_eq!(mapping.name(), "vim", "{text}");
    assert!(mapping == built_in("vim").unwrap(), "{text}");
    assert_eq!(head_after(mapping, "j"), 4, "{text}");
    let start = format!("keys.toml, line {line}: ");
    assert!(notice.starts_with(&start), "{notice} should start {start}");
    assert!(notice.contains(named), "{notice} should name {named}");
}

/// Where the head is after `keys`, from the start of a text of two lines.
fn head_after(mapping: Mapping, keys: &str) -> usize {
    let mut view = View::opening(None, Box::new(NoColors), mapping);
    view.take(document(vec![block(1, "a b\nc\n")]));
    view.take(Input::Resize { rows: 20 });
    press(&mut view, keys);
    head(&view)
}
