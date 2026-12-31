//! Keys pressed at random moments, while functions are divided off a block and joined to it again, leave the
//! text that the same keys leave one by one: in a block of the whole file, and with a pause after each key.
//! And any keys leave the same drawn text whether the block hides an indentation or not.
//!
//! The keys and the moments come from fixed seeds. How fast the core is may change which messages have come at a
//! moment, and never what the text is in the end.

mod support;

use std::collections::BTreeSet;
use std::iter::repeat_n;
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use sorcerer_ide::documents::BlockNumber;
use sorcerer_ide::documents::commands::remove_blocks::RemovedOrNot;
use sorcerer_ide::protocol::commands::answer::answer;
use sorcerer_ide::protocol::messages::{Answer, Reply, Request, WireBlock};
use sorcerer_ide::review::queries::lines_to_review::{MarkedLines, lines_to_review};
use sorcerer_ide::workspace::FilePath;
use sorcerer_ide_view::frame::Row;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::link::core_link::CoreLink;
use sorcerer_ide_view::to_review::Margin;
use support::by_hand::text_of_main;
use support::{A_PATH, Chance, Desk, SYSTEM_CLOCK_PATH, press, run};

/// Among these are some that leave another text without the rule for a cursor in a block that begins inside a line.
const SEEDS: std::ops::Range<u64> = 60..80;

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

const FN_AT: &str = "pub fn at(time: SystemTime) -> Self {";

/// What is typed on one line. The first two are nodes from their `}` on.
const LINES: [&str; 4] = [
    "fn later(&self) {}",
    "fn just(&self) {} // jk",
    "// a note",
    "",
];

/// Those of the test where the time of a key plays no part: each is done before the next.
const SEEDS_OF_ANY_KEYS: std::ops::Range<u64> = 0..60;

const SEEDS_WITH_SEARCHES: std::ops::Range<u64> = 0..60;

const NOTHING_HIDDEN: &str = "fn now() {\n    one two\n\n    three\n}\n";

/// In 359 and 373 the hidden blanks of a joined line must go in the block that has the rest of the line.
const SEEDS_OF_NEIGHBORS: std::ops::Range<u64> = 340..380;

const SEEDS_WITH_DELETIONS: std::ops::Range<u64> = 0..40;

const SEEDS_WITH_TASKS: std::ops::Range<u64> = 0..40;

const SEEDS_WITH_FINDS: std::ops::Range<u64> = 0..40;

const SEEDS_WITH_AN_AGENT: std::ops::Range<u64> = 0..40;

/// What the agent shows and takes out again, in another file than the one that is typed in.
const SHOWN_BY_THE_AGENT: [&str; 2] = [
    "const START_OF_2026: u64 = 1_767_225_600;",
    "fn the_system_clock_gives_a_time_after_this_code_was_written() {",
];

const SEEDS_OF_MARKS: std::ops::Range<u64> = 0..40;

/// How many seeds go side by side in the tests that wait for the core after each key.
const SEEDS_AT_A_TIME: usize = 8;

/// Seeds that left the cursor elsewhere, or another text, while an undo or a redo put the cursor at the first edit it
/// made and not at the topmost. In 1609 and 4421 an `O` comes after one, on a line that is in two blocks.
const TURNS: [u64; 6] = [90, 131, 1308, 1609, 3300, 4421];
const TURNS_OF_ANY_KEYS: [u64; 1] = [425];
const TURNS_WITH_SEARCHES: [u64; 2] = [325, 1173];
const TURNS_OF_NEIGHBORS: [u64; 3] = [425, 458, 1255];

const TWO_FUNCTIONS: &str = "fn a() {\n    one();\n}\nfn b() {\n    two();\n}\n";

/// The built-in mapping, with the two keys that leave typing for the person who asked for this.
const LEAVING_WITH_J_K: &str = r#"
name = "test"
parent = "vim"
[[layer]]
when = "mode == insert and prompt == closed"
keys."j k" = ["move left", "set mode normal"]
"#;

