//! The short form of a node id in `workspace`: `106@5613ed51.76887934`, read in one place for
//! the command line and the tool server.

use sorcerer_ide::kernel::hex_start::HexStartError;
use sorcerer_ide::workspace::ShortForm;

#[test]
fn a_short_form_gives_its_three_parts() {
    let form = ShortForm::parse("106@5613ed51.76887934").unwrap();

    assert_eq!(form.position, 106);
    assert_eq!(form.version, "5613ed51");
    assert_eq!(form.hash, "76887934");
}

#[test]
fn text_of_another_shape_gives_none() {
    for text in [
        "106-5613",
        "x@5613ed51.76887934",
        "106@5613ed51",
        "106@.76887934",
        "106@5613ed51.",
        "",
    ] {
        assert_eq!(ShortForm::parse(text), None, "{text:?}");
    }
}

#[test]
fn the_digits_are_judged_only_when_the_node_is_held() {
    let form = ShortForm::parse("106@5613.76887934").unwrap();

    assert_eq!(form.held(), Err(HexStartError::TooShort { digits: 4 }));
}

#[test]
fn good_digits_are_held() {
    let held = ShortForm::parse("106@5613ED51.76887934")
        .unwrap()
        .held()
        .unwrap();

    assert_eq!(held.position, 106);
    assert_eq!(held.version.as_str(), "5613ed51");
    assert_eq!(held.hash.as_str(), "76887934");
}
