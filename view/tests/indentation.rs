//! The indentation that the editor gives: how deep a new line begins, what a closing bracket does to its line, and
//! how wide one level is.
//!
//! A text in these tests has a `|` where the cursor is.

mod support;

use support::{A_PATH, Clipboard, Desk, head, run};

/// The built-in mapping, with the two keys that leave typing for the person who asked for this.
const KEYS: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

const RUST: &str = "src/a.rs";
const YAML: &str = "a.yaml";
const MARKDOWN: &str = "a.md";

/// A desk on `marked`, the text of `file`, with the cursor where that has its `|`.
fn desk_at(file: &str, marked: &str) -> Desk {
    let at = marked.find('|').expect("the text has no cursor");
    Desk::on_a_file(KEYS, file, &marked.replacen('|', "", 1)).at(at)
}

/// A desk where a person begins to type at the `|` of `marked`, also at a line's end, and has pressed `keys`.
fn typing(file: &str, marked: &str, keys: &str) -> Desk {
    let (before, behind) = marked.split_once('|').expect("the text has no cursor");
    let is_behind_the_last = behind.is_empty() || behind.starts_with(['\n', '\r']);
    let mut desk = if is_behind_the_last && !before.is_empty() && !before.ends_with('\n') {
        let last = before.chars().next_back().unwrap();
        let on_the_last = &before[..before.len() - last.len_utf8()];
        let mut desk = desk_at(file, &format!("{on_the_last}|{last}{behind}"));
        desk.press("a");
        desk
    } else {
        let mut desk = desk_at(file, marked);
        desk.press("i");
        desk
    };
    desk.press(keys);
    desk
}

/// The text of the first block, with a `|` where the cursor is.
fn marked(desk: &Desk) -> String {
    let mut text = desk.text();
    text.insert(head(&desk.view), '|');
    text
}

/// Each of `cases` is a text, the keys pressed while a person types there, and what they leave.
fn assert_leaves(file: &str, cases: &[(&str, &str, &str)]) {
    for (text, keys, left) in cases {
        let desk = typing(file, text, keys);
        assert_eq!(marked(&desk), *left, "{keys} in {text:?}");
    }
}

/// The same for keys pressed where nobody types.
fn assert_leaves_from_normal(file: &str, cases: &[(&str, &str, &str)]) {
    for (text, keys, left) in cases {
        let mut desk = desk_at(file, text);
        desk.press(keys);
        assert_eq!(marked(&desk), *left, "{keys} in {text:?}");
    }
}

// --- A new line ---

#[test]
fn a_line_below_an_opening_bracket_is_one_level_deeper() {
    assert_leaves(
        RUST,
        &[
            ("fn a() {|\n}\n", "enter", "fn a() {\n    |\n}\n"),
            ("    X => {|\nb\n", "enter", "    X => {\n        |\nb\n"),
            ("a {\n} else {|\n}\n", "enter", "a {\n} else {\n    |\n}\n"),
            // Two brackets are one level.
            ("foo(bar, {|\n", "enter", "foo(bar, {\n    |\n"),
            ("let a = [|\n", "enter", "let a = [\n    |\n"),
            // A comment and blanks behind the bracket do not count.
            ("a { // why|\n", "enter", "a { // why\n    |\n"),
            ("a {  |\n", "enter", "a {  \n    |\n"),
            // What is behind the cursor goes with it.
            ("foo(|a, b)\n", "enter", "foo(\n    |a, b)\n"),
            ("  a;|\n}\n", "enter", "  a;\n  |\n}\n"),
        ],
    );
}

#[test]
fn a_bracket_that_is_no_code_opens_nothing() {
    assert_leaves(
        RUST,
        &[
            ("a(\"{\"|\n", "enter", "a(\"{\"\n|\n"),
            ("a == \"\\\"{\"|\n", "enter", "a == \"\\\"{\"\n|\n"),
            ("a == '{'|\n", "enter", "a == '{'\n|\n"),
            ("a == '\\''; // {|\n", "enter", "a == '\\''; // {\n|\n"),
            ("// see (|\n", "enter", "// see (\n|\n"),
            ("/// see (|\n", "enter", "/// see (\n|\n"),
            // A quote between quotes begins no string, and nor does a lifetime.
            ("a('\"', {|\n", "enter", "a('\"', {\n    |\n"),
            (
                "fn a<'a>(b: &'a str) {|\n",
                "enter",
                "fn a<'a>(b: &'a str) {\n    |\n",
            ),
            // An address in a string has no comment.
            ("a(\"b://c\", {|\n", "enter", "a(\"b://c\", {\n    |\n"),
            // The cursor is in the string.
            ("a(\"{|}\")\n", "enter", "a(\"{\n|}\")\n"),
        ],
    );
}