#[test]
fn keys_pressed_at_random_moments_leave_the_text_of_keys_pressed_one_by_one() {
    for seed in SEEDS.chain(TURNS) {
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
    assert_the_same_with_pauses(SEEDS.chain(TURNS), &[FN_NOW], keys_by);
}

/// So do they with a search before each change, also one that is typed while the core has an edit in hand.
#[test]
fn searches_at_random_moments_leave_the_text_of_searches_with_a_pause_after_each_key() {
    assert_the_same_with_pauses(SEEDS.chain(TURNS), &[FN_NOW], keys_with_searches_by);
}

/// So do they with deletions of a definition among them, in a document with a block of another function too.
#[test]
fn deletions_at_random_moments_leave_the_text_of_deletions_with_a_pause_after_each_key() {
    assert_the_same_with_pauses(
        SEEDS_WITH_DELETIONS,
        &[FN_NOW, FN_AT],
        keys_with_deletions_by,
    );
}

/// So do they with tasks given among them, and the agents are told the same of the code and the same instructions.
#[test]
fn tasks_given_at_random_moments_are_those_given_with_a_pause_after_each_key() {
    assert_the_same_with_pauses(SEEDS_WITH_TASKS, &[FN_NOW, FN_AT], keys_with_tasks_by);
}

/// So do they with definitions and files of the repository found among them, which are shown below the cursor's block.
#[test]
fn finds_at_random_moments_leave_the_text_of_finds_with_a_pause_after_each_key() {
    assert_the_same_with_pauses(SEEDS_WITH_FINDS, &[FN_NOW, FN_AT], keys_with_finds_by);
}

/// So do they while an agent brings blocks and takes them out again: no key is lost, and none goes into another block. There
/// is no undo among them, as that one takes back what the agent did.
#[test]
fn keys_typed_while_an_agent_changes_the_list_leave_the_text_of_the_keys_alone() {
    thread::scope(|threads| {
        for seed in SEEDS_WITH_AN_AGENT {
            threads.spawn(move || {
                let mut chance = Chance(seed);
                let keys = keys_by(&mut chance).into_iter();
                let keys: Vec<String> = keys.filter(|key| key != "u" && key != "ctrl-r").collect();

                let beside_an_agent = text_beside_an_agent(&keys, &mut chance);
                let alone = text_after_keys_with_pauses(Desk::on_nodes(&[FN_NOW]), &keys);

                let keys = keys.join(" ");
                assert_eq!(beside_an_agent, alone.text, "seed {seed}, keys {keys}");
            });
        }
    });
}

/// So do they where an agent takes out the block that they are typed in. Some of them are lost then, and none changes the
/// code above that block, the code below it in its file, or the file of the next block.
#[test]
fn keys_typed_while_an_agent_takes_their_block_out_go_into_no_other_code() {
    let untouched = left_once_saved(Desk::on_nodes(&[FN_NOW]));
    let whole = untouched.text.as_deref().unwrap();
    let (above, now_and_below) = whole.split_at(whole.find(FN_NOW).unwrap());
    let below = &now_and_below[now_and_below.find("}\n").unwrap() + 2..];

    assert_that_one_is_taken_out(TypedIn::Now, |left, seed_and_keys| {
        let text = left.text.unwrap();
        assert!(text.starts_with(above), "{seed_and_keys}: {text}");
        assert!(text.ends_with(below), "{seed_and_keys}: {text}");
        assert_eq!(left.system_clock, untouched.system_clock, "{seed_and_keys}");
    });
}

/// So do they where that block is of a file with no text, whose place the next block would take.
#[test]
fn keys_typed_in_an_empty_file_that_an_agent_takes_out_go_into_no_other_file() {
    let untouched = left_once_saved(Desk::on_nodes(&[FN_AT]));

    assert_that_one_is_taken_out(TypedIn::AnEmptyFile, |left, seed_and_keys| {
        assert_eq!(left.text, untouched.text, "{seed_and_keys}");
        assert_eq!(left.system_clock, untouched.system_clock, "{seed_and_keys}");
    });
}

/// Has `look_at` look at what the keys of each seed have left, with the seed and the keys to say. In most seeds a block is
/// taken out, or else they would try nothing.
fn assert_that_one_is_taken_out(typed_in: TypedIn, look_at: impl Fn(Left, String) + Sync) {
    let seeds_with_one_taken_out = Mutex::new(0);
    thread::scope(|threads| {
        for seed in SEEDS_WITH_AN_AGENT {
            let (look_at, seeds_with_one_taken_out) = (&look_at, &seeds_with_one_taken_out);
            threads.spawn(move || {
                let mut chance = Chance(seed);
                let keys = keys_by(&mut chance).into_iter();
                let keys: Vec<String> = keys.filter(|key| key != "u" && key != "ctrl-r").collect();

                let (left, was_one_taken_out) =
                    left_where_an_agent_takes_the_cursors_block_out(typed_in, &keys, &mut chance);

                look_at(left, format!("seed {seed}, keys {}", keys.join(" ")));
                *seeds_with_one_taken_out.lock().unwrap() += usize::from(was_one_taken_out);
            });
        }
    });
    let seeds = seeds_with_one_taken_out.into_inner().unwrap();
    assert!(seeds > 20, "a block was taken out in {seeds} seeds only");
}

fn assert_the_same_with_pauses(
    seeds: impl Iterator<Item = u64> + Send,
    nodes: &[&str],
    keys_by: fn(&mut Chance) -> Vec<String>,
) {
    let desk = || {
        let desk = Desk::on_nodes(nodes);
        desk.core.read_the_repository();
        desk
    };
    let is_the_same = |seed: u64| {
        let mut chance = Chance(seed);
        let keys = keys_by(&mut chance);

        let at_random = text_after_keys_at_random(desk(), &keys, &mut chance);
        let with_pauses = text_after_keys_with_pauses(desk(), &keys);

        let keys = keys.join(" ");
        assert_eq!(at_random, with_pauses, "seed {seed}, keys {keys}");
    };
    // Most of the time goes by in pauses, which wait for the core, so the seeds go side by side. With all of them at once a
    // slow machine has so many threads that a core gets no turn for 10 seconds.
    let seeds = Mutex::new(seeds);
    let next_seed = || seeds.lock().unwrap().next();
    thread::scope(|side_by_side| {
        for _ in 0..SEEDS_AT_A_TIME {
            side_by_side.spawn(|| {
                while let Some(seed) = next_seed() {
                    is_the_same(seed);
                }
            });
        }
    });
}

/// What is hidden is no part of what a person works on: the same keys leave the same text with it and without it,
/// line for line and with the cursor at the same place. In the file each line with something on it has the blanks.
#[test]
fn keys_leave_the_same_text_in_an_indented_block_and_in_one_that_is_not() {
    for seed in SEEDS_OF_ANY_KEYS.chain(TURNS_OF_ANY_KEYS) {
        assert_the_same_in_an_indented_block(seed, any_keys_by);
    }
}

/// So do they with searches among them.
#[test]
fn searches_among_the_keys_leave_the_same_text_in_an_indented_block_and_in_one_that_is_not() {
    for seed in SEEDS_WITH_SEARCHES.chain(TURNS_WITH_SEARCHES) {
        assert_the_same_in_an_indented_block(seed, a_search_or_any_keys_by);
    }
}

fn assert_the_same_in_an_indented_block(seed: u64, keys_by: fn(&mut Chance) -> Vec<String>) {
    let mut chance = Chance(seed);
    let mut plain = Desk::with_mapping(LEAVING_WITH_J_K, NOTHING_HIDDEN);
    let mut hiding = Desk::with_mapping(LEAVING_WITH_J_K, &indented(NOTHING_HIDDEN));
    let mut so_far = String::new();
    for _ in 0..12 {
        let keys = keys_by(&mut chance).join(" ");
        so_far = format!("{so_far} {keys}");
        plain.press(&keys);
        hiding.press(&keys);

        assert_eq!(
            hiding.text(),
            indented(&plain.text()),
            "seed {seed}, keys{so_far}"
        );
        assert_eq!(
            hiding.view.frame().cursor,
            plain.view.frame().cursor,
            "seed {seed}, keys{so_far}"
        );
    }
}

/// `text` with four blanks before each line that has something on it.
fn indented(text: &str) -> String {
    let lines = text.split_inclusive('\n');
    lines
        .map(|line| match line {
            "\n" => line.to_string(),
            _ => format!("    {line}"),
        })
        .collect()
}

/// The same with two functions that are neighbors in the file, a block each. All that the core tells of one change
/// is taken before the next, as it may make one block of the two.
#[test]
fn keys_leave_the_same_text_in_neighbors_that_are_indented_and_in_others_that_are_not() {
    thread::scope(|threads| {
        for seed in SEEDS_OF_NEIGHBORS.chain(TURNS_OF_NEIGHBORS) {
            threads.spawn(move || assert_the_same_in_neighbors(seed, any_keys_by));
        }
    });
}

/// So do they with deletions of a definition among them.
#[test]
fn deletions_among_the_keys_leave_the_same_text_in_neighbors_that_are_indented_and_in_others() {
    thread::scope(|threads| {
        for seed in SEEDS_WITH_DELETIONS {
            threads.spawn(move || assert_the_same_in_neighbors(seed, a_deletion_or_any_keys_by));
        }
    });
}

/// Where the two lines are joined and the file does not parse, the line is in two blocks from then on.
fn assert_the_same_in_neighbors(seed: u64, keys_by: fn(&mut Chance) -> Vec<String>) {
    let mut chance = Chance(seed);
    let mut plain = desk_of_two(TWO_FUNCTIONS);
    let mut hiding = desk_of_two(&indented(TWO_FUNCTIONS));
    let mut so_far = String::new();
    for _ in 0..8 {
        let keys = keys_by(&mut chance).join(" ");
        so_far = format!("{so_far} {keys}");
        for desk in [&mut plain, &mut hiding] {
            // Where a person types, `v j j p` is four changes, and so may one `.` be. Without a pause the core may
            // parse between two or not, and which blocks there are follows from that.
            for key in keys.split(' ') {
                press_with_a_pause_after_each_request(desk, key);
            }
        }

        assert_eq!(
            texts_of(&hiding),
            indented(&texts_of(&plain)),
            "seed {seed}, keys{so_far}"
        );
        assert_eq!(
            hiding.view.frame().cursor,
            plain.view.frame().cursor,
            "seed {seed}, keys{so_far}"
        );
    }
}

/// A desk with `functions`, `a` and `b`, in an `impl`, and a block for each.
fn desk_of_two(functions: &str) -> Desk {
    let text = format!("impl X {{\n{functions}}}\n");
    Desk::on_nodes_of(&text, &["fn a() {", "fn b() {"])
}

/// What all the blocks have, one behind the other.
fn texts_of(desk: &Desk) -> String {
    let blocks = desk.view.blocks().iter();
    blocks.map(|block| block.text.as_str()).collect()
}

/// A search, or what [`any_keys_by`] gives, as often the one as the other.
fn a_search_or_any_keys_by(chance: &mut Chance) -> Vec<String> {
    if chance.is_one_in(2) {
        a_search_by(chance)
    } else {
        any_keys_by(chance)
    }
}

/// A deletion, or what [`any_keys_by`] gives, as often the one as the other.
fn a_deletion_or_any_keys_by(chance: &mut Chance) -> Vec<String> {
    if chance.is_one_in(2) {
        a_deletion_by(chance)
    } else {
        any_keys_by(chance)
    }
}

/// The keys of a search that is accepted or given up, or some that go on from the last one. The first ones may
/// come before there was any search.
fn a_search_by(chance: &mut Chance) -> Vec<String> {
    let searches = [
        "/ o enter",
        "/ n o w enter",
        "/ s y s t e m enter",
        "/ t i backspace escape",
        "/ t backspace backspace",
        "/ enter",
        "/ } enter",
        "/ { enter N",
        "n",
        "N",
        "3 n",
        "v n escape",
        "V N escape",
        "d n",
        "d / e enter",
        "escape",
        "d space s s o enter",
        "space s s down down enter",
        "space s s n ctrl-n escape",
        "v space s s f enter escape",
    ];
    let keys = searches[chance.below(searches.len())].split(' ');
    keys.map(str::to_string).collect()
}

/// A few keys that are begun and ended where a person does not type.
fn any_keys_by(chance: &mut Chance) -> Vec<String> {
    let alone = [
        "x",
        "d d",
        "y y",
        "p",
        "P",
        "j",
        "k",
        "w",
        "$",
        "0",
        "D",
        "d w",
        "V y",
        "v j d",
        "v k y",
        "v $ d",
        "v w p",
        "V p",
        "2 p",
        "V j d",
        "v j j w d",
        "v j j p",
        "u",
        "u",
        "ctrl-r",
        "cmd-c",
        "cmd-x",
        "cmd-v",
        "v w cmd-v",
        "V cmd-x",
        "v j cmd-c",
        "> >",
        "> >",
        "< <",
        "> j",
        "< k",
        "V j > escape",
        "v j 2 > < escape",
        "v w > d",
        ".",
    ];
    let to_type_after = ["o", "O", "i", "A", "I", "a", "c w", "c c", "C", "v j c"];
    let which = chance.below(alone.len() + to_type_after.len());
    if let Some(keys) = alone.get(which) {
        return vec![keys.to_string()];
    }
    let typed = [
        "a",
        "j",
        "k",
        "space",
        "enter",
        "backspace",
        "backspace",
        "tab",
        "cmd-c",
        "cmd-x",
        "cmd-v",
        "{",
        "}",
    ];
    let begun_with = to_type_after[which - alone.len()].to_string();
    let how_many = chance.below(6);
    let mut keys = vec![begun_with];
    keys.extend((0..how_many).map(|_| typed[chance.below(typed.len())].to_string()));
    keys.push(["escape", "j k"][chance.below(2)].to_string());
    keys
}

/// The file after `keys`, from the `}` of `now` on. Requests are sent and messages taken between them, or not. A
/// person pauses most often before and after `escape`.
fn text_after_keys_at_random(desk: Desk, keys: &[String], chance: &mut Chance) -> Left {
    let mut desk = at_the_brace_of_now(desk);
    for key in keys {
        let is_escape = key == "escape";
        if is_escape && chance.is_one_in(2) {
            desk.take_all_that_is_told();
        }
        press(&mut desk.view, key);
        for _ in 0..chance.below(6) {
            send_or_take(&mut desk, chance);
        }
        // What is pressed before the question is there is no answer to it.
        if key == "space d" || chance.is_one_in(if is_escape { 2 } else { 24 }) {
            desk.take_all_that_is_told();
        }
    }
    left_once_saved(desk)
}

/// The file after `keys`, with requests sent and messages taken between them, or not, and an agent that shows a block or
/// takes one of its own out before one key of three.
fn text_beside_an_agent(keys: &[String], chance: &mut Chance) -> Option<String> {
    let mut desk = at_the_brace_of_now(Desk::on_nodes(&[FN_NOW]));
    let mut shown = None;
    for key in keys {
        if chance.is_one_in(3) {
            shown = after_the_agent(&desk, shown, chance);
        }
        press(&mut desk.view, key);
        for _ in 0..chance.below(6) {
            send_or_take(&mut desk, chance);
        }
    }
    left_once_saved(desk).text
}

/// Has the agent take out the block that it has `shown` last, as often as not, or else show one. It gives the last one
/// that is shown then.
fn after_the_agent(
    desk: &Desk,
    shown: Option<BlockNumber>,
    chance: &mut Chance,
) -> Option<BlockNumber> {
    match shown {
        Some(block) if chance.is_one_in(2) => {
            desk.core.agent_takes_out_the_block(block);
            None
        }
        _ => {
            let first_line = SHOWN_BY_THE_AGENT[chance.below(2)];
            let why = "says when this was written";
            Some(desk.core.agent_brings(SYSTEM_CLOCK_PATH, first_line, why))
        }
    }
}

/// The files after `keys`, typed in `now` between a block of the same file and one of another, and whether a block was taken
/// out at all. The core has heard of the cursor in the first block only, and before one key of eight an agent takes
/// out the block that it is in. Before one of four in a kept block the person brings it back. In one of three runs the
/// connection closes at one of the keys, and the block goes before there is another.
fn left_where_an_agent_takes_the_cursors_block_out(
    typed_in: TypedIn,
    keys: &[String],
    chance: &mut Chance,
) -> (Left, bool) {
    let mut desk = desk_in_block_2(typed_in);
    let connects_again_at = chance.is_one_in(3).then(|| chance.below(keys.len()));
    let mut was_one_taken_out = false;
    for (index, key) in keys.iter().enumerate() {
        if connects_again_at == Some(index) {
            was_one_taken_out |= takes_the_block_out_over_another_connection(
                &mut desk,
                &keys[index..],
                chance.is_one_in(2),
            );
            break;
        }
        let mut blocks = desk.view.blocks().iter();
        let is_one_kept = blocks.any(|block| block.state == "taken_out");
        if is_one_kept && chance.is_one_in(4) {
            run(&mut desk.view, "undo");
        } else if !is_one_kept && chance.is_one_in(8) {
            was_one_taken_out |= takes_the_cursors_block_out(&desk);
        }
        press(&mut desk.view, key);
        for _ in 0..chance.below(6) {
            send_or_take_with_no_word_of_the_cursor(&mut desk, chance);
        }
    }
    (left_once_saved(desk), was_one_taken_out)
}

/// The block that keys are typed in, between one of the fixed clock and one of the system clock.
#[derive(Clone, Copy)]
enum TypedIn {
    /// The function `now` of the fixed clock, at its `}`.
    Now,
    /// The whole of a file with no text.
    AnEmptyFile,
}

/// The cursor is in block 2, and the core has heard only of block 1.
fn desk_in_block_2(typed_in: TypedIn) -> Desk {
    let mut desk = Desk::on_nodes(&[FN_AT]);
    match typed_in {
        TypedIn::Now => desk.core.add_at_the_bottom(A_PATH, FN_NOW),
        TypedIn::AnEmptyFile => {
            desk.core.disk.write("empty.txt", "");
            desk.core.add_the_file_at_the_bottom("empty.txt");
        }
    }
    desk.core
        .add_at_the_bottom(SYSTEM_CLOCK_PATH, SHOWN_BY_THE_AGENT[0]);
    desk.take_pushes_until_blocks(3);
    while desk.view.selections()[0].head().block != 2 {
        press(&mut desk.view, "j");
    }
    if let TypedIn::Now = typed_in {
        press(&mut desk.view, "j j $");
    }
    desk
}

/// Whether the agent has taken out the block that the cursor is in. It is refused where the block is gone already and the
/// window has not heard of it.
fn takes_the_cursors_block_out(desk: &Desk) -> bool {
    let block = BlockNumber(desk.view.selections()[0].head().block);
    let answers = desk.core.agent_asks_to_take_out(block);
    matches!(answers[..], [RemovedOrNot::Removed { .. }])
}

/// The connection closes, the agent takes the block out, and `keys` are pressed after another one has opened and before
/// its document comes. They were typed for the block that is gone, also where a search is open that the first of
/// them closes.
fn takes_the_block_out_over_another_connection(
    desk: &mut Desk,
    keys: &[String],
    a_search_is_open: bool,
) -> bool {
    // What is in line as a connection closes is lost, and so may be the key that keeps the others from being motions.
    desk.take_all_that_is_told();
    if a_search_is_open {
        run(&mut desk.view, "search");
    }
    desk.lose_the_connection();
    let is_taken_out = takes_the_cursors_block_out(desk);
    desk.link = desk.core.watching_main();
    desk.view.take(Input::LinkOpened);
    if a_search_is_open {
        press(&mut desk.view, "escape");
    }
    press(&mut desk.view, &keys.join(" "));
    desk.take_all_that_is_told();
    is_taken_out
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
        let word = desk.view.next_word_of_the_cursor();
        for request in word.into_iter().chain(desk.view.next_request()) {
            desk.link.ask(&request).unwrap();
        }
    } else {
        take_what_has_come(desk);
    }
}

