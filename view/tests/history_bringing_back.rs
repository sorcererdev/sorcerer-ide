//! `enter` on a version of a definition: its text comes back into the code. What the core does for that is in the core's own
//! tests. Here it is what the keys do before, while and after it is done.

mod support;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Reply, Request, WireBlock, WireBlockChange, WireHistory, WireTextNow,
    WireVersion,
};
use sorcerer_ide_view::frame::Frame;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;
use support::by_hand::{
    answered, block_after, change, list_changed_by, lost, pushed, refused,
    refused_by_an_older_core, replacing, text_of_main,
};
use support::versions::{SEEN, has_the_panel, history_of, panel, says, version};
use support::{
    A_PATH, Chance, Desk, VERSION_A, block, document, press, view_of_blocks_with_mapping,
};

const BUILT_IN: &str = "name = \"test\"\nparent = \"vim\"\n";
const ONE: &str = "fn one() {\n    1;\n}\n";
/// Where the `1` of [`ONE`] is.
const THE_ONE: (usize, usize) = (15, 16);
const IS_THERE_ALREADY: &str = "this text is in the code already";

/// A view of [`ONE`] with the cursor on its second line, and the panel open on so many versions.
fn view_with_versions(count: usize) -> View {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "j space h");
    view.next_request().unwrap();
    view.take(says(history_of((1..=count).map(version).collect())));
    view
}

/// The core has made `changes` to bring a version back, whose first line is `line`.
fn came_back(line: usize, changes: Vec<WireBlockChange>) -> Input {
    let group = (!changes.is_empty()).then_some(7);
    answered(Answer::BroughtBack {
        file: "src/a.rs".to_string(),
        line,
        group,
        changes,
    })
}

/// `1` is `10` again.
fn ten() -> WireBlockChange {
    replacing(1, THE_ONE, "10")
}

fn text(view: &View) -> &str {
    &view.blocks()[0].text
}

fn head(view: &View) -> usize {
    view.selections()[0].head().byte
}

/// Whether the panel is open and its title says `why`.
fn says_why(view: &View, why: &str) -> bool {
    has_the_panel(view) && panel(view).title == format!("history: {why}")
}

// --- The whole way ---

/// A desk on version A with one version in the history, and line 30 begun to be changed since, which is not saved.
fn desk_with_a_change() -> Desk {
    let mut desk = Desk::on_version_a();
    desk.core.has_the_held_files_kept();
    desk.press("3 0 G x");
    assert_ne!(desk.text(), VERSION_A);
    desk
}

#[test]
fn enter_brings_it_back_and_u_takes_that_back_and_ctrl_r_makes_it_again() {
    let mut desk = desk_with_a_change();
    let changed = desk.text();

    desk.press("space h");
    assert_eq!(
        panel(&desk.view).rows.len(),
        2,
        "what is there now is above"
    );
    desk.press("enter");

    assert_eq!(desk.view.context("panel"), Some("closed"));
    assert_eq!(desk.text(), VERSION_A);
    assert_eq!(
        desk.core.disk.read(A_PATH).as_deref(),
        Some(VERSION_A),
        "nobody has saved anything"
    );
    assert!(VERSION_A[head(&desk.view)..].starts_with("/// A clock that always says"));

    desk.press("u");
    assert_eq!(desk.text(), changed);
    desk.press("ctrl-r");
    assert_eq!(desk.text(), VERSION_A);
}

/// Bringing back is a change of its own: what is typed before and behind it is not taken back with it.
#[test]
fn u_takes_back_what_came_and_no_more() {
    let mut desk = desk_with_a_change();
    let changed = desk.text();
    desk.press("space h enter x");
    assert_ne!(desk.text(), VERSION_A);

    desk.press("u");
    assert_eq!(desk.text(), VERSION_A);
    desk.press("u");
    assert_eq!(desk.text(), changed);
}

/// All of it is pressed at once, and only then the core answers for the first time.
#[test]
fn pressed_at_once_it_does_what_it_does_pressed_slowly() {
    let (mut slowly, mut at_once) = (desk_with_a_change(), desk_with_a_change());
    slowly.press("space h enter x j x");
    press(&mut at_once.view, "space h enter x j x");
    at_once.let_the_reply_come();

    assert_eq!(at_once.text(), slowly.text());
    assert_eq!(head(&at_once.view), head(&slowly.view));
}

// --- What is asked ---

#[test]
fn it_asks_for_the_version_at_the_cursor_as_the_code_was_read() {
    let mut view = view_with_versions(3);
    press(&mut view, "j enter");

    let wanted = Request::BringBack {
        document: "main".to_string(),
        block: 1,
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        byte: 11,
        seen: SEEN.to_string(),
        id: "v2".to_string(),
    };
    assert_eq!(view.next_request(), Some(wanted));
    assert!(has_the_panel(&view), "until the core has done it");
}

