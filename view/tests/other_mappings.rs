//! Mappings that are not the built-in one: no parent, no mode. Each copies the word `self` of line
//! 36 of version A in its own editor's way, and the register is the same after each. One more
//! moves a bar for a cursor, which may stand after the last character.

mod support;

use sorcerer_ide_view::register::RegisterKind;
use sorcerer_ide_view::view::View;
use support::{
    Desk, VERSION_A, anchor_and_head, block, press, put_the_head_at, view_of_blocks_with_mapping,
    view_with_mapping,
};

/// The first byte of `self` on line 36 of version A.
const SELF: usize = 1028;

/// The first byte of `time` on the same line, its last word.
const TIME: usize = 1033;

const VERB_LAST: &str = r#"
name = "a selection first, then the verb"
[[layer]]
keys."w" = "select inside_word"
keys."y" = "copy"
"#;

const ONE_KEY: &str = r#"
name = "one key for it all"
[[layer]]
selection = "with_its_ends"
keys."ctrl-shift-c" = ["extend next_word_end", "copy", "collapse start"]
"#;

const BAR: &str = r#"
name = "a bar between two characters"
[[layer]]
cursor = "bar"
rests = "anywhere"
keys."h" = "move left"
keys."w" = "move next_word_start"
keys."shift-right" = "extend next_word_start"
"#;

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

#[test]
fn a_word_is_copied_the_same_in_every_editors_way() {
    for (mapping, keys) in [
        (BUILT_IN, "y e"),
        (VERB_LAST, "w y"),
        (ONE_KEY, "ctrl-shift-c"),
    ] {
        let view = after(mapping, keys);
        let register = view.register().unwrap();
        assert_eq!(register.text, "self", "{keys}");
        assert_eq!(register.kind, RegisterKind::Characters, "{keys}");
    }
}

#[test]
fn a_verb_that_comes_last_leaves_the_selection() {
    let view = after(VERB_LAST, "w y");
    assert_eq!(anchor_and_head(&view), (SELF, SELF + 4));
}

#[test]
fn one_key_may_leave_the_cursor_where_it_was() {
    let view = after(ONE_KEY, "ctrl-shift-c");
    assert_eq!(anchor_and_head(&view), (SELF, SELF));
}

/// With a bar for a cursor the head may stand after the last character, and a word motion gets
/// there however short the last word is.
#[test]
fn a_bar_goes_by_words_to_the_end_of_the_document() {
    let mut view = view_of_blocks_with_mapping(BAR, vec![block(1, "ab c\n")]);
    press(&mut view, "w");
    assert_eq!(anchor_and_head(&view), (3, 3));

    press(&mut view, "shift-right");
    assert_eq!(anchor_and_head(&view), (3, 4));
    press(&mut view, "h w");
    assert_eq!(anchor_and_head(&view), (4, 4));
}

/// A selection first, as one editor has it; a selection that is made longer, as another binds it; and an
/// operator that waits for its motion.
#[test]
fn delete_a_word_three_ways() {
    let select =
        "name = \"select\"\n[[layer]]\nkeys.\"d\" = [\"select inside_word\", \"delete\"]\n";
    let extend = "name = \"extend\"\n[[layer]]\nselection = \"with_its_ends\"\nkeys.\"d\" = [\"extend next_word_end\", \"delete\"]\n";
    for (mapping, keys) in [(select, "d"), (extend, "d"), (BUILT_IN, "d e")] {
        let mut desk = Desk::with_mapping(mapping, VERSION_A).at(TIME);

        desk.press(keys);

        let line_36 = desk.text().lines().nth(35).unwrap().to_string();
        assert_eq!(line_36, "        self.", "{mapping}");
        let register = desk.view.register().unwrap();
        assert_eq!(
            (register.text.as_str(), register.kind),
            ("time", RegisterKind::Characters),
            "{mapping}"
        );
    }
}

/// The view after `keys` are pressed at `SELF`.
fn after(mapping: &str, keys: &str) -> View {
    let mut view = view_with_mapping(mapping, 20);
    put_the_head_at(&mut view, SELF);
    press(&mut view, keys);
    view
}