/// The same, but the word of the cursor is on its way for good: the core goes on to think of it where it was.
fn send_or_take_with_no_word_of_the_cursor(desk: &mut Desk, chance: &mut Chance) {
    if chance.is_one_in(2) {
        if let Some(request) = desk.view.next_request() {
            desk.link.ask(&request).unwrap();
        }
    } else {
        take_what_has_come(desk);
    }
}

fn take_what_has_come(desk: &mut Desk) {
    if let Some(message) = desk.link.next(Some(Instant::now())).unwrap() {
        desk.view.take(Input::FromCore(message));
    }
}

/// Presses `key`, and pauses after each thing that it asks of the core, before the next is asked.
fn press_with_a_pause_after_each_request(desk: &mut Desk, key: &str) {
    desk.clipboard.press(&mut desk.view, key);
    while let Some(request) = desk.view.next_request() {
        desk.link.ask(&request).unwrap();
        desk.wait_until_the_core_has_answered();
        desk.core.wait_until_all_is_told_of(A_PATH);
        while let Some(message) = desk.link.next(Some(Instant::now())).unwrap() {
            desk.view.take(Input::FromCore(message));
        }
        desk.clipboard.serve(&mut desk.view);
    }
}

/// The file after `keys`, each done before the next. A block of a whole file is never divided meanwhile.
fn text_after_keys_one_by_one(desk: Desk, keys: &[String]) -> Left {
    let mut desk = at_the_brace_of_now(desk);
    desk.press(&keys.join(" "));
    left_once_saved(desk)
}

