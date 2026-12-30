//! The prompt in which a person names a new file: the line it begins with, what the core is asked for it, and what is
//! said where the core refuses.

mod support;

use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Answer, Message, Reply, Request, WirePlace};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::view::View;
use std::collections::VecDeque;
use std::ops::Range;
use support::asked::{edits_in, edits_sent};
use support::by_hand::{answered, list_changed, refused, text_of_main};
use support::{
    A_PATH, Chance, Desk, SYSTEM_CLOCK, SYSTEM_CLOCK_PATH, block, document, document_at, head,
    press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";

const AT: &str = "pub fn at(time: SystemTime) -> Self {";
const FIXED_CLOCK: &str = "pub struct FixedClock {";

/// The folder of version A, which the line begins with.
const FOLDER: &str = "src/platform/adapters/";

const NO_NAME: &str = "type the name of the file";

const CORE_IS_GONE: &str = "the core is not answering; trying again";

fn line(view: &View) -> Option<String> {
    view.frame().prompt
}

/// What is said above the line.
fn said(view: &View) -> Option<String> {
    let choices = view.frame().choices.expect("the prompt is open");
    assert_eq!(choices.label, "new file: ");
    choices.rows.into_iter().next().map(|row| row.text)
}

fn assert_closed(view: &View) {
    assert_eq!(line(view), None);
    assert_eq!(view.frame().choices, None);
    assert_eq!(view.context("prompt"), Some("closed"));
}

/// The keys that type `text`: `a space b` for `a b`.
fn keys_of(text: &str) -> String {
    let keys = text.chars().map(|character| match character {
        ' ' => "space".to_string(),
        other => other.to_string(),
    });
    keys.collect::<Vec<_>>().join(" ")
}

/// Opens the prompt and types `text` behind the line that it begins with.
fn name_a_file(desk: &mut Desk, text: &str) {
    desk.press("space n");
    desk.press(&keys_of(text));
}

/// The file of each block, top first.
fn files(desk: &Desk) -> Vec<&str> {
    let blocks = desk.view.blocks().iter();
    blocks.map(|block| block.file.as_str()).collect()
}

fn block_of_the_head(view: &View) -> u64 {
    view.selections()[0].head().block
}

fn create(file: &str) -> Request {
    Request::CreateFile {
        file: file.to_string(),
        text: String::new(),
    }
}

/// The request to show the whole of `file` below block 1.
fn add_below_1(file: &str) -> Request {
    Request::AddBlock {
        document: "main".to_string(),
        file: file.to_string(),
        node: None,
        place: WirePlace::Below(1),
    }
}

/// Has the core answer what the view asks now, and gives the view that answer, with what was told before it.
fn have_one_answered(desk: &mut Desk) {
    let request = desk.view.next_request().expect("the view asks nothing now");
    desk.link.ask(&request).unwrap();
    loop {
        let message = desk.link.next_soon();
        let is_the_answer = matches!(message, Message::Reply(_));
        desk.view.take(Input::FromCore(message));
        if is_the_answer {
            return;
        }
    }
}

// --- The line --------------------------------------------------------------------------------------

#[test]
fn the_line_begins_with_the_folder_of_the_cursors_block() {
    for (file, folder) in [("src/a/b.rs", "src/a/"), ("Cargo.toml", "")] {
        let mut desk = Desk::on_a_file(BUILT_IN, file, "");
        desk.press("space n");
        assert_eq!(line(&desk.view).as_deref(), Some(folder));
        assert_eq!(said(&desk.view), None);
        assert_eq!(desk.view.context("list"), Some("closed"));
    }

    let mut empty = Desk::on_nodes(&[]);
    empty.press("space n");
    assert_eq!(line(&empty.view).as_deref(), Some(""));
}

#[test]
fn escape_makes_nothing() {
    let mut desk = Desk::on_nodes(&[AT]);

    name_a_file(&mut desk, "x.rs");
    desk.press("escape");

    assert_closed(&desk.view);
    assert_eq!(desk.link.requests_seen(), []);
}

/// The list of keys is not over the prompt, and is there again behind it.
#[test]
fn an_open_list_of_keys_makes_room() {
    let mut desk = Desk::on_nodes(&[AT]);

    desk.press("space ? space n");
    assert_eq!(desk.view.frame().keys, None);
    desk.press("escape");

    assert!(desk.view.frame().keys.is_some());
}

#[test]
fn an_operator_that_waits_is_given_up() {
    let mut desk = Desk::on_nodes(&[AT]);
    let text = desk.text();

    desk.press("d space n w x");

    assert_eq!(desk.view.context("waiting"), Some("nothing"));
    assert_eq!(line(&desk.view), Some(format!("{FOLDER}wx")));
    assert_eq!(desk.text(), text);
}

/// Asked for while a person types, on the blank line that `o` has begun. The blanks go out before the prompt opens.
#[test]
fn an_indent_that_nobody_typed_after_goes_out_first() {
    let own = "parent = \"vim\"\n[[layer]]\nwhen = \"mode == insert and prompt == closed\"\nkeys.\"ctrl-a\" = \"new_file\"\n";
    let mut desk = Desk::on_a_file(own, "a.rs", "fn a() {\n    one();\n}\n");

    desk.press("j o");
    assert_eq!(desk.text(), "fn a() {\n    one();\n    \n}\n");
    desk.press("ctrl-a x");

    assert_eq!(line(&desk.view).as_deref(), Some("x"));
    assert_eq!(desk.text(), "fn a() {\n    one();\n\n}\n");
}

// --- The file --------------------------------------------------------------------------------------

#[test]
fn a_new_file_is_made_below_the_cursors_block() {
    let mut desk = Desk::on_nodes(&[AT, FIXED_CLOCK]);
    let new = format!("{FOLDER}new.rs");

    name_a_file(&mut desk, "new.rs");
    desk.press("enter");

    assert_eq!(
        desk.link.requests_seen(),
        [create(&new), add_below_1(&new), text_of_main()]
    );
    assert_eq!(files(&desk), [A_PATH, &new, A_PATH]);
    let made = &desk.view.blocks()[1];
    assert_eq!((made.text.as_str(), made.unsaved), ("", true));
    assert_eq!(block_of_the_head(&desk.view), made.number);
    assert_eq!(desk.view.selections()[0].head().byte, 0);
    assert_eq!(desk.view.context("mode"), Some("normal"));
    assert_closed(&desk.view);
    assert_eq!(desk.core.disk.read(&new), None);
}

#[test]
fn in_an_empty_document_it_is_the_first_block() {
    let mut desk = Desk::on_nodes(&[]);

    name_a_file(&mut desk, "x.rs");
    desk.press("enter");

    assert!(matches!(
        &desk.link.requests_seen()[1],
        Request::AddBlock {
            place: WirePlace::Bottom,
            ..
        }
    ));
    assert_eq!(files(&desk), ["x.rs"]);
    assert_eq!(head(&desk.view), 0);
}

/// Whatever was selected is not any more, also where the prompt is closed again.
#[test]
fn a_visual_mode_is_left() {
    for mode in ["v", "V"] {
        let mut desk = Desk::on_nodes(&[AT]);
        desk.press(mode);
        desk.press("l");
        name_a_file(&mut desk, "x.rs");
        assert_eq!(said(&desk.view), None);
        desk.press("escape");
        assert_eq!(desk.view.context("mode"), Some("normal"));
        assert!(desk.view.selections()[0].is_empty());

        desk.press(mode);
        name_a_file(&mut desk, "x.rs");
        desk.press("enter i a");

        assert_eq!(desk.view.blocks()[1].text, "a");
    }
}

/// Nor does it stay where there was no text to select.
#[test]
fn a_visual_mode_is_left_in_an_empty_document_too() {
    for mode in ["v", "V"] {
        let mut desk = Desk::on_nodes(&[]);

        desk.press(mode);
        desk.press("space n");
        assert_eq!(said(&desk.view), None);
        desk.press("x . r s enter");

        assert_eq!(files(&desk), ["x.rs"]);
        assert_eq!(desk.view.context("mode"), Some("normal"));
        assert_eq!(desk.view.status(), "main  1 block");
    }
}

/// The list of what is to review keeps the mode, and what is selected behind it.
#[test]
fn a_visual_mode_is_left_out_of_the_panel_too() {
    for mode in ["v", "V"] {
        let mut desk = Desk::on_nodes(&[AT]);

        desk.press(mode);
        desk.press("l space r");
        desk.press("space n");
        assert_eq!(said(&desk.view), None);
        assert!(desk.view.selections()[0].is_empty());
        desk.press("x enter i a b");

        assert_eq!(desk.view.blocks()[1].text, "ab");
    }
}

#[test]
fn it_is_on_the_disk_after_a_save() {
    let mut desk = Desk::on_nodes(&[]);

    name_a_file(&mut desk, "new/x.rs");
    desk.press("enter i a escape");
    assert_eq!(desk.core.disk.read("new/x.rs"), None);
    desk.press("space w");

    assert_eq!(desk.core.disk.read("new/x.rs").as_deref(), Some("a"));
}

#[test]
fn taken_out_and_brought_back() {
    let mut desk = Desk::on_nodes(&[AT]);
    let new = format!("{FOLDER}x.rs");
    name_a_file(&mut desk, "x.rs");
    desk.press("enter");

    desk.press("space x");
    assert_eq!(files(&desk), [A_PATH]);
    desk.press("u");
    assert_eq!(files(&desk), [A_PATH, &new]);

    desk.press("space x space w");
    assert_eq!(desk.core.disk.read(&new).as_deref(), Some(""));
}

// --- A file that is there --------------------------------------------------------------------------

#[test]
fn a_file_that_is_there_is_opened() {
    let mut desk = Desk::on_nodes(&[AT]);

    name_a_file(&mut desk, "system_clock.rs");
    desk.press("enter");

    assert_eq!(files(&desk), [A_PATH, SYSTEM_CLOCK_PATH]);
    let opened = &desk.view.blocks()[1];
    assert_eq!(
        (opened.text.as_str(), opened.unsaved),
        (SYSTEM_CLOCK, false)
    );
    assert_eq!(block_of_the_head(&desk.view), opened.number);
    assert_closed(&desk.view);
}

#[test]
fn a_file_that_is_shown_is_gone_to() {
    let mut desk = Desk::on_version_a();
    name_a_file(&mut desk, "system_clock.rs");
    desk.press("enter");
    assert_eq!(block_of_the_head(&desk.view), desk.view.blocks()[1].number);

    name_a_file(&mut desk, "fixed_clock.rs");
    desk.press("enter");

    assert_eq!(files(&desk), [A_PATH, SYSTEM_CLOCK_PATH]);
    assert_eq!(block_of_the_head(&desk.view), desk.view.blocks()[0].number);
    assert_closed(&desk.view);
}

#[test]
fn a_file_that_somebody_makes_meanwhile_is_opened() {
    let mut desk = Desk::on_nodes(&[AT]);
    name_a_file(&mut desk, "made.rs");
    let made = "fn a() {}\n";
    desk.core
        .agent_makes_a_file(&format!("{FOLDER}made.rs"), made);

    desk.press("enter");

    assert_eq!(desk.view.blocks()[1].text, made);
}

// --- What is refused -------------------------------------------------------------------------------

#[test]
fn a_refused_path_is_said_and_the_line_stays() {
    for path in ["../x", "/x", "a//b", ".git/x", "src"] {
        let mut desk = Desk::on_nodes(&[]);
        let Reply::Refused(refusal) = answer(&desk.core.protocol, create(path)) else {
            panic!("{path} is not refused");
        };

        name_a_file(&mut desk, path);
        desk.press("enter");

        assert_eq!(said(&desk.view), Some(refusal.text), "{path}");
        assert_eq!(line(&desk.view).as_deref(), Some(path));
        assert_eq!(files(&desk), [""; 0]);
        desk.press("x");
        assert_eq!(said(&desk.view), None);
        assert_eq!(line(&desk.view), Some(format!("{path}x")));
    }
}

#[test]
fn a_line_with_no_name_sends_nothing() {
    for typed in ["", "src/", "   ", "src/  "] {
        let mut desk = Desk::on_nodes(&[]);
        desk.press("space n");
        if !typed.is_empty() {
            desk.press(&keys_of(typed));
        }

        desk.press("enter");

        assert_eq!(desk.link.requests_seen(), [], "{typed:?}");
        assert_eq!(said(&desk.view).as_deref(), Some(NO_NAME));
        assert_eq!(line(&desk.view).as_deref(), Some(typed));
    }
}

#[test]
fn blanks_are_cut_off_at_the_ends_only() {
    let mut desk = Desk::on_nodes(&[]);

    name_a_file(&mut desk, " my notes.md ");
    desk.press("enter");

    assert_eq!(files(&desk), ["my notes.md"]);
}

// --- Keys typed ahead of the core's answers --------------------------------------------------------

#[test]
fn keys_behind_go_into_the_new_file() {
    let mut desk = Desk::on_nodes(&[AT]);
    let text = desk.text();

    desk.press_with_the_reply_held("space n x enter i x");
    desk.let_the_reply_come();

    assert_eq!(desk.text(), text);
    assert_eq!(desk.view.blocks()[1].text, "x");
}

/// The `i x` was for the file, which did not come. Neither letter is in the line or in the code.
#[test]
fn keys_behind_a_refusal_are_let_go() {
    let the_making: fn(&mut Desk) = |_| ();
    let the_adding: fn(&mut Desk) = have_one_answered;
    for come_to in [the_making, the_adding] {
        let mut desk = Desk::on_nodes(&[AT]);
        let text = desk.text();
        press(&mut desk.view, "space n x enter i x");
        come_to(&mut desk);

        desk.refuse_what_is_asked("no_such_block", "no.");
        desk.let_the_reply_come();

        assert_eq!(said(&desk.view).as_deref(), Some("no."));
        assert_eq!(line(&desk.view), Some(format!("{FOLDER}x")));
        assert_eq!((edits_sent(&desk), desk.text()), (vec![], text));
    }
}

/// The `enter` is behind an edit that the core has in hand, and `i x` behind the `enter`.
#[test]
fn keys_behind_a_line_with_no_name_are_let_go() {
    let mut desk = Desk::on_nodes(&[AT]);

    desk.press_with_the_reply_held("i a escape space n enter i x");
    desk.let_the_reply_come();

    assert_eq!(said(&desk.view).as_deref(), Some(NO_NAME));
    assert_eq!(line(&desk.view).as_deref(), Some(FOLDER));
    assert_eq!(edits_sent(&desk).len(), 1);
}

/// Nothing remembers that the file was made: the core says that it is there, and it is shown.
#[test]
fn enter_again_after_a_refused_add_shows_the_file() {
    let mut desk = Desk::on_nodes(&[AT]);
    let new = format!("{FOLDER}x");
    press(&mut desk.view, "space n x enter");
    have_one_answered(&mut desk);
    let refused = desk.refuse_what_is_asked("no_such_block", "no.");
    assert_eq!(refused, add_below_1(&new));
    desk.let_the_reply_come();
    desk.link.forget_the_requests_seen();

    desk.press("enter");

    assert_eq!(
        desk.link.requests_seen(),
        [create(&new), add_below_1(&new), text_of_main()]
    );
    assert_eq!(files(&desk), [A_PATH, &new]);
    assert_closed(&desk.view);
}

/// Another window takes out the block that the cursor was in when the prompt opened.
#[test]
fn it_goes_below_the_block_that_the_cursor_is_in_by_then() {
    let mut desk = Desk::on_nodes(&[AT, FIXED_CLOCK]);
    name_a_file(&mut desk, "x.rs");
    desk.core.remove_elsewhere(desk.view.blocks()[0].number);

    desk.press("enter");

    assert_eq!(files(&desk), [A_PATH, &format!("{FOLDER}x.rs")]);
    assert_eq!(block_of_the_head(&desk.view), desk.view.blocks()[1].number);
}

#[test]
fn the_link_closes_while_a_person_types() {
    let mut desk = Desk::on_nodes(&[AT]);
    let text = desk.text();
    name_a_file(&mut desk, "a");

    desk.lose_the_connection();
    assert_eq!(said(&desk.view).as_deref(), Some(CORE_IS_GONE));
    press(&mut desk.view, "x enter");
    assert_eq!(line(&desk.view), Some(format!("{FOLDER}ax")));
    desk.connect_again();
    assert_eq!(said(&desk.view), None);
    desk.press("d d");

    let new = format!("{FOLDER}axdd");
    assert_eq!(line(&desk.view).as_ref(), Some(&new));
    assert_eq!((edits_sent(&desk), desk.text()), (vec![], text));
    desk.press("enter");
    assert_eq!(files(&desk), [A_PATH, &new]);
}

/// Nothing is asked again by itself, and the `i x` was for the file. The line is there, and `enter` does it all, whether
/// the file was made or not.
#[test]
fn the_link_closes_behind_enter() {
    let the_making: fn(&mut Desk) = |_| ();
    let the_adding: fn(&mut Desk) = have_one_answered;
    for come_to in [the_making, the_adding] {
        let mut desk = Desk::on_nodes(&[AT]);
        let text = desk.text();
        let new = format!("{FOLDER}x");
        press(&mut desk.view, "space n x enter i x");
        come_to(&mut desk);
        desk.view.next_request().unwrap();

        desk.lose_the_connection();
        desk.link.forget_the_requests_seen();
        desk.connect_again();
        assert_eq!(line(&desk.view).as_ref(), Some(&new));
        desk.press("i q");

        assert_eq!(line(&desk.view), Some(format!("{new}iq")));
        assert_eq!((edits_sent(&desk), desk.text()), (vec![], text));
        desk.press("backspace backspace enter");
        assert_eq!(files(&desk), [A_PATH, &new]);
        assert_closed(&desk.view);
    }
}

/// A key typed ahead opens the prompt also where the block that it was pressed in is gone: else the letters of the path
/// would be commands in the code.
#[test]
fn it_opens_behind_a_block_that_is_gone() {
    let mut desk = Desk::on_nodes(&[AT, FIXED_CLOCK]);
    let text = desk.view.blocks()[1].text.clone();
    press(&mut desk.view, "i a");
    let first = desk.view.blocks()[0].number;
    let edit = desk.view.next_request().unwrap();
    press(&mut desk.view, "escape space n x d d");
    desk.core.remove_elsewhere(first);
    desk.link.ask(&edit).unwrap();

    desk.let_the_reply_come();

    assert!(line(&desk.view).is_some_and(|line| line.ends_with("xdd")));
    assert_eq!(desk.view.blocks()[0].text, text);
}

// --- Keys at random moments ------------------------------------------------------------------------

const SEEDS: Range<u64> = 0..400;

/// More `enter`s than in life, and an `escape` now and then. After a `/` the line names no file. `i`, `x` and `d` would
/// change the code.
const KEYS: [&str; 11] = [
    "enter",
    "enter",
    "enter",
    "/",
    "backspace",
    "i",
    "x",
    "d",
    "d",
    "j",
    "escape",
];

/// Refusals come at any moment, and the link closes and opens at any. Until the block has come, or an `escape` was
/// handled, the prompt is open with every letter that was typed for it: so none was a command. What is typed behind the
/// `enter` goes into the new file and never into the code.
#[test]
fn no_key_that_was_typed_for_the_file_reaches_the_code() {
    for seed in SEEDS {
        let mut naming = NamingAFile::of(seed);
        while naming.is_open && naming.log.len() < 80 {
            naming.goes_on();
        }
    }
}

/// How the link is, as far as it matters to a key that is pressed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkIs {
    Open,
    Closed,
    /// There is another one, whose document has not come. Every key waits.
    Opening,
}