#[test]
fn enter_between_two_brackets_gives_the_closing_one_a_line() {
    for (text, left) in [
        ("fn a() {|}\n", "fn a() {\n    |\n}\n"),
        ("fn a() { | }\n", "fn a() { \n    |\n}\n"),
        ("x\n  foo(bar, {|});\n", "x\n  foo(bar, {\n    |\n  });\n"),
        ("\ta(|)\n\tb\n", "\ta(\n\t\t|\n\t)\n\tb\n"),
        ("a[|]\r\n", "a[\r\n    |\r\n]\r\n"),
        // On the last line, with no line end.
        ("a {|}", "a {\n    |\n}"),
    ] {
        let mut desk = typing(RUST, text, "enter");
        assert_eq!(marked(&desk), left);

        desk.press("b escape u");
        assert_eq!(desk.text(), text.replacen('|', "", 1), "{left:?}");
    }
}

#[test]
fn a_closing_bracket_that_enter_moves_goes_below_what_opened_it() {
    assert_leaves(
        RUST,
        &[
            ("  foo(a, b|)\nc\n", "enter", "  foo(a, b\n  |)\nc\n"),
            ("a {\n    b(c);|}\n", "enter", "a {\n    b(c);\n|}\n"),
            // One that is opened above the block has one level less than the line above.
            ("a\n    b, |}\n", "enter", "a\n    b, \n|}\n"),
        ],
    );
}

/// The person did not ask for another indentation of what is there.
#[test]
fn enter_before_the_text_of_a_line_moves_it_down_as_it_is() {
    assert_leaves(
        RUST,
        &[
            ("a\n    |b\n", "enter", "a\n    \n    |b\n"),
            ("a\n  |  b\n", "enter", "a\n  \n    |b\n"),
            ("a\n|    b\n", "enter", "a\n\n    |b\n"),
            ("a {\n|}\n", "enter", "a {\n\n|}\n"),
        ],
    );
}

#[test]
fn o_and_its_counterpart_ask_the_same_rule() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("|a {\n}\n", "o", "a {\n    |\n}\n"),
            ("a {\n|}\n", "O", "a {\n    |\n}\n"),
            ("a {\n    b\n|}\n", "O", "a {\n    b\n    |\n}\n"),
            ("a {\n    b\n|}\n", "o", "a {\n    b\n}\n|\n"),
            // Nothing is above, and the nearest line below decides.
            ("\n\n  |a\nb\n", "O", "\n\n  |\n  a\nb\n"),
            ("|\n\n  a\nb\n", "o", "\n  |\n\n  a\nb\n"),
            // Nothing is there at all.
            ("|", "o", "\n|\n"),
            // An empty line between two methods.
            (
                "impl A {\n    fn a() {}\n|\n    fn b() {}\n}\n",
                "o",
                "impl A {\n    fn a() {}\n\n    |\n    fn b() {}\n}\n",
            ),
            (
                "impl A {\n    fn a() {}\n|\n    fn b() {}\n}\n",
                "c c",
                "impl A {\n    fn a() {}\n    |\n    fn b() {}\n}\n",
            ),
            // The last line, with no line end.
            ("|a {", "o", "a {\n    |\n"),
        ],
    );
}

#[test]
fn a_change_of_a_line_with_text_keeps_its_indentation() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("|fn a() {\n    b\n}\n", "c c", "|\n    b\n}\n"),
            ("a\n    |.b()\nc\n", "c c", "a\n    |\nc\n"),
            ("a {\n|\n    b\n}\n", "2 c c", "a {\n    |\n}\n"),
        ],
    );
}