/// The file after `keys`, with all that the core tells of each taken before the next.
fn text_after_keys_with_pauses(desk: Desk, keys: &[String]) -> Left {
    let mut desk = at_the_brace_of_now(desk);
    for key in keys {
        press(&mut desk.view, key);
        desk.take_all_that_is_told();
    }
    left_once_saved(desk)
}

/// What the keys have left: the two files, which files the document shows, and what each agent was told that was given a
/// task.
#[derive(Debug, PartialEq)]
struct Left {
    text: Option<String>,
    system_clock: Option<String>,
    /// Not how many blocks each has, nor their order: that follows from whether a block was divided yet when another one
    /// was put below it.
    files_shown: BTreeSet<String>,
    told: Vec<String>,
}

fn left_once_saved(mut desk: Desk) -> Left {
    desk.let_the_reply_come();
    run(&mut desk.view, "save");
    desk.let_the_reply_come();
    let agents = desk.core.task_agents.programs.started().into_iter();
    let place_and_instruction = |input: String| {
        let (_, rest) = input
            .split_once("Where the task was given:\n")
            .expect("the place is told");
        rest.to_string()
    };
    let shown = desk.view.blocks().iter();
    Left {
        text: desk.core.disk.read(A_PATH),
        system_clock: desk.core.disk.read(SYSTEM_CLOCK_PATH),
        files_shown: shown.map(|block| block.file.clone()).collect(),
        told: agents
            .map(|agent| place_and_instruction(agent.input))
            .collect(),
    }
}