#[test]
fn the_cursor_goes_to_the_first_line_of_what_came() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter");
    view.next_request().unwrap();
    view.take(came_back(1, vec![ten()]));

    assert!(!has_the_panel(&view));
    assert_eq!(text(&view), "fn one() {\n    10;\n}\n");
    assert_eq!(head(&view), 0);
    assert!(view.settled());
}

/// The text of now is in no version, so the newest version is another text.
#[test]
fn the_newest_version_comes_back_where_the_text_of_now_is_in_none() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "space h");
    view.next_request().unwrap();
    let now = Some(WireTextNow {
        unsaved: true,
        changed: Some((1, 1)),
    });
    view.take(says(WireHistory {
        now,
        ..history_of(vec![version(1)])
    }));
    press(&mut view, "enter");
    let asked = view.next_request();
    assert!(
        matches!(asked, Some(Request::BringBack { .. })),
        "{asked:?}"
    );
}

#[test]
fn on_what_is_there_now_it_only_closes_the_panel_and_says_so() {
    let mut view = view_with_versions(2);
    press(&mut view, "enter");
    assert!(!has_the_panel(&view));
    assert_eq!(view.next_request(), None);
    assert_eq!(head(&view), 11);
    assert_eq!(view.frame().status, IS_THERE_ALREADY);
    press(&mut view, "j");
    assert_eq!(head(&view), 18, "the keys are the code's again");
}

/// The rest of the row of actions runs as after a version that came back, so an `x` behind it takes one character out and
/// not what was selected.
#[test]
fn on_what_is_there_now_it_leaves_a_visual_mode_too() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "j v l l space h");
    view.next_request().unwrap();
    view.take(says(history_of(vec![version(1), version(2)])));
    press(&mut view, "enter");

    assert_eq!(view.context("mode"), Some("normal"));
    assert!(view.selections().iter().all(|one| one.is_empty()));
}

/// An agent changed the block since the list was read, so its first row may not be what is there now. The core says it.
#[test]
fn the_first_row_is_for_the_core_to_judge_once_the_block_has_changed() {
    let mut view = view_with_versions(2);
    view.take(pushed(change(1, 0, "// ")));
    press(&mut view, "enter");
    let asked = view.next_request();
    assert!(
        matches!(asked, Some(Request::BringBack { .. })),
        "{asked:?}"
    );

    view.take(came_back(1, Vec::new()));
    assert!(!has_the_panel(&view));
    assert_eq!(head(&view), 14, "nothing came, so the cursor stays");
    assert_eq!(view.frame().status, IS_THERE_ALREADY);
}

#[test]
fn with_no_version_it_does_nothing_and_no_key_behind_it_goes_to_the_code() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "space h enter q x");
    view.next_request().unwrap();
    view.take(says(WireHistory {
        why: Some("Git ignores the file, so nothing of it is kept".to_string()),
        ..history_of(Vec::new())
    }));
    assert!(has_the_panel(&view));
    assert_eq!(view.next_request(), None);
}

/// In a visual mode `u` is no undo. The mode is left, so the one `u` that takes it back does.
#[test]
fn it_leaves_a_visual_mode() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "j v l space h");
    view.next_request().unwrap();
    view.take(says(history_of(vec![version(1), version(2)])));
    press(&mut view, "j enter");
    view.next_request().unwrap();
    view.take(came_back(1, vec![ten()]));

    assert_eq!(view.context("mode"), Some("normal"));
    assert!(view.selections().iter().all(|one| one.is_empty()));
    press(&mut view, "u");
    assert!(matches!(view.next_request(), Some(Request::Undo { .. })));
}

// --- What is pressed meanwhile ---

#[test]
fn keys_behind_it_go_into_what_came_back() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter x");
    view.next_request().unwrap();
    assert_eq!(view.next_request(), None);
    view.take(came_back(1, vec![ten()]));

    let Some(Request::TypeInBlocks { edits, group, .. }) = view.next_request() else {
        panic!("the `x` is for the code");
    };
    assert_eq!((edits[0].range, group), ((0, 1), None));
}

/// The rows had not come when it was pressed. It waits for them, and for the `j` before it.
#[test]
fn it_waits_for_the_rows() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "space h j enter x");
    view.next_request().unwrap();
    assert_eq!(view.next_request(), None);
    view.take(says(history_of(vec![version(1), version(2)])));

    let asked = view.next_request();
    assert!(
        matches!(&asked, Some(Request::BringBack { id, .. }) if id == "v2"),
        "{asked:?}"
    );
    view.take(came_back(1, vec![ten()]));
    let next = view.next_request();
    assert!(
        matches!(next, Some(Request::TypeInBlocks { .. })),
        "{next:?}"
    );
}