#[test]
fn a_block_that_hides_an_indentation() {
    let method = "    fn a() {\n        b\n    }\n";
    let with_a_cursor = |at: &str| method.replacen(at, &format!("|{at}"), 1);
    assert_leaves_from_normal(
        RUST,
        &[
            (
                &with_a_cursor("fn"),
                "o",
                "    fn a() {\n        |\n        b\n    }\n",
            ),
            (
                &with_a_cursor("}"),
                "O",
                "    fn a() {\n        b\n        |\n    }\n",
            ),
            (
                &with_a_cursor("}"),
                "o x",
                "    fn a() {\n        b\n    }\n    x|\n",
            ),
        ],
    );
    assert_leaves(
        RUST,
        &[(
            "    fn a() {|}\n",
            "enter",
            "    fn a() {\n        |\n    }\n",
        )],
    );
}

// --- Other languages ---

#[test]
fn a_colon_opens_a_level_in_yaml_alone() {
    assert_leaves(
        YAML,
        &[
            ("a:|\n", "enter", "a:\n  |\n"),
            ("a: # why|\n", "enter", "a: # why\n  |\n"),
            ("a: b#c:|\n", "enter", "a: b#c:\n  |\n"),
            ("a: b|\n", "enter", "a: b\n|\n"),
            ("a:\n  - b|\n", "enter", "a:\n  - b\n  |\n"),
            // A key behind a dash begins a mapping, which goes on below that key.
            ("a:\n  - with:|\n", "enter", "a:\n  - with:\n      |\n"),
            ("a:\n  - name: a|\n", "enter", "a:\n  - name: a\n    |\n"),
            ("a:\n  - - b: c|\n", "enter", "a:\n  - - b: c\n      |\n"),
            ("a:\n  - \"b: c\"|\n", "enter", "a:\n  - \"b: c\"\n  |\n"),
            ("a:\n  - b://c|\n", "enter", "a:\n  - b://c\n  |\n"),
            ("a:\n    - b:|\n", "enter", "a:\n    - b:\n          |\n"),
        ],
    );
    assert_leaves(RUST, &[("a:|\n", "enter", "a:\n|\n")]);
}

#[test]
fn a_list_of_markdown_goes_on_at_its_depth() {
    assert_leaves(
        MARKDOWN,
        &[
            ("- a\n  - b|\n", "enter", "- a\n  - b\n  |\n"),
            // A `#` begins no comment there.
            ("# a {|\n", "enter", "# a {\n  |\n"),
        ],
    );
}

// --- How wide a level is ---

#[test]
fn a_level_is_what_the_block_shows() {
    for (file, text, level) in [
        (RUST, "a {|\n", "    "),
        (MARKDOWN, "a {|\n", "  "),
        (RUST, "a\n  b\nc {|\n", "  "),
        // The commonest step counts.
        (RUST, "a\n  b\nc\n  d\ne\n      f\ng {|\n", "  "),
        // Of two as common it is the usual one, or else the smaller. A line of blanks is none.
        (RUST, "a\n  b\nc\n    d\ne {|\n", "    "),
        (YAML, "a:\n    b:\n      c: d\ne:|\n", "  "),
        (RUST, "a\n        b\n           \n          c\nd {|\n", "  "),
        // Nobody indents by 1.
        (RUST, "/*\n * n\n */\na {|\n", "    "),
        (RUST, "/*\n * n\n */\na\n  b\nc {|\n", "  "),
        (RUST, "a\n\tb\nc {|\n", "\t"),
        // The first line that is indented says whether it is tabs.
        (RUST, "a\n\tb\n  c\nd {|\n", "\t"),
        (RUST, "a\n  b\n\tc\nd {|\n", "  "),
        // In YAML a step is counted from the key behind the dash.
        (YAML, "- a:\n    b: c\n- d:\n    e: f\ng:|\n", "  "),
    ] {
        let left = text.replacen('|', &format!("\n{level}|"), 1);
        assert_leaves(file, &[(text, "enter", &left)]);
    }
}

#[test]
fn what_a_person_types_does_not_change_the_level() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("a\n|b\nc\n", "> > > > > >", "a\n            |b\nc\n"),
            ("a\n|b\nc\n", "V > > < escape", "a\n    |b\nc\n"),
            (
                "|a\nb\n",
                "o tab tab x enter tab y escape",
                "a\n        x\n            |y\nb\n",
            ),
        ],
    );
}