/// Whatever a person and an agent do, at rest the marks are what the core has to review, and before that no line that
/// no agent wrote has a bar. Each line of the agent's says so. It is so too with the panel opened and used meanwhile.
#[test]
fn the_marks_are_what_the_core_has_to_review_and_never_on_a_line_of_a_person() {
    thread::scope(|threads| {
        for seed in SEEDS_OF_MARKS {
            threads.spawn(move || assert_the_marks(seed));
        }
    });
}

fn assert_the_marks(seed: u64) {
    let mut chance = Chance(seed);
    let mut desk = Desk::on_nodes(&[FN_AT, FN_NOW]);
    desk.view.take(Input::Resize { rows: 400 });
    let mut so_far = format!("seed {seed}");
    let mut turned_back = false;
    let mut accepted = Elsewhere::Nothing;
    // Several rows of one file from the start, so that one can be above another when it goes.
    for step in 100..100 + chance.below(4) {
        so_far = format!("{so_far}, {}", an_agent_acts(&desk, step, &mut chance));
    }
    for step in 0..12 {
        let keys = match chance.below(8) {
            0 | 1 => {
                so_far = format!("{so_far}, {}", an_agent_acts(&desk, step, &mut chance));
                Vec::new()
            }
            2 => {
                so_far = format!("{so_far}, {}", a_row_is_accepted(&desk, &mut chance));
                accepted = Elsewhere::Accepted;
                Vec::new()
            }
            3..=5 => keys_of_the_panel_by(&mut chance),
            _ => any_keys_by(&mut chance),
        };
        so_far = format!("{so_far}, {}", keys.join(" "));
        for key in keys.iter().flat_map(|keys| keys.split(' ')) {
            turned_back |= ["u", "ctrl-r"].contains(&key);
            press(&mut desk.view, key);
            for _ in 0..chance.below(5) {
                send_or_take(&mut desk, &mut chance);
                // An undo may bring a line of a person back between those of an agent. It is to review with them.
                if !turned_back {
                    assert_no_bar_on_a_line_of_a_person(&desk, &so_far);
                }
            }
            desk.clipboard.serve(&mut desk.view);
        }
        if chance.is_one_in(2) {
            assert_that_all_is_as_in_the_core(&mut desk, accepted, &so_far);
            accepted = Elsewhere::Nothing;
        }
    }
    assert_that_all_is_as_in_the_core(&mut desk, accepted, &so_far);
}