/// The person had pressed `j` for an older version, which the core does not give. `enter` was for that one, and not for
/// the one that the cursor is on.
#[test]
fn it_brings_nothing_back_where_what_was_pressed_before_it_got_no_answer() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "space h");
    view.next_request().unwrap();
    view.take(says(WireHistory {
        more: true,
        ..history_of((1..=100).map(version).collect())
    }));
    press(&mut view, "G j enter x");
    view.next_request().unwrap();
    view.take(refused("no_such_block"));

    assert!(says_why(&view, "no."));
    assert_eq!(view.next_request(), None);
    assert!(view.settled());
}

// --- Where it does not come back ---

#[test]
fn a_refusal_is_said_in_the_panel_and_what_was_pressed_behind_it_is_let_go() {
    let mut view = view_with_versions(2);
    let before = (view.selections().to_vec(), view.blocks().to_vec());
    press(&mut view, "j enter d d q x");
    view.next_request().unwrap();
    view.take(refused("changed_since_read"));

    assert!(says_why(&view, "no."));
    assert_eq!(panel(&view).rows.len(), 2);
    assert_eq!(view.next_request(), None);
    assert_eq!((view.selections().to_vec(), view.blocks().to_vec()), before);

    press(&mut view, "g r");
    assert_eq!(panel(&view).title, "history of one in a.rs: 2 versions");
    let asked = view.next_request();
    assert!(matches!(asked, Some(Request::History { .. })), "{asked:?}");
}

#[test]
fn an_older_core_is_said_in_words_for_a_person() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter x");
    view.next_request().unwrap();
    view.take(refused_by_an_older_core("bring_back"));

    let why = "the core is older than this window and cannot do that: restart it";
    assert!(says_why(&view, why));
    assert_eq!(view.next_request(), None);
}

#[test]
fn another_answer_than_was_asked_for_is_said() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter x");
    view.next_request().unwrap();
    view.take(Input::FromCore(Message::Reply(Reply::Ok(Answer::Files(
        Vec::new(),
    )))));
    let why = "the core did not say whether the text was changed";
    assert!(says_why(&view, why));
    assert_eq!(view.next_request(), None);
}

/// Nobody can say whether the core has done it. The panel stays, so no key goes into the code.
#[test]
fn the_panel_stays_when_the_connection_closes() {
    let mut desk = desk_with_a_change();
    desk.press("space h");
    desk.press_with_the_reply_held("enter");
    press(&mut desk.view, "d d");
    desk.lose_the_connection();
    assert!(says_why(&desk.view, "the core did not answer"));

    desk.connect_again();
    assert!(has_the_panel(&desk.view));
    assert_eq!(desk.text(), VERSION_A, "it was done, and no `d d` was");
    desk.press("q u");
    assert_ne!(desk.text(), VERSION_A);
}

/// The same while the rows were awaited: nothing was asked for yet.
#[test]
fn what_waits_for_the_rows_goes_when_the_connection_closes() {
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
    press(&mut view, "space h j enter x");
    view.next_request().unwrap();
    view.take(Input::LinkClosed);
    assert!(says_why(&view, "the core did not answer"));
    assert!(view.settled());
    press(&mut view, "q");
    assert!(!has_the_panel(&view), "nothing waits any more");
}

// --- What an agent does meanwhile ---

/// The change of the agent came first, and the core refuses, as the person had read another text.
#[test]
fn an_agent_that_changes_the_definition_first_keeps_its_change() {
    let mut desk = Desk::on_version_a();
    desk.core.has_the_held_files_kept();
    desk.press("3 0 G x space h");
    let of_the_agent = "pub fn at(time: SystemTime) -> Self {\n        Self::new(time)\n    }";
    desk.core.agent_replaces(
        A_PATH,
        "pub fn at(time: SystemTime) -> Self {",
        of_the_agent,
    );
    desk.press("enter");

    assert!(says_why(
        &desk.view,
        "the code has changed since this list was read"
    ));
    desk.take_all_that_is_told();
    assert!(desk.text().contains("Self::new(time)"));
}

/// The agent took the block out while the answer was on its way. What came back is in the file, and is not shown.
#[test]
fn no_key_goes_into_other_code_where_an_agent_takes_the_block_out() {
    let other = WireBlock {
        file: "src/b.rs".to_string(),
        ..block(2, "fn two() {}\n")
    };
    let mut view = view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE), other]);
    press(&mut view, "space h");
    view.next_request().unwrap();
    view.take(says(history_of(vec![version(1), version(2)])));
    press(&mut view, "j enter d d");
    view.next_request().unwrap();

    view.take(list_changed_by("claude-code", 1, &[2], Vec::new()));
    view.take(came_back(1, vec![ten()]));

    let next = view.next_request();
    assert!(
        !matches!(next, Some(Request::TypeInBlocks { .. })),
        "{next:?}"
    );
}