#[test]
fn a_text_from_elsewhere_has_its_own_level() {
    let mut desk = Desk::on_a_file(KEYS, RUST, "fn a() {}\n");
    desk.core
        .agent_replaces(RUST, "fn a() {}", "fn a() {\n  b;\n}\n");
    desk.take_pushes_up_to(1);

    desk.press("> >");
    assert_eq!(desk.text(), "  fn a() {\n  b;\n}\n");
}

// --- A closing bracket that is typed ---

#[test]
fn a_closing_bracket_moves_its_line_below_what_opened_it() {
    assert_leaves(
        RUST,
        &[
            ("a {\n    b\n    |\n", "}", "a {\n    b\n}|\n"),
            ("a {\n  b(\n        |\n", ")", "a {\n  b(\n  )|\n"),
            // The pairs between do not count, and nor does a bracket in a string.
            (
                "a {\n    b {\n    }\n    |\n",
                "}",
                "a {\n    b {\n    }\n}|\n",
            ),
            ("a {\n    \"{\"\n    |\n", "}", "a {\n    \"{\"\n}|\n"),
            ("if a {\n} else {\n    |\n", "}", "if a {\n} else {\n}|\n"),
            // What opened it is not in the block.
            ("a\n    |\n", "}", "a\n    }|\n"),
            // Something is before it.
            ("a {\n    b |\n", "}", "a {\n    b }|\n"),
            // It is there for text behind the cursor too.
            ("a {\n    |b\n", "}", "a {\n}|b\n"),
            (
                "    a {\n        |\n    b\n",
                "}",
                "    a {\n    }|\n    b\n",
            ),
        ],
    );
}

#[test]
fn a_bracket_that_moved_its_line_is_part_of_one_undo() {
    let mut desk = typing(RUST, "a {|\n", "enter b enter } escape");
    assert_eq!(desk.text(), "a {\n    b\n}\n");

    desk.press("u");
    assert_eq!(desk.text(), "a {\n");
    desk.press("ctrl-r");
    assert_eq!(desk.text(), "a {\n    b\n}\n");
}

/// The lines of a pasted text keep their indentations to each other.
#[test]
fn a_bracket_moves_its_line_only_where_one_line_is_put_in() {
    for (held, left) in [
        ("        }", "a {\n    b\n}\n"),
        (
            "        }\n        z\n",
            "a {\n    b\n        }\n        z\n\n",
        ),
    ] {
        let mut desk = desk_at(RUST, "a {\n    b\n|\n");
        desk.clipboard = Clipboard::holding(held);
        desk.press("i cmd-v");
        assert_eq!(desk.text(), left, "{held:?}");
    }
}

// --- Leaving, and doing it again ---

#[test]
fn blanks_that_nobody_typed_go_again() {
    for (text, keys, left) in [
        ("fn a() {|}\n", "enter j k", "fn a() {\n\n}\n"),
        ("fn a() {|}\n", "enter escape", "fn a() {\n\n}\n"),
        ("fn a() {|}\n", "enter enter j k", "fn a() {\n\n\n}\n"),
        (
            "    fn a() {|\n    }\n",
            "enter j k",
            "    fn a() {\n\n    }\n",
        ),
        // The `j` is text here.
        ("fn a() {|}\n", "enter j j k", "fn a() {\n    j\n}\n"),
        ("fn a() {|}\n", "enter j x escape", "fn a() {\n    jx\n}\n"),
    ] {
        assert_eq!(typing(RUST, text, keys).text(), left, "{keys}");
    }
    for (keys, left) in [
        ("o j k", "  a {\n\n  }\n"),
        ("j O j k", "  a {\n\n  }\n"),
        ("j O escape", "  a {\n\n  }\n"),
    ] {
        let mut desk = desk_at(RUST, "  |a {\n  }\n");
        desk.press(keys);
        assert_eq!(desk.text(), left, "{keys}");
    }
}

#[test]
fn a_repeat_does_what_the_keys_would_do_there() {
    for (text, keys, left) in [
        (
            "|a {\n    b {\n    }\n}\n",
            "o x escape j .",
            "a {\n    x\n    b {\n        x\n    }\n}\n",
        ),
        (
            "|a()\n    b()\n",
            "$ i enter x escape j j $ .",
            "a(\n    x\n)\n    b(\n        x\n    )\n",
        ),
        (
            "a {\n    |x\n\n    b {\n        x\n",
            "a enter } escape G $ .",
            "a {\n    x\n}\n\n    b {\n        x\n    }\n",
        ),
        // What takes a typed bracket out again leaves its line where that has moved it.
        (
            "a {\n    |x\n\n    b {\n        x\n",
            "a enter } backspace y escape G $ .",
            "a {\n    x\ny\n\n    b {\n        x\n    y\n",
        ),
    ] {
        let mut desk = desk_at(RUST, text);
        desk.press(keys);
        assert_eq!(desk.text(), left, "{keys}");
    }
}