/// Has all told and answered, and compares the marks and the texts with the core's, and the rows of an open panel,
/// which is closed for that.
fn assert_that_all_is_as_in_the_core(desk: &mut Desk, accepted: Elsewhere, so_far: &str) {
    desk.take_all_that_is_told();
    if desk.view.context("panel") == Some("review") {
        if accepted == Elsewhere::Nothing {
            assert_the_panel_says_when_it_is_old(desk, so_far);
        }
        desk.press("escape q");
    }
    assert_the_marks_are_the_cores(desk, so_far);
}

/// Whether a row was accepted in another window since all was last compared. The code is the same after it, so an open
/// panel does not say that its rows are old.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Elsewhere {
    Nothing,
    Accepted,
}

/// Another reading gives the rows that were there, unless the title has said that the code changed.
fn assert_the_panel_says_when_it_is_old(desk: &mut Desk, so_far: &str) {
    let read = |desk: &Desk| {
        let panel = desk.view.frame().panel.expect("the panel is open");
        let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let rows = panel.rows.iter().map(|row| words(&row.text));
        (panel.title.clone(), rows.collect::<Vec<String>>())
    };
    // A question that is open is closed by the first of the two.
    desk.press("escape");
    let before = read(desk);
    desk.press("g");
    if !before
        .0
        .ends_with("the code changed since: g reads it again")
    {
        assert_eq!(before, read(desk), "{so_far}");
    }
}

/// Opens the panel and does something in it. Some keys of these are for the code, and do nothing there.
fn keys_of_the_panel_by(chance: &mut Chance) -> Vec<String> {
    let keys = [
        "j", "j", "k", "tab", "a", "x", "x", "a y", "x y", "x y", "enter", "g", "u", "ctrl-r",
        "ctrl-d", "z", "d d", "q",
    ];
    let mut pressed = vec!["space r".to_string()];
    for _ in 0..chance.below(6) {
        pressed.push(keys[chance.below(keys.len())].to_string());
    }
    if chance.is_one_in(2) {
        pressed.push("q".to_string());
    }
    pressed
}