/// The block is lost before `enter` is pressed. The core says why nothing comes back, and the panel stays.
#[test]
fn in_a_block_that_is_lost_it_is_for_the_core_to_say() {
    let mut view = view_with_versions(2);
    view.take(lost(1, 1));
    press(&mut view, "j enter x");
    view.next_request().unwrap();
    view.take(refused("no_such_block"));
    assert!(says_why(&view, "no."));
    assert_eq!(view.next_request(), None);
}

/// The push of the agent's change to another line comes before the answer, which has the next one.
#[test]
fn a_change_told_of_meanwhile_is_kept() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter");
    view.next_request().unwrap();
    view.take(pushed(change(1, 0, "// a\n")));
    let after_it = WireBlockChange {
        lines: (1, 4),
        ..replacing(2, (20, 21), "10")
    };
    view.take(came_back(2, vec![after_it]));

    assert_eq!(text(&view), "// a\nfn one() {\n    10;\n}\n");
    assert_eq!(head(&view), 5);
}

/// A push was missed, so the copy cannot take the change. The document is read again, and the cursor goes to the line then.
#[test]
fn where_a_push_was_missed_the_cursor_goes_there_once_the_document_is_read() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter");
    view.next_request().unwrap();
    view.take(came_back(2, vec![replacing(2, (20, 21), "10")]));
    assert!(!has_the_panel(&view));
    assert_eq!(view.next_request(), Some(text_of_main()));

    let read = block_after(2, "// a\nfn one() {\n    10;\n}\n");
    view.take(document(vec![read]));
    assert_eq!(head(&view), 5);
}

/// The definition is longer than what the block shows, so its first line is not here.
#[test]
fn what_is_not_shown_is_said() {
    let mut view = view_with_versions(2);
    press(&mut view, "j enter");
    view.next_request().unwrap();
    view.take(came_back(40, vec![ten()]));
    assert_eq!(view.frame().status, "some of what came back is not shown");
}

// --- By chance ---

const KEYS: [&str; 9] = [
    "j", "j", "k", "tab", "G", "g g", "enter", "enter", "space h",
];

/// At one view all is pressed before any answer, at the other the core answers each key. Both show the same in the end and
/// have asked for the same versions to come back.
#[test]
fn pressed_ahead_of_the_answers_the_same_versions_come_back() {
    for seed in 0..300 {
        let mut chance = Chance(seed);
        let count = 1 + chance.below(130);
        let view = || view_of_blocks_with_mapping(BUILT_IN, vec![block(1, ONE)]);
        let (mut ahead, mut patient) = (view(), view());
        let (mut of_ahead, mut of_patient) = (TheCore::with(count), TheCore::with(count));
        let mut pressed = vec!["space h"];
        for _ in 0..12 {
            pressed.push(KEYS[chance.below(KEYS.len())]);
        }
        for key in &pressed {
            press(&mut ahead, key);
            press(&mut patient, key);
            of_patient.answers_all(&mut patient);
        }
        of_ahead.answers_all(&mut ahead);
        assert_eq!(
            but_for_the_status(&ahead),
            but_for_the_status(&patient),
            "seed {seed} {pressed:?}"
        );
        assert_eq!(of_ahead.came, of_patient.came, "seed {seed} {pressed:?}");
    }
}

/// What is said there goes with the next key pressed, but not with one that was in line as it was said.
fn but_for_the_status(view: &View) -> Frame {
    Frame {
        status: String::new(),
        ..view.frame()
    }
}

/// A core that has so many versions of the definition. Each that comes back puts its number in the place of the text.
struct TheCore {
    count: usize,
    text: String,
    number: u64,
    /// The versions that came back.
    came: Vec<String>,
}

impl TheCore {
    fn with(count: usize) -> TheCore {
        TheCore {
            count,
            text: ONE.to_string(),
            number: 0,
            came: Vec::new(),
        }
    }

    fn answers_all(&mut self, view: &mut View) {
        while let Some(request) = view.next_request() {
            view.take(self.answers(&request));
        }
        assert!(view.settled());
    }

    fn answers(&mut self, request: &Request) -> Input {
        match request {
            Request::History { most, .. } => says(WireHistory {
                more: self.count > *most,
                ..history_of(self.versions(*most))
            }),
            Request::VersionLines { .. } => answered(Answer::VersionLines {
                lines: Vec::new(),
                more: 0,
            }),
            Request::BringBack { id, .. } => {
                self.came.push(id.clone());
                self.number += 1;
                let text = format!("fn one() {{\n    {id};\n}}\n");
                let whole = (0, self.text.len());
                let change = replacing(self.number, whole, &text);
                self.text = text;
                came_back(1, vec![change])
            }
            other => panic!("{other:?}"),
        }
    }

    fn versions(&self, most: usize) -> Vec<WireVersion> {
        (1..=self.count.min(most)).map(version).collect()
    }
}