// --- `tab` and `backspace` ---

#[test]
fn tab_goes_to_the_next_stop() {
    assert_leaves(
        RUST,
        &[
            ("|a\n", "tab", "    |a\n"),
            ("|a\n", "tab tab", "        |a\n"),
            ("  |a\n    b\nc\n", "tab", "    |a\n    b\nc\n"),
            // Behind text it is still a stop.
            ("abcde|\n", "tab", "abcde   |\n"),
            ("abcd|\n", "tab", "abcd    |\n"),
            // The column is counted in characters.
            ("éb|\n", "tab", "éb  |\n"),
            ("a\n  b|\n", "tab", "a\n  b |\n"),
            ("a\n\tb\n|\n", "tab", "a\n\tb\n\t|\n"),
            ("a\n\tbc|\n", "tab", "a\n\tbc\t|\n"),
            // A block that hides its indentation counts from its left edge.
            ("  a\n  |b\n", "tab", "  a\n      |b\n"),
        ],
    );
}

#[test]
fn tab_takes_the_place_of_what_is_selected() {
    let mut desk = desk_at(RUST, "a|bcd\n");
    desk.press("v l");
    run(&mut desk.view, "indent");
    desk.let_the_reply_come();
    assert_eq!(desk.text(), "a   d\n");
}

#[test]
fn backspace_goes_back_to_the_stop_before() {
    assert_leaves(
        RUST,
        &[
            (
                "b\n        c\n        |a\n",
                "backspace",
                "b\n        c\n|a\n",
            ),
            ("b\n    c\n        |a\n", "backspace", "b\n    c\n    |a\n"),
            (
                "b\n    c\nd\n      |a\n",
                "backspace",
                "b\n    c\nd\n    |a\n",
            ),
            ("b\n    |a\n", "backspace", "b\n|a\n"),
            // At the left edge the line end goes.
            ("b\n    |a\n", "backspace backspace", "b|a\n"),
            // Blanks behind text go one by one.
            ("a    |\n", "backspace", "a   |\n"),
            // Those behind the cursor stay.
            ("b\n    |    a\n", "backspace", "b\n|    a\n"),
            // A tab is one step, and so are the blanks behind it.
            ("a\n\t\t|b\n", "backspace", "a\n\t|b\n"),
            ("a\n\t  |b\n", "backspace", "a\n\t|b\n"),
            ("a\n    \t|b\n", "backspace", "a\n    |b\n"),
        ],
    );
}

#[test]
fn a_tab_counts_as_typed() {
    for (keys, left) in [
        ("o tab j k", "a\n    \n"),
        ("o tab escape", "a\n    \n"),
        ("o tab x escape", "a\n    x\n"),
        ("o tab backspace escape", "a\n\n"),
    ] {
        let mut desk = desk_at(RUST, "|a\n");
        desk.press(keys);
        assert_eq!(desk.text(), left, "{keys}");
        desk.press("u");
        assert_eq!(desk.text(), "a\n", "{keys}");
    }
}

/// The blanks that the keys gave are not what is recorded.
#[test]
fn a_repeat_of_tab_and_backspace_goes_by_the_level_there() {
    let mut desk = desk_at(RUST, "|abc\n");
    desk.press("i tab x escape l .");
    assert_eq!(desk.text(), "    x   xabc\n");

    let mut desk = desk_at(RUST, "|a {\n    b {\n    }\n}\n");
    desk.press("o tab backspace backspace x escape j .");
    assert_eq!(desk.text(), "a {\nx\n    b {\n    x\n    }\n}\n");
}

// --- `>` and `<` ---