/// An agent writes a function anew, takes out the lines in it, or takes out all of it.
fn an_agent_acts(desk: &Desk, step: usize, chance: &mut Chance) -> String {
    let which = chance.below(4);
    let texts = [
        format!(
            "fn by_agent_{step}(&self) {{ // agent\n        self.agent_{step}() // agent\n    }}  // agent"
        ),
        format!("fn by_agent_{step}(&self) {{ // agent\n    }} // agent"),
        format!("fn by_agent_{step}(&self) {{}} // agent\n\n    fn more_{step}() {{}} // agent"),
    ];
    match texts.get(chance.below(texts.len() + 1)) {
        Some(text) => {
            desk.core
                .agent_tries_to_replace_a_function(A_PATH, which, text);
            format!("(an agent writes function {which}: {text:?})")
        }
        None => {
            desk.core.agent_tries_to_take_out_a_function(A_PATH, which);
            format!("(an agent takes out function {which})")
        }
    }
}

/// A person accepts one of the rows there are, in another window.
fn a_row_is_accepted(desk: &Desk, chance: &mut Chance) -> String {
    let Reply::Ok(Answer::ToReview { groups }) = answer(&desk.core.protocol, Request::ToReview)
    else {
        panic!("what is to review is always told");
    };
    let rows: Vec<_> = groups.iter().flat_map(|group| &group.rows).collect();
    if rows.is_empty() {
        return "(nothing to accept)".to_string();
    }
    let row = rows[chance.below(rows.len())].as_seen();
    let accepted = format!("(accepted: {row:?})");
    answer(&desk.core.protocol, Request::Accept { rows: vec![row] });
    accepted
}

fn assert_no_bar_on_a_line_of_a_person(desk: &Desk, so_far: &str) {
    for row in desk.view.frame().rows {
        if let Row::Line {
            margin: Margin::ToReview,
            runs,
            line,
            ..
        } = row
        {
            let text: String = runs.into_iter().map(|run| run.text).collect();
            let is_blank = text.trim().is_empty();
            assert!(
                is_blank || text.contains("agent"),
                "line {line}: {text}: {so_far}"
            );
        }
    }
}

/// The frame has the marks of the core's lines, and the blocks are those that the core gives now.
fn assert_the_marks_are_the_cores(desk: &Desk, so_far: &str) {
    let blocks = desk.view.blocks();
    let of_the_core = but_for_what_is_kept(&blocks_of_the_core(desk));
    assert_eq!(but_for_what_is_kept(blocks), of_the_core, "{so_far}");
    let marks = lines_to_review(&desk.core.review, &FilePath::new(A_PATH).unwrap());
    let is_found = |block: &WireBlock| block.state == "shown";
    let found = blocks.iter().filter(|block| is_found(block));
    let shown: Vec<usize> = found.flat_map(lines_drawn).collect();
    let margins_of = |block| {
        let lines = lines_drawn(block);
        let above_a_place = lines.end - 1;
        let goes_below = marks.taken_out.contains(&lines.end) && !shown.contains(&lines.end);
        let margin = |line| match margin_of(&marks, line) {
            _ if !is_found(block) => Margin::Nothing,
            Margin::Nothing if goes_below && line == above_a_place => Margin::TakenOutBelow,
            margin => margin,
        };
        lines.map(|line| (line, margin(line))).collect::<Vec<_>>()
    };
    let expected: Vec<(usize, Margin)> = blocks.iter().flat_map(margins_of).collect();
    let rows = desk.view.frame().rows.into_iter();
    let drawn: Vec<(usize, Margin)> = rows
        .filter_map(|row| match row {
            Row::Line { line, margin, .. } => Some((line, margin)),
            _ => None,
        })
        .collect();
    assert_eq!(drawn, expected, "{so_far}");
}

/// The lines of the file that `block` shows.
fn lines_drawn(block: &WireBlock) -> std::ops::Range<usize> {
    let count = block.text.lines().count().max(1);
    block.lines.0..block.lines.0 + count
}

/// What the core's lines ask for before line `line`.
fn margin_of(marks: &MarkedLines, line: usize) -> Margin {
    let has_it = |(first, last): &(usize, usize)| (*first..=*last).contains(&line);
    if marks.lines.iter().any(has_it) {
        Margin::ToReview
    } else if marks.taken_out.contains(&line) {
        Margin::TakenOutAbove
    } else {
        Margin::Nothing
    }
}

/// The blocks as they are, but for what a window keeps of one that is not found: its last text, and when it was found.
fn but_for_what_is_kept(blocks: &[WireBlock]) -> Vec<WireBlock> {
    let without = |block: &WireBlock| match block.state.as_str() {
        "shown" => block.clone(),
        _ => WireBlock {
            lines: (0, 0),
            text: String::new(),
            version: String::new(),
            last_change: 0,
            finding: 0,
            to_review: Vec::new(),
            taken_out: Vec::new(),
            ..block.clone()
        },
    };
    blocks.iter().map(without).collect()
}

fn blocks_of_the_core(desk: &Desk) -> Vec<WireBlock> {
    match answer(&desk.core.protocol, text_of_main()) {
        Reply::Ok(Answer::Document(document)) => document.blocks,
        other => panic!("not a document: {other:?}"),
    }
}