/// A person who names a file, a core that answers when chance says so, and what the view has to make of it.
struct NamingAFile {
    view: View,
    chance: Chance,
    /// What the core has not answered yet.
    asked: Option<Request>,
    /// The line, with every letter that was typed for it and not let go.
    line: String,
    /// The keys that are not handled yet.
    waiting: VecDeque<&'static str>,
    /// The file that an `enter` has asked for.
    making: Option<String>,
    is_open: bool,
    link: LinkIs,
    log: Vec<String>,
}

impl NamingAFile {
    fn of(seed: u64) -> NamingAFile {
        let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, "one\n")]);
        press(&mut view, "space n");
        NamingAFile {
            view,
            chance: Chance(seed),
            asked: None,
            line: "src/".to_string(),
            waiting: VecDeque::new(),
            making: None,
            is_open: true,
            link: LinkIs::Open,
            log: vec![format!("seed {seed}")],
        }
    }

    /// One key, one answer, or a link that closes or opens. Then the view is as it has to be.
    fn goes_on(&mut self) {
        match self.chance.below(8) {
            0..5 => self.a_key_is_pressed(),
            5..7 => self.the_core_answers(),
            _ => self.the_link_changes(),
        }
        if self.is_open {
            self.asked = self.asked.take().or_else(|| self.view.next_request());
            self.assert_the_line_has_every_key();
        }
    }

    fn a_key_is_pressed(&mut self) {
        let key = KEYS[self.chance.below(KEYS.len())];
        self.log.push(key.to_string());
        self.waiting.push_back(key);
        press(&mut self.view, key);
        self.handle_the_keys();
    }

    /// It closes, and all that was awaited or waited is given up. Or there is another one.
    fn the_link_changes(&mut self) {
        if self.link == LinkIs::Closed {
            self.log.push("link opens".to_string());
            self.view.take(Input::LinkOpened);
            self.link = LinkIs::Opening;
        } else {
            self.log.push("link closes".to_string());
            self.view.take(Input::LinkClosed);
            self.link = LinkIs::Closed;
            self.asked = None;
            self.making = None;
            self.waiting.clear();
        }
    }

    fn the_core_answers(&mut self) {
        if self.link == LinkIs::Opening {
            self.log.push("document".to_string());
            self.view.take(document(vec![block(1, "one\n")]));
            self.link = LinkIs::Open;
            return self.handle_the_keys();
        }
        let is_refused = self.chance.is_one_in(3);
        match self.asked.take() {
            None => {}
            Some(Request::CreateFile { .. } | Request::AddBlock { .. }) if is_refused => {
                self.log.push("refused".to_string());
                self.view.take(refused("no_such_block"));
                self.making = None;
                self.waiting.clear();
            }
            Some(Request::CreateFile { .. }) => {
                self.log.push("is there".to_string());
                self.view.take(refused("already_there"));
            }
            Some(Request::AddBlock { .. }) => self.the_block_comes(),
            Some(_) => self.view.take(answered(Answer::Looking)),
        }
    }

    /// The prompt closes, and the keys that wait go into the new file.
    fn the_block_comes(&mut self) {
        self.log.push("added".to_string());
        let (one, two) = (block(1, "one\n"), block(2, ""));
        self.view.take(list_changed(1, &[1, 2], vec![two.clone()]));
        self.view.take(answered(Answer::BlockAdded {
            block: two.clone(),
            at: 0,
            was_there: false,
        }));
        assert_eq!(self.view.next_request(), Some(text_of_main()));
        self.view.take(document_at(1, vec![one, two]));
        self.is_open = false;
        let edits = self.view.next_request().and_then(edits_in);
        let edits = edits.unwrap_or_default();
        assert!(edits.iter().all(|edit| edit.block == 2), "{:?}", self.log);
    }

    /// Goes through the keys that need not wait any more. Every key waits for the block.
    fn handle_the_keys(&mut self) {
        while self.is_open && self.making.is_none() && self.link != LinkIs::Opening {
            let Some(key) = self.waiting.pop_front() else {
                return;
            };
            match key {
                // With no core nothing is asked, and nothing is let go.
                "enter" if self.link == LinkIs::Closed => {}
                "enter" if self.line.is_empty() || self.line.ends_with('/') => {
                    self.waiting.clear();
                }
                "enter" => self.making = Some(self.line.clone()),
                "backspace" => self.is_open = self.line.pop().is_some(),
                "escape" => self.is_open = false,
                letter => self.line.push_str(letter),
            }
        }
        // What waited behind an `escape` is run by then, and a `/` opens another prompt.
        if !self.is_open && self.waiting.is_empty() {
            assert_closed(&self.view);
        }
    }

    fn assert_the_line_has_every_key(&self) {
        let log = &self.log;
        assert_eq!(line(&self.view).as_ref(), Some(&self.line), "{log:?}");
        let is_for_the_file = match (&self.asked, &self.making) {
            (None, None) | (Some(Request::LookAtTheDisk), _) => true,
            (Some(asked), Some(file)) => *asked == create(file) || *asked == add_below_1(file),
            _ => false,
        };
        assert!(is_for_the_file, "{:?} after {log:?}", self.asked);
    }
}
