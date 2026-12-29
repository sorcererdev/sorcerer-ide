//! Edits of characters from one block into the next: how the two lines meet. Where the blocks are neighbors in
//! their file they are one text. Where more of the file is between them, the lines do not meet.

mod support;

use support::{A_PATH, Desk, run};

/// The functions `a` and `b`, a block each, which both hide four blanks.
const NEIGHBORS: &str = "\
impl X {
    fn a() {
        1;
    }
    fn b() {
        2;
    }
}
";

/// The same with a function between them that no block shows.
const APART: &str = "\
impl X {
    fn a() {
        1;
    }
    fn m() {}
    fn b() {
        2;
    }
}
";

/// The file once `keys` are pressed with the cursor on the `f` of `fn a`, and the desk.
fn file_after(text: &str, keys: &str) -> (String, Desk) {
    let mut desk = Desk::on_nodes_of(text, &["fn a() {", "fn b() {"]);
    desk.press(keys);
    (saved(&mut desk), desk)
}

fn saved(desk: &mut Desk) -> String {
    run(&mut desk.view, "save");
    desk.let_the_reply_come();
    desk.core.disk.read(A_PATH).unwrap()
}

/// `text` with `lines` in place of what is from `fn a` to the first line of `fn b`.
fn with_lines(text: &str, lines: &str) -> String {
    let (above, _) = text.split_once("    fn a").unwrap();
    let (_, below) = text.split_once("    fn b() {\n").unwrap();
    format!("{above}{lines}{below}")
}

/// From the `a` up to the `(` behind the `b`, and from the `fn` of `a` up to that of `b`.
const FROM_THE_NAME: &str = "w v j j j w";
const FROM_THE_EDGE: &str = "v j j j w h";

#[test]
fn the_lines_of_neighbors_are_joined_as_they_are_drawn() {
    for (keys, lines) in [
        (format!("{FROM_THE_NAME} d"), "    fn ) {\n"),
        (format!("{FROM_THE_NAME} c escape"), "    fn ) {\n"),
        (format!("{FROM_THE_NAME} c Z escape"), "    fn Z) {\n"),
        (
            format!("w y i w {} p", &FROM_THE_NAME[2..]),
            "    fn a) {\n",
        ),
        (format!("{FROM_THE_EDGE} d"), "    b() {\n"),
        (format!("{FROM_THE_EDGE} c Z escape"), "    Zb() {\n"),
        (
            format!("{FROM_THE_EDGE} c enter Z escape"),
            "\n    Zb() {\n",
        ),
        (format!("y w {FROM_THE_EDGE} p"), "    fn b() {\n"),
    ] {
        let (file, mut desk) = file_after(NEIGHBORS, &keys);
        assert_eq!(file, with_lines(NEIGHBORS, lines), "{keys}");

        desk.press("u");
        assert_eq!(saved(&mut desk), NEIGHBORS, "{keys} u");
        desk.press("ctrl-r");
        assert_eq!(saved(&mut desk), file, "{keys} u ctrl-r");
    }
}

/// The line that is left of `fn a` ends where it did, and `fn m` stays as it is.
#[test]
fn lines_with_more_of_the_file_between_them_do_not_meet() {
    for (keys, lines) in [
        (
            format!("{FROM_THE_NAME} d"),
            "    fn \n    fn m() {}\n    ) {\n",
        ),
        (
            format!("{FROM_THE_NAME} c Z escape"),
            "    fn Z\n    fn m() {}\n    ) {\n",
        ),
        (
            format!("w y i w {} p", &FROM_THE_NAME[2..]),
            "    fn a\n    fn m() {}\n    ) {\n",
        ),
        (format!("{FROM_THE_EDGE} d"), "    fn m() {}\n    b() {\n"),
        (
            format!("{FROM_THE_EDGE} c Z escape"),
            "    Z\n    fn m() {}\n    b() {\n",
        ),
    ] {
        let (file, mut desk) = file_after(APART, &keys);
        assert_eq!(file, with_lines(APART, lines), "{keys}");

        desk.press("u");
        assert_eq!(saved(&mut desk), APART, "{keys} u");
    }
}

#[test]
fn typing_over_a_selection_joins_them_too() {
    for (text, lines) in [
        (NEIGHBORS, "    fn Z) {\n"),
        (APART, "    fn Z\n    fn m() {}\n    ) {\n"),
    ] {
        let (_, mut desk) = file_after(text, FROM_THE_NAME);
        run(&mut desk.view, "insert_text Z");
        desk.let_the_reply_come();
        assert_eq!(saved(&mut desk), with_lines(text, lines));
    }
}

/// `c` is in all three, so nothing of the one between is left, not its line end either.
#[test]
fn a_block_between_two_others_goes_whole() {
    let three = NEIGHBORS.replace("    fn b", "    fn c() {}\n    fn b");
    let mut desk = Desk::on_nodes_of(&three, &["fn a() {", "fn c() {}", "fn b() {"]);
    desk.press("w v j j j j w c Z escape");
    assert_eq!(saved(&mut desk), with_lines(&three, "    fn Z) {\n"));
}