fn keys_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(4);
    (0..changes).flat_map(|_| a_change_by(chance)).collect()
}

/// The same, with the cursor taken elsewhere by a search before each change.
fn keys_with_searches_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(4);
    let a_search_and_a_change = |_| {
        let mut keys = a_search_by(chance);
        keys.extend(a_change_by(chance));
        keys
    };
    (0..changes).flat_map(a_search_and_a_change).collect()
}

/// The same with deletions of the definition at the cursor among the changes, most of them taken back. What comes
/// behind the `y` is pressed at once, for where the cursor is after it.
fn keys_with_deletions_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(3);
    let a_deletion_and_a_change = |_| {
        let mut keys = a_deletion_by(chance);
        keys.extend(a_change_by(chance));
        keys
    };
    (0..changes).flat_map(a_deletion_and_a_change).collect()
}

/// The question, an answer, and what goes back and forth over it. A `space d` is one of the keys, so that the next
/// one comes once the question is there.
fn a_deletion_by(chance: &mut Chance) -> Vec<String> {
    let deletions: [&[&str]; 9] = [
        &["space d", "y"],
        &["space d", "n"],
        &["space d", "x"],
        &["space d", "y", "u"],
        &["space d", "y", "u"],
        &["space d", "y", "u", "ctrl-r"],
        &["space d", "y", "u", "ctrl-r", "u"],
        &["space d", "y", "2", "u"],
        &["2", "space d", "y", "u", "u", "ctrl-r", "ctrl-r", "u"],
    ];
    let keys = deletions[chance.below(deletions.len())].iter();
    keys.map(|key| key.to_string()).collect()
}

/// The same with a task before each change, or a prompt for one that is closed again. There are 4 changes at most, as no
/// more tasks can be at work.
fn keys_with_tasks_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(3);
    let a_task_and_a_change = |_| {
        let mut keys = a_task_by(chance);
        keys.extend(a_change_by(chance));
        keys
    };
    (0..changes).flat_map(a_task_and_a_change).collect()
}

/// No selection reaches over a line end. A task is about its first block, and where that ends follows from whether the
/// core has parsed what was typed.
fn a_task_by(chance: &mut Chance) -> Vec<String> {
    let tasks: [&[&str]; 8] = [
        &["space t", "g", "o", "enter"],
        &["d", "space t", "g", "o", "enter"],
        &["space t", "j", "k", "space", "o", "x", "backspace", "enter"],
        &["V", "space t", "g", "o", "enter", "escape"],
        &["v", "h", "space t", "u", "enter", "escape"],
        &["space t", "g", "o", "escape"],
        &["d", "space t", "x", "d", "d", "escape"],
        &["space t", "space", "enter"],
    ];
    let keys = tasks[chance.below(tasks.len())].iter();
    keys.map(|key| key.to_string()).collect()
}

/// The same with something of the repository found before each change, or a list that is closed again. There is no redo: it
/// could bring back what was typed in a found block, and the next find of that block may then be refused or not.
fn keys_with_finds_by(chance: &mut Chance) -> Vec<String> {
    let changes = 2 + chance.below(4);
    let a_find_and_a_change = |_| {
        let mut keys = a_find_by(chance);
        let change = a_change_by(chance).into_iter();
        keys.extend(change.filter(|key| key != "ctrl-r"));
        keys
    };
    (0..changes).flat_map(a_find_and_a_change).collect()
}

/// What is typed in the found block is taken back, and the cursor goes to the function `now` again. So no definition that is
/// found is other than it was read, and none is refused: what is behind a refused one is let go, and only that. It is
/// not the first block that the cursor goes to: which one is first follows from whether a block was divided yet when the
/// found one was put below it.
fn a_find_by(chance: &mut Chance) -> Vec<String> {
    let finds: [(&str, &str); 20] = [
        ("space a", "s t a r t enter i x escape u"),
        ("space a", "s y s ctrl-n ctrl-p enter"),
        ("space a", "s y s x backspace t enter i j k escape u"),
        ("space a", "n o w escape"),
        ("space a", "n backspace backspace"),
        ("space a", "z z z ctrl-n escape"),
        ("space f", "s y s enter i x escape u"),
        ("space f", "c l o ctrl-n enter"),
        ("space f", "f i x enter"),
        ("space f", "a x j k escape"),
        ("space s p", "S T A R T ctrl-n ctrl-p enter i x escape u"),
        ("space s p", "r e a l space t i m e enter i x escape u"),
        ("space s p", "z z x backspace ctrl-n escape"),
        ("space n", "x d d escape"),
        ("space n", "x enter i x escape u"),
        ("space X", "u"),
        ("space z", "space z"),
        ("space z", "i x escape u space z"),
        (":", "x d d escape"),
        (":", "a d d _ t o _ d o c u m e n t enter x d d escape"),
    ];
    let (opens, behind) = finds[chance.below(finds.len())];
    // An operator that waits is given up, and the prompt opens all the same.
    let operator = chance.is_one_in(2).then_some("d");
    let back_to_now = "/ f n space n o w enter";
    let behind = behind.split(' ').chain(back_to_now.split(' '));
    let keys = operator.into_iter().chain([opens]).chain(behind);
    keys.map(str::to_string).collect()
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