#[test]
fn an_operator_shifts_whole_lines_by_one_level() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("a|b\nc\n", "> >", "    |ab\nc\n"),
            ("|a\nb\nc\nd\n", "3 > >", "    |a\n    b\n    c\nd\n"),
            ("|a\nb\nc\n", "> j", "    |a\n    b\nc\n"),
            ("a\nb\n|c\n", "> k", "a\n    |b\n    c\n"),
            ("|a b\nc\n", "> w", "    |a b\nc\n"),
            (
                "a {\n    b\n    |c\n}\n",
                "> i {",
                "a {\n        |b\n        c\n}\n",
            ),
            (
                "    a\n        b\n      |c\n",
                "< <",
                "    a\n        b\n    |c\n",
            ),
            ("a\n    b\n    |c d\n", "< k", "a\n|b\nc d\n"),
            // No more goes than there is.
            ("a\n    b\nc\n  |d\n", "< <", "a\n    b\nc\n|d\n"),
            ("|a\n", "< <", "|a\n"),
            // Lines with nothing but blanks stay.
            ("|a\n\n  \nb\n", "4 > >", "    |a\n\n  \n    b\n"),
            ("a\n|\nb\n", "> >", "a\n|\nb\n"),
            // Lines of tabs, and lines of blanks.
            ("a\n\t|b\n", "> >", "a\n\t\t|b\n"),
            ("a\n\t\t|b\n", "< <", "a\n\t|b\n"),
            ("a\n  |b\n", "> >", "a\n    |b\n"),
            ("a\n\tb\n  |c\n", "< <", "a\n\tb\n|c\n"),
            // The last line, with no line end.
            ("a\n|b", "> >", "a\n    |b"),
            ("a\r\n|b\r\n", "> >", "a\r\n    |b\r\n"),
        ],
    );
}

#[test]
fn the_menu_has_a_way_to_shift_the_line() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("|a\nb\n", "space > >", "    |a\nb\n"),
            ("a\n    |b\n", "space < <", "a\n|b\n"),
            ("|a\nb\nc\n", "V j space > > escape", "    a\n    |b\nc\n"),
        ],
    );
}

/// Four blanks are hidden: they are not there to be taken, and the level is that of what is drawn.
#[test]
fn a_shift_stops_at_the_left_edge_of_the_block() {
    assert_leaves_from_normal(
        RUST,
        &[
            ("    |a\n      b\n", "< <", "    |a\n      b\n"),
            ("    a\n      |b\n", "< <", "    a\n    |b\n"),
            ("    a\n      |b\n", "< < <", "    a\n    |b\n"),
            ("    a\n      |b\n", "> >", "    a\n        |b\n"),
            ("    |a\n      b\n", "> j", "      |a\n        b\n"),
        ],
    );
}

#[test]
fn a_selection_stays_on_its_text_and_is_shifted_again() {
    for (text, keys, left) in [
        ("|a\nb\nc\n", "V j >", "    a\n    b\nc\n"),
        ("|a\nb\nc\n", "V j > >", "        a\n        b\nc\n"),
        ("|a\nb\nc\n", "V j 3 >", "            a\n            b\nc\n"),
        ("|a\nb\nc\n", "V j > > <", "    a\n    b\nc\n"),
        ("|a\nb\nc\n", "V j 2 > d", "c\n"),
        ("a\nb\n|c\n", "V k > d", "a\n"),
        // One of characters shifts its lines, and has the same characters after it.
        ("a |bcd\ne\n", "v l >", "    a bcd\ne\n"),
        ("a |bcd\ne\n", "v l > > d", "        a d\ne\n"),
        ("ab|c\ndef\n", "v j > d", "    ab\n"),
        ("ab\nde|f\n", "v k > d", "    ab\n"),
        // There is nothing to shift.
        ("|a\nb\nc\n", "V j < d", "c\n"),
        ("|\n\nc\n", "V j > d", "c\n"),
    ] {
        let mut desk = desk_at(RUST, text);
        desk.press(keys);
        assert_eq!(desk.text(), left, "{keys} in {text:?}");
    }
}

#[test]
fn a_shift_is_one_undo_and_copies_nothing() {
    let text = "|a\nb\nc\nd\n";
    for keys in ["3 > >", "V j 2 > escape", "> j"] {
        let mut desk = desk_at(RUST, text);
        desk.press("y y");
        desk.press(keys);
        assert_ne!(desk.text(), "a\nb\nc\nd\n", "{keys}");

        desk.press("u");
        assert_eq!(desk.text(), "a\nb\nc\nd\n", "{keys}");
        desk.press("P");
        assert_eq!(desk.text(), "a\na\nb\nc\nd\n", "{keys}");
    }
}

