//! Mappings that are not the built-in one: no parent, no mode. Each copies the word `self` of line
//! 36 of version A in its own editor's way, and the register is the same after each.

mod support;

use sorcerer_ide_view::register::RegisterKind;
use sorcerer_ide_view::view::View;
use support::{anchor_and_head, press, put_the_head_at, view_with_mapping};

/// The first byte of `self` on line 36 of version A.
const SELF: usize = 1028;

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

/// The view after `keys` are pressed at `SELF`.
fn after(mapping: &str, keys: &str) -> View {
    let mut view = view_with_mapping(mapping, 20);
    put_the_head_at(&mut view, SELF);
    press(&mut view, keys);
    view
}
