//! The measurement of typing: what it takes, and where it may type. The run itself needs a real window.
#![cfg(target_os = "macos")]

use std::path::Path;

use sorcerer_ide_window::measuring::Measuring;

#[test]
fn it_takes_a_file_and_two_rows_of_keys() {
    let measuring = |given: &[&str]| {
        let arguments: Vec<String> = given.iter().map(ToString::to_string).collect();
        Measuring::of_arguments(&arguments)
    };

    let asked = measuring(&["src/a.rs", "3 6 shift-g o", "enter / / space"]).unwrap();

    assert_eq!(asked.file, "src/a.rs");
    assert!(measuring(&[]).is_none());
    assert!(measuring(&["src/a.rs", "o"]).is_none());
    assert!(measuring(&["src/a.rs", "hyper-o", "enter"]).is_none());
}

/// It types into a file, so it never runs in a repository that somebody works in.
#[test]
fn it_types_only_in_the_temporary_folder() {
    let scratch = std::env::temp_dir();

    assert!(Measuring::may_type_in(&scratch));
    assert!(!Measuring::may_type_in(Path::new("/usr")));
    // Both start with the path of the temporary folder, and neither is in it.
    assert!(!Measuring::may_type_in(&scratch.join("..")));
    assert!(!Measuring::may_type_in(&scratch.join("no-such-repository")));
}