/// The level is that of the block the line is in then.
#[test]
fn a_repeat_shifts_as_the_keys_would_there() {
    for (text, keys, left) in [
        ("|a\nb\nc\n", "> > j .", "    a\n    b\nc\n"),
        (
            "|a\nb\nc\nd\n",
            "2 > > j j .",
            "    a\n    b\n    c\n    d\n",
        ),
        ("|a\nb\nc\nd\n", "> j j j .", "    a\n    b\n    c\n    d\n"),
        ("|a\nb\nc\n", "> > .", "        a\nb\nc\n"),
        ("a\n    b\n    |c\n", "< < k .", "a\nb\nc\n"),
        ("|a\nb\n", "space > > j .", "    a\n    b\n"),
    ] {
        let mut desk = desk_at(RUST, text);
        desk.press(keys);
        assert_eq!(desk.text(), left, "{keys}");
    }
}

/// Nothing is made of it but the notice, and at once.
#[test]
fn a_shift_by_more_than_a_request_can_have_is_given_up() {
    let mut desk = desk_at(RUST, "|a\nb\n");
    desk.press("V j 9 9 9 9 9 9 9 9 9 9 9 >");
    assert_eq!(desk.text(), "a\nb\n");
    assert_eq!(desk.view.status(), "the lines would be too long");
}

// --- Two blocks of one file ---

/// The line end between `a {` and `}` is taken out, and the file does not parse: the line is in two blocks then.
#[test]
fn a_line_that_goes_on_in_the_block_below() {
    let text = "impl X {\n    fn a() {}\n    fn b() {}\n}\n";
    for (keys, left) in [
        ("$ x A enter x", "    fn a() {\n        x\n    fn b() {}\n"),
        ("j O x", "    fn a() {}\n    x\n    fn b() {}\n"),
    ] {
        let mut desk = Desk::on_nodes_of(text, &["fn a() {}", "fn b() {}"]);
        desk.press(keys);
        run(&mut desk.view, "save");
        desk.let_the_reply_come();
        let blocks = desk.view.blocks().iter();
        let shown: String = blocks.map(|block| block.text.as_str()).collect();
        assert_eq!(shown, left, "{keys}");
    }
}

#[test]
fn a_shift_over_two_blocks_is_one_undo() {
    let text = "impl X {\n    fn a() {}\n    fn b() {}\n}\n";
    for (keys, a, b) in [
        ("> j", "        ", "        "),
        ("V j >", "        ", "        "),
        ("V j > >", "            ", "            "),
        ("V j > > <", "        ", "        "),
        // The hidden blanks stay.
        ("V j <", "    ", "    "),
    ] {
        let mut desk = Desk::on_nodes_of(text, &["fn a() {}", "fn b() {}"]);
        desk.press(keys);
        assert_eq!(
            saved(&mut desk),
            format!("impl X {{\n{a}fn a() {{}}\n{b}fn b() {{}}\n}}\n"),
            "{keys}"
        );
    }
    let mut desk = Desk::on_nodes_of(text, &["fn a() {}", "fn b() {}"]);
    let first = desk.view.selections()[0].head().block;
    desk.press("V j 2 > escape u");
    assert_eq!(desk.view.selections()[0].head().block, first);
    assert_eq!(saved(&mut desk), text);
}

/// The end of the line is in the block below, which does not say where the line begins.
#[test]
fn a_line_in_two_blocks_is_shifted_where_it_begins() {
    let text = "impl X {\n    fn a() {}\n    fn b() {}\n}\n";
    for (keys, left) in [
        ("0 > >", "impl X {\n        fn ) {}\n}\n"),
        ("j > >", "impl X {\n    fn ) {}\n}\n"),
        ("0 > j", "impl X {\n        fn ) {}\n}\n"),
    ] {
        let mut desk = Desk::on_nodes_of(text, &["fn a() {}", "fn b() {}"]);
        desk.press("w v j w d");
        desk.press(keys);
        assert_eq!(saved(&mut desk), left, "{keys}");
    }
}

/// The file once what is in the editor is saved.
fn saved(desk: &mut Desk) -> String {
    run(&mut desk.view, "save");
    desk.let_the_reply_come();
    desk.core.disk.read(A_PATH).unwrap()
}
