//! Keys pressed at random moments, while functions are divided off a block and joined to it again, leave the
//! text that the same keys leave one by one: in a block of the whole file, and with a pause after each key.
//!
//! The keys and the moments come from fixed seeds. How fast the core is may change which messages have come at a
//! moment, and never what the text is in the end.

mod support;

use std::iter::repeat_n;
use std::thread;
use std::time::{Duration, Instant};

use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use support::{A_PATH, Desk, press, run};

/// Among these are some that leave another text without the rule for a cursor in a block that begins inside a line.
const SEEDS: std::ops::Range<u64> = 60..80;

/// How long the core is quiet before a pause is over. A shorter one only has fewer divisions told in it.
const QUIET: Duration = Duration::from_millis(5);

/// A file with a function at column 0, so that a block of it hides nothing, as a block of the whole file does.
const AT_COLUMN_0: &str = "\
use std::time::SystemTime;

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH
}
";

const FN_AT_COLUMN_0: &str = "fn now() -> SystemTime {";

/// The function `now` of version A, which is in an `impl`. A block of it hides four blanks.
const FN_NOW: &str = "fn now(&self) -> SystemTime {";

/// What is typed on one line. The first two are nodes from their `}` on.
const LINES: [&str; 4] = [
    "fn later(&self) {}",
    "fn just(&self) {} // jk",
    "// a note",
    "",
];

#[test]
fn keys_pressed_at_random_moments_leave_the_text_of_keys_pressed_one_by_one() {
    for seed in SEEDS {
        let mut chance = Chance(seed);
        let keys = keys_by(&mut chance);

        let node = Desk::on_nodes_of(AT_COLUMN_0, &[FN_AT_COLUMN_0]);
        let at_random = text_after_keys_at_random(node, &keys, &mut chance);
        let whole_file = Desk::on_the_file(AT_COLUMN_0);
        let one_by_one = text_after_keys_one_by_one(whole_file, &keys);

        let keys = keys.join(" ");
        assert_eq!(at_random, one_by_one, "seed {seed}, keys {keys}");
    }
}

/// In a block that hides four blanks nobody can say from the whole file what the keys should leave, as they mean
/// another thing there.
#[test]
fn keys_pressed_at_random_moments_leave_the_text_of_keys_with_a_pause_after_each() {
    let is_the_same = |seed: u64| {
        let mut chance = Chance(seed);
        let keys = keys_by(&mut chance);

        let at_random = text_after_keys_at_random(Desk::on_nodes(&[FN_NOW]), &keys, &mut chance);
        let with_pauses = text_after_keys_with_pauses(Desk::on_nodes(&[FN_NOW]), &keys);

        let keys = keys.join(" ");
        assert_eq!(at_random, with_pauses, "seed {seed}, keys {keys}");
    };
    // Most of the time goes by in pauses, so the seeds go side by side.
    thread::scope(|side_by_side| {
        for seed in SEEDS {
            side_by_side.spawn(move || is_the_same(seed));
        }
    });
}

/// The file after `keys`, from the `}` of `now` on. Requests are sent and messages taken between them, or not. A
/// person pauses most often before and after `escape`.
fn text_after_keys_at_random(desk: Desk, keys: &[String], chance: &mut Chance) -> Option<String> {
    let mut desk = at_the_brace_of_now(desk);
    for key in keys {
        let is_escape = key == "escape";
        if is_escape && chance.is_one_in(2) {
            pause(&mut desk);
        }
        press(&mut desk.view, key);
        for _ in 0..chance.below(6) {
            send_or_take(&mut desk, chance);
        }
        if chance.is_one_in(if is_escape { 2 } else { 24 }) {
            pause(&mut desk);
        }
    }
    text_once_saved(desk)
}

/// The cursor at the `}` that ends the function `now`.
fn at_the_brace_of_now(desk: Desk) -> Desk {
    let text = desk.text();
    let now = text.find("fn now").unwrap();
    let to_the_brace = text[now..].find('}').unwrap();
    desk.at(now + to_the_brace)
}

fn send_or_take(desk: &mut Desk, chance: &mut Chance) {
    if chance.is_one_in(2) {
        if let Some(request) = desk.view.next_request() {
            desk.link.ask(&request).unwrap();
        }
    } else if let Some(message) = desk.link.next(Some(Instant::now())).unwrap() {
        desk.view.take(Input::FromCore(message));
    }
}

/// Every key is answered, and what the core tells by itself is taken too, until it is quiet.
fn pause(desk: &mut Desk) {
    desk.let_the_reply_come();
    while let Some(message) = desk.link.next(Some(Instant::now() + QUIET)).unwrap() {
        desk.view.take(Input::FromCore(message));
    }
}

/// The file after `keys`, each done before the next. A block of a whole file is never divided meanwhile.
fn text_after_keys_one_by_one(desk: Desk, keys: &[String]) -> Option<String> {
    let mut desk = at_the_brace_of_now(desk);
    desk.press(&keys.join(" "));
    text_once_saved(desk)
}

/// The file after `keys`, with all that the core tells of each taken before the next.
fn text_after_keys_with_pauses(desk: Desk, keys: &[String]) -> Option<String> {
    let mut desk = at_the_brace_of_now(desk);
    for key in keys {
        press(&mut desk.view, key);
        pause(&mut desk);
    }
    text_once_saved(desk)
}

fn text_once_saved(mut desk: Desk) -> Option<String> {
    desk.let_the_reply_come();
    run(&mut desk.view, "save");
    desk.let_the_reply_come();
    desk.core.disk.read(A_PATH)
}

fn keys_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(4);
    (0..changes).flat_map(|_| a_change_by(chance)).collect()
}

/// One or two lines typed and `escape`, then up to two undos, and no more redos than undos.
fn a_change_by(chance: &mut Chance) -> Vec<String> {
    let begun_with = ["o", "O", "A", "i"][chance.below(4)];
    let mut keys = vec![begun_with.to_string()];
    keys.extend(a_line_by(chance));
    if chance.is_one_in(2) {
        keys.push("enter".to_string());
        keys.extend(a_line_by(chance));
    }
    keys.push("escape".to_string());
    let undos = chance.below(3);
    keys.extend(repeat_n("u".to_string(), undos));
    keys.extend(repeat_n("ctrl-r".to_string(), chance.below(undos + 1)));
    keys
}

/// One of [`LINES`], and in one of three two of its characters taken out again. No more are, as `backspace` at
/// the start of a block that was divided off stops there until the core has joined it to the one above.
fn a_line_by(chance: &mut Chance) -> Vec<String> {
    let line = LINES[chance.below(LINES.len())];
    let typed = line.chars().map(|character| match character {
        ' ' => "space".to_string(),
        other => other.to_string(),
    });
    let taken_out = [0, 0, 2][chance.below(3)].min(line.len());
    typed
        .chain(repeat_n("backspace".to_string(), taken_out))
        .collect()
}

/// Numbers that look random and are the same on every run.
struct Chance(u64);

impl Chance {
    /// A number from 0 up to `count`, but not `count`.
    fn below(&mut self, count: usize) -> usize {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % count
    }

    fn is_one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }
}
