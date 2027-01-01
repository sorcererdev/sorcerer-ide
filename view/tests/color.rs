//! Syntax color from the grammars' own highlight queries: what each stretch of a file is, and
//! how those stretches land on the runs of a frame. Version A of `fixed_clock.rs` is the example.

mod support;

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, WireBlock, WireBlockChange, WireDocument, WireEdit,
};
use sorcerer_ide_view::color::capture_names::color_of_capture;
use sorcerer_ide_view::color::carried::{carried, replaced_stretch};
use sorcerer_ide_view::color::colors::{Color, Colors, Span};
use sorcerer_ide_view::color::grammar_colors::GrammarColors;
use sorcerer_ide_view::effect::{ColorsOwed, Effect};
use sorcerer_ide_view::frame::{Row, Run};
use sorcerer_ide_view::input::{Colored, Input};
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::by_hand::{change, replacing, typed, version};
use support::{A_PATH, TestCore, VERSION_A, press, put_the_head_at};

const WAIT: Duration = Duration::from_secs(10);

/// The bytes of line `line` of `text`, counted from 1, without its line end.
fn line_bytes(text: &str, line: usize) -> Range<usize> {
    let start: usize = text
        .split_inclusive('\n')
        .take(line - 1)
        .map(str::len)
        .sum();
    let length = text[start..].lines().next().unwrap_or("").len();
    start..start + length
}

/// The bytes of the first `word` in `range` of `text`.
fn word_bytes(text: &str, range: Range<usize>, word: &str) -> Range<usize> {
    let at = range.start + text[range].find(word).expect("the word is in the range");
    at..at + word.len()
}

/// The color of each byte of `bytes`: the span that holds it, or `Plain`.
fn colors_of(spans: &[Span], bytes: Range<usize>) -> Vec<Color> {
    bytes
        .map(|byte| {
            spans
                .iter()
                .find(|span| span.bytes.contains(&byte))
                .map_or(Color::Plain, |span| span.color)
        })
        .collect()
}

/// Whether every byte of `word`, the first one in `text`, has `color`.
fn word_has(text: &str, spans: &[Span], word: &str, color: Color) -> bool {
    let bytes = word_bytes(text, 0..text.len(), word);
    colors_of(spans, bytes).iter().all(|each| *each == color)
}

fn assert_well_formed(text: &str, spans: &[Span]) {
    for span in spans {
        assert!(span.bytes.start < span.bytes.end, "empty span {span:?}");
        assert!(span.bytes.end <= text.len(), "span past the end {span:?}");
        assert!(text.is_char_boundary(span.bytes.start), "{span:?}");
        assert!(text.is_char_boundary(span.bytes.end), "{span:?}");
    }
    for pair in spans.windows(2) {
        assert!(pair[0].bytes.end <= pair[1].bytes.start, "{pair:?}");
    }
}

fn block(file: &str, text: &str) -> WireBlock {
    WireBlock {
        number: 1,
        file: file.to_string(),
        kind: "file".to_string(),
        first_line: String::new(),
        state: "shown".to_string(),
        reason: None,
        lines: (1, text.lines().count()),
        text: text.to_string(),
        version: "0".repeat(32),
        last_change: 0,
        finding: 0,
        unsaved: false,
        to_review: vec![],
        taken_out: vec![],
        brought: None,
        role: None,
    }
}

fn document(blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(WireDocument {
        name: "main".to_string(),
        list: 0,
        blocks,
    }))))
}

/// The runs of line `line` in a view of one block of `text` colored from the grammars.
fn runs_of_line(file: &str, text: &str, line: usize) -> Vec<Run> {
    let mut view = View::opening(None, Box::new(GrammarColors::new()), default_mapping());
    view.take(document(vec![block(file, text)]));
    view.take(Input::Resize { rows: 100 });
    match &view.frame().rows[line] {
        Row::Line { runs, .. } => runs.clone(),
        other => panic!("not a line: {other:?}"),
    }
}

fn run(text: &str, color: Color) -> Run {
    Run {
        text: text.to_string(),
        color,
    }
}

fn joined(runs: &[Run]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

#[test]
fn line_35_of_version_a_has_its_keyword_function_and_type_and_line_1_is_a_comment() {
    let spans = GrammarColors::new().color(A_PATH, VERSION_A);
    let line_35 = line_bytes(VERSION_A, 35);
    assert_eq!(
        &VERSION_A[line_35.clone()],
        "    fn now(&self) -> SystemTime {"
    );

    let color_of = |word| colors_of(&spans, word_bytes(VERSION_A, line_35.clone(), word));
    assert_eq!(color_of("fn"), [Color::Keyword; 2]);
    assert_eq!(color_of("now"), [Color::Definition; 3]);
    assert_eq!(color_of("SystemTime"), [Color::Type; 10]);
    let line_1 = line_bytes(VERSION_A, 1);
    assert!(VERSION_A[line_1.clone()].starts_with("//!"));
    assert!(
        colors_of(&spans, line_1)
            .iter()
            .all(|color| *color == Color::DocComment)
    );
}

#[test]
fn the_frame_of_version_a_has_those_colors_in_the_runs_of_line_35() {
    let core = TestCore::with_version_a();
    let mut view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(GrammarColors::new()),
        default_mapping(),
    );
    settle(&mut view, &core.watching_main(), WAIT).unwrap();
    view.take(Input::Resize { rows: 39 });

    let frame = view.frame();

    let Row::Line { line, runs, .. } = &frame.rows[35] else {
        panic!("not a line: {:?}", frame.rows[35]);
    };
    assert_eq!(*line, 35);
    assert!(runs.contains(&run("fn", Color::Keyword)), "{runs:?}");
    assert!(runs.contains(&run("now", Color::Definition)), "{runs:?}");
    assert!(runs.contains(&run("SystemTime", Color::Type)), "{runs:?}");
    let source: Vec<&str> = VERSION_A.lines().collect();
    for row in &frame.rows[1..] {
        if let Row::Line { line, runs, .. } = row {
            assert_eq!(joined(runs), source[line - 1]);
        }
    }
}

#[test]
fn toml_json_yaml_and_markdown_each_get_their_colors() {
    let colors = GrammarColors::new();

    let toml = "name = \"sorcerer-ide\"\n";
    let spans = colors.color("Cargo.toml", toml);
    assert!(word_has(toml, &spans, "name", Color::Property), "{spans:?}");
    assert!(
        word_has(toml, &spans, "\"sorcerer-ide\"", Color::Text),
        "{spans:?}"
    );

    let json = "{\"count\": 38, \"name\": \"fixed\"}\n";
    let spans = colors.color("package.json", json);
    assert!(word_has(json, &spans, "38", Color::Number), "{spans:?}");
    assert!(
        word_has(json, &spans, "\"fixed\"", Color::Text),
        "{spans:?}"
    );

    let yaml = "runs-on: macos\n";
    for file in ["ci.yml", "ci.yaml"] {
        let spans = colors.color(file, yaml);
        assert!(
            word_has(yaml, &spans, "runs-on", Color::Property),
            "{spans:?}"
        );
    }

    let markdown = "# Title\n\nSome words.\n";
    let spans = colors.color("README.md", markdown);
    assert!(
        word_has(markdown, &spans, "Title", Color::Heading),
        "{spans:?}"
    );
}

#[test]
fn a_file_of_no_known_kind_gives_no_spans() {
    assert!(
        GrammarColors::new()
            .color("LICENSE", "fn now() {}\n")
            .is_empty()
    );
}

#[test]
fn a_text_over_512_kib_gives_no_spans_and_one_of_512_kib_does() {
    let colors = GrammarColors::new();
    let of_length = |length: usize| format!("//{}", "x".repeat(length - 2));

    assert!(colors.color("src/big.rs", &of_length(524_289)).is_empty());
    assert!(!colors.color("src/big.rs", &of_length(524_288)).is_empty());
}

#[test]
fn a_text_that_does_not_parse_still_gives_spans() {
    let text = "fn now(&self -> {";

    let spans = GrammarColors::new().color("src/broken.rs", text);

    assert!(!spans.is_empty());
    assert_well_formed(text, &spans);
}

#[test]
fn spans_are_in_order_apart_and_on_character_boundaries_for_every_fixture() {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures");
    let colors = GrammarColors::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let file = name.strip_suffix(".txt").unwrap_or(&name).to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let spans = colors.color(&file, &text);
        assert!(!spans.is_empty(), "{name} has no color");
        assert_well_formed(&text, &spans);
        seen += 1;
    }
    assert!(seen >= 6, "only {seen} fixtures");
}

#[test]
fn spans_lie_on_character_boundaries_around_an_accent_and_an_emoji() {
    let text = "fn greet() -> &'static str {\n    \"café 🦀\"\n}\n";

    let spans = GrammarColors::new().color("src/greet.rs", text);

    assert_well_formed(text, &spans);
    assert!(
        word_has(text, &spans, "\"café 🦀\"", Color::Text),
        "{spans:?}"
    );
}

#[test]
fn a_capture_name_maps_by_its_longest_listed_start_of_whole_parts() {
    assert_eq!(color_of_capture("function"), Some(Color::Function));
    assert_eq!(color_of_capture("function.method"), Some(Color::Function));
    assert_eq!(color_of_capture("string"), Some(Color::Text));
    assert_eq!(
        color_of_capture("string.special.key"),
        Some(Color::Property)
    );
    assert_eq!(color_of_capture("string.special"), Some(Color::Text));
    assert_eq!(color_of_capture("text.title"), Some(Color::Heading));
    assert_eq!(color_of_capture("functional"), None);
    assert_eq!(color_of_capture("variable"), None);
}

/// Asserts what each word of a Rust text is, where the word stands first in it.
fn assert_words_are(text: &str, expected: &[(&str, Color)]) {
    let spans = GrammarColors::new().color("src/a.rs", text);

    assert_well_formed(text, &spans);
    for &(word, color) in expected {
        assert!(
            word_has(text, &spans, word, color),
            "{word} is not {color:?}: {spans:?}"
        );
    }
}

#[test]
fn rust_tells_control_flow_from_other_keywords() {
    assert_words_are(
        "impl Clock for Fixed { fn at() { match x { _ => return } } }",
        &[
            ("impl", Color::Keyword),
            ("for", Color::Keyword),
            ("match", Color::Control),
            ("return", Color::Control),
        ],
    );
    assert_words_are(
        "fn a() { for x in y {} }",
        &[("for", Color::Control), ("in", Color::Control)],
    );
}

#[test]
fn rust_tells_the_parts_of_a_path_apart() {
    assert_words_are(
        "use std::time::Duration;\nfn a() { Ordering::Less; Some(LONGEST); None }",
        &[
            ("std", Color::Module),
            ("time", Color::Module),
            ("Duration", Color::Type),
            ("Ordering", Color::Type),
            ("Less", Color::Variant),
            ("Some", Color::Variant),
            ("LONGEST", Color::Constant),
            ("None", Color::Variant),
        ],
    );
}

#[test]
fn rust_tells_a_definition_from_a_call_a_macro_and_a_parameter() {
    assert_words_are(
        "fn made(of: usize) { called(2); assert!(checked(self.held)); }",
        &[
            ("made", Color::Definition),
            ("of", Color::Parameter),
            ("usize", Color::BuiltInType),
            ("called", Color::Function),
            ("2", Color::Number),
            ("assert!", Color::Macro),
            ("checked", Color::Function),
        ],
    );
}

#[test]
fn a_function_that_is_not_closed_yet_is_still_a_definition() {
    assert_words_are(
        "pub fn begun(line: &Line) {\n    match line {\n",
        &[("fn", Color::Keyword), ("begun", Color::Definition)],
    );
}

#[test]
fn rust_tells_a_type_where_it_is_defined_from_one_that_is_used() {
    assert_words_are(
        "struct Made(Used);\nenum Either { Left }\ntrait Port { type Output; }\ntype Short = Made;",
        &[
            ("Made", Color::TypeDefinition),
            ("Used", Color::Type),
            ("Either", Color::TypeDefinition),
            ("Left", Color::Variant),
            ("Port", Color::TypeDefinition),
            ("Output", Color::TypeDefinition),
            ("Short", Color::TypeDefinition),
        ],
    );
}

#[test]
fn a_type_that_is_not_closed_yet_is_still_a_definition() {
    assert_words_are(
        "pub struct Begun {\n    held: Used,\n",
        &[("Begun", Color::TypeDefinition), ("Used", Color::Type)],
    );
}

#[test]
fn a_tab_before_a_colored_token_moves_the_run_and_not_the_color() {
    let text = "fn a() {\n/*é*/\tb();\n}\n";

    let runs = runs_of_line("src/a.rs", text, 2);

    assert_eq!(
        runs,
        [
            run("/*é*/", Color::Comment),
            run("   ", Color::Plain),
            run("b", Color::Function),
            run("(", Color::Punctuation),
            run(")", Color::Punctuation),
            run(";", Color::Punctuation),
        ]
    );
}

#[test]
fn a_line_ended_by_a_carriage_return_keeps_its_colors_and_drops_the_return() {
    let text = "fn a() {}\r\nfn b() {}\r\n";

    let first = runs_of_line("src/a.rs", text, 1);
    let second = runs_of_line("src/a.rs", text, 2);

    assert_eq!(first[0], run("fn", Color::Keyword));
    assert_eq!(first.last(), Some(&run("}", Color::Punctuation)));
    assert!(second.contains(&run("b", Color::Definition)), "{second:?}");
    assert_eq!(joined(&first), "fn a() {}");
    assert_eq!(joined(&second), "fn b() {}");
}

#[test]
fn an_accent_and_an_emoji_before_a_colored_token_leave_the_token_its_color() {
    let text = "/* é 🦀 */ fn now() {}\n";

    let runs = runs_of_line("src/a.rs", text, 1);

    assert_eq!(runs[0], run("/* é 🦀 */", Color::Comment));
    assert!(runs.contains(&run("fn", Color::Keyword)), "{runs:?}");
    assert!(runs.contains(&run("now", Color::Definition)), "{runs:?}");
    assert_eq!(joined(&runs), "/* é 🦀 */ fn now() {}");
}

/// Color that counts how often it is asked, and gives no spans.
struct CountingColors {
    asked: Arc<AtomicUsize>,
}

impl Colors for CountingColors {
    fn color(&self, _file: &str, _text: &str) -> Vec<Span> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }
}

#[test]
fn the_color_of_a_block_is_worked_out_once_for_a_version() {
    let asked = Arc::new(AtomicUsize::new(0));
    let colors = CountingColors {
        asked: Arc::clone(&asked),
    };
    let mut view = View::opening(None, Box::new(colors), default_mapping());
    view.take(document(vec![block(A_PATH, VERSION_A)]));
    view.take(Input::Resize { rows: 20 });

    let first = view.frame();
    let second = view.frame();
    view.take(document(vec![block(A_PATH, VERSION_A)]));

    assert_eq!(first, second);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// A view with 20 rows of `block` alone, colored by a [`CountingColors`], and the count: 1 once
/// the view is made for a block that is shown, and 0 for one with no text.
fn counting_view_of(block: WireBlock) -> (View, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let colors = CountingColors {
        asked: Arc::clone(&asked),
    };
    let mut view = View::opening(None, Box::new(colors), default_mapping());
    view.take(document(vec![block]));
    view.take(Input::Resize { rows: 20 });
    (view, asked)
}

/// The text of the row above the first block.
fn header_of(view: &View) -> String {
    match &view.frame().rows[0] {
        Row::Header { text, .. } => text.clone(),
        other => panic!("not a header: {other:?}"),
    }
}

fn pushed(push: Push) -> Input {
    Input::FromCore(Message::Push(push))
}

#[test]
fn the_echo_of_an_edit_colors_nothing() {
    let was = block("src/a.rs", "ab\n");
    let (mut view, asked) = counting_view_of(was.clone());
    let change = WireBlockChange {
        block: 1,
        number: 1,
        old: was.version.clone(),
        new: "1".repeat(32),
        finding: 0,
        author: "person".to_string(),
        edits: vec![WireEdit {
            range: (0, 0),
            text: "x".to_string(),
        }],
        lines: (1, 1),
    };
    let changed = Push::BlockChanged {
        document: "main".to_string(),
        change,
    };
    view.take(pushed(changed.clone()));
    assert_eq!(asked.load(Ordering::SeqCst), 2);

    view.take(pushed(changed));
    view.take(document(vec![WireBlock {
        text: "xab\n".to_string(),
        version: "1".repeat(32),
        last_change: 1,
        unsaved: true,
        ..was
    }]));

    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[test]
fn a_save_colors_nothing_and_the_header_loses_unsaved() {
    let unsaved = WireBlock {
        unsaved: true,
        ..block("src/a.rs", "ab\n")
    };
    let version = unsaved.version.clone();
    let (mut view, asked) = counting_view_of(unsaved);
    assert!(header_of(&view).ends_with("  unsaved"));

    view.take(pushed(Push::FileSaved {
        document: "main".to_string(),
        file: "src/a.rs".to_string(),
        version,
        author: "person".to_string(),
    }));

    assert_eq!(header_of(&view), "src/a.rs  lines 1-1");
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_block_with_another_version_is_colored() {
    let was = block("src/a.rs", "ab\n");
    let (mut view, asked) = counting_view_of(was.clone());

    view.take(document(vec![WireBlock {
        version: "1".repeat(32),
        ..was
    }]));

    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

/// A rename changes the language of a file and no version.
#[test]
fn a_block_of_a_renamed_file_is_colored() {
    let was = block("src/a.rs", "ab\n");
    let (mut view, asked) = counting_view_of(was.clone());

    view.take(document(vec![WireBlock {
        file: "src/a.toml".to_string(),
        ..was
    }]));

    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert_eq!(header_of(&view), "src/a.toml  lines 1-1");
}

/// A core that is started again may use a number anew for another part of the same file.
#[test]
fn a_block_of_other_lines_or_of_another_length_at_the_same_version_is_colored() {
    let was = block("src/a.rs", "ab\n");
    let (mut view, asked) = counting_view_of(was.clone());
    let lower_down = WireBlock {
        lines: (3, 3),
        ..was
    };

    view.take(document(vec![lower_down.clone()]));
    assert_eq!(asked.load(Ordering::SeqCst), 2);

    view.take(document(vec![WireBlock {
        text: "abc\n".to_string(),
        ..lower_down
    }]));
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}

/// An empty text has one line, and a block that was lost before this window had a text of it has
/// none, though all else about the two is the same.
#[test]
fn a_block_that_never_had_a_text_gets_its_line_when_an_empty_one_comes() {
    let empty = WireBlock {
        lines: (1, 1),
        ..block("src/a.rs", "")
    };
    let (mut view, asked) = counting_view_of(WireBlock {
        state: "lost".to_string(),
        ..empty.clone()
    });
    assert_eq!(view.frame().rows.len(), 1);

    view.take(document(vec![empty]));

    assert_eq!(view.frame().rows.len(), 2);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

// --- Colors carried over an edit -----------------------------------------------------------------

/// Every text of at most 3 of these characters. `é` and `è` have their first byte in common, and `é` and
/// `©` their last.
fn small_texts() -> Vec<String> {
    let one_longer = |texts: &Vec<String>| -> Vec<String> {
        let longer =
            |text: &String| ['a', 'é', 'è', '©', '€', '😀'].map(|last| format!("{text}{last}"));
        texts.iter().flat_map(longer).collect()
    };
    let of_each_length =
        std::iter::successors(Some(vec![String::new()]), |texts| Some(one_longer(texts)));
    of_each_length.take(4).flatten().collect()
}

/// Every way to color `text`: cut at any of its character boundaries, with any of the pieces plain.
fn every_coloring_of(text: &str) -> Vec<Vec<Span>> {
    let Some((last, _)) = text.char_indices().last() else {
        return vec![vec![]];
    };
    let ways = every_coloring_of(&text[..last]);
    let with_the_last = |way: &Vec<Span>| {
        let span = |start| Span {
            bytes: start..text.len(),
            color: Color::Keyword,
        };
        let on_its_own = [way.as_slice(), &[span(last)]].concat();
        let joined = way.split_last().filter(|(end, _)| end.bytes.end == last);
        let joined = joined.map(|(end, before)| [before, &[span(end.bytes.start)]].concat());
        [Some(way.clone()), Some(on_its_own), joined]
    };
    ways.iter().flat_map(with_the_last).flatten().collect()
}

/// Every edit is among these, as every small text is made from every other.
#[test]
fn carried_spans_stay_inside_the_text() {
    let texts = small_texts();
    for old in &texts {
        let colorings = every_coloring_of(old);
        for new in &texts {
            let (replaced, new_length) = replaced_stretch(old, new);
            for spans in &colorings {
                let carried = carried(spans, replaced.clone(), new_length);
                assert_well_formed(new, &carried);
            }
        }
    }
}

#[test]
fn what_is_replaced_is_whole_characters_and_the_rest_is_in_both_texts() {
    let texts = small_texts();
    for (old, new) in texts
        .iter()
        .flat_map(|old| texts.iter().map(move |new| (old, new)))
    {
        let (replaced, new_length) = replaced_stretch(old, new);
        // Taking a part of a text fails where it cuts a character.
        let put_in = &new[replaced.start..replaced.start + new_length];
        let made = [&old[..replaced.start], put_in, &old[replaced.end..]].concat();
        assert_eq!(&made, new, "from {old}");
    }
}

#[test]
fn the_stretch_that_is_replaced_is_the_smallest() {
    for (old, new, expected) in [
        ("fn at()", "fn xat()", (3..3, 1)),
        ("fn xat()", "fn at()", (3..4, 0)),
        ("fn at()", "fn at()", (7..7, 0)),
        ("", "fn", (0..0, 2)),
        ("aa", "aaa", (2..2, 1)),
        ("aaa", "aa", (2..3, 0)),
        ("aéb", "aèb", (1..3, 2)),
        ("aéb", "a©b", (1..3, 2)),
    ] {
        assert_eq!(replaced_stretch(old, new), expected, "{old} to {new}");
    }
}

#[test]
fn a_span_that_an_edit_touches_is_plain_and_the_others_keep_their_text() {
    // `fn at`, with `XYZ` in the place of the `a`.
    let spans = [
        colored_as(0..2, Color::Keyword),
        colored_as(3..5, Color::Function),
        colored_as(5..6, Color::Punctuation),
    ];

    assert_eq!(
        carried(&spans, 3..4, 3),
        [
            colored_as(0..2, Color::Keyword),
            colored_as(7..8, Color::Punctuation),
        ]
    );
}

/// A comment of 10 bytes.
#[test]
fn a_span_keeps_its_color_over_an_edit_inside_it_or_at_its_end() {
    let comment = [colored_as(5..15, Color::Comment)];
    let left_of_it = |replaced, new_length| {
        let left = carried(&comment, replaced, new_length);
        left.first().map(|span| span.bytes.clone())
    };

    assert_eq!(left_of_it(6..6, 1), Some(5..16));
    assert_eq!(left_of_it(6..14, 0), Some(5..7));
    assert_eq!(left_of_it(8..10, 5), Some(5..18));
    // A letter typed at its end, an `é`, the last letter replaced and the last letter deleted.
    assert_eq!(left_of_it(15..15, 1), Some(5..16));
    assert_eq!(left_of_it(15..15, 2), Some(5..17));
    assert_eq!(left_of_it(13..15, 1), Some(5..14));
    assert_eq!(left_of_it(14..15, 0), Some(5..14));
    // Typed where it starts, it only moves.
    assert_eq!(left_of_it(5..5, 1), Some(6..16));
    // From its start, over an end of it, and all of it deleted.
    for touched in [5..7, 3..7, 13..17, 5..15] {
        assert_eq!(left_of_it(touched.clone(), 0), None, "{touched:?}");
    }
}

#[test]
fn where_two_spans_meet_the_one_before_takes_what_is_typed() {
    let spans = [
        colored_as(0..5, Color::Comment),
        colored_as(5..8, Color::Keyword),
    ];

    assert_eq!(
        carried(&spans, 5..5, 1),
        [
            colored_as(0..6, Color::Comment),
            colored_as(6..9, Color::Keyword),
        ]
    );
}

#[test]
fn a_span_that_is_deleted_whole_is_gone() {
    let spans = [
        colored_as(0..2, Color::Keyword),
        colored_as(3..4, Color::Function),
        colored_as(4..6, Color::Punctuation),
    ];

    assert_eq!(
        carried(&spans, 3..4, 0),
        [
            colored_as(0..2, Color::Keyword),
            colored_as(3..5, Color::Punctuation),
        ]
    );
}

fn colored_as(bytes: Range<usize>, color: Color) -> Span {
    Span { bytes, color }
}

// --- Colors owed ---------------------------------------------------------------------------------

/// A line of 10 bytes with its line end. Each `fn` is colored in the tests.
const LINE: &str = "fn a() {}\n";

/// 20 KiB: 2,048 lines.
fn long_text() -> String {
    LINE.repeat(2048)
}

/// The colors of every `fn` in `text`.
fn keywords_of(text: &str) -> Vec<Span> {
    text.match_indices("fn")
        .map(|(at, word)| colored_as(at..at + word.len(), Color::Keyword))
        .collect()
}

fn colored(view: &View, version: &str, spans: Vec<Span>) -> Input {
    Input::Colored(Colored {
        block: 1,
        version: version.to_string(),
        file: "src/a.rs".to_string(),
        lines: view.blocks()[0].lines,
        spans,
    })
}

/// The answer to `owed`: each `fn` of its text.
fn answer_to(owed: &ColorsOwed) -> Input {
    answer_with(owed, keywords_of(&owed.text))
}

/// An answer to `owed` that gives `spans`.
fn answer_with(owed: &ColorsOwed, spans: Vec<Span>) -> Input {
    Input::Colored(Colored {
        block: owed.block,
        version: owed.version.clone(),
        file: owed.file.clone(),
        lines: owed.lines,
        spans,
    })
}

/// The colors the view asks for now, all it asks of the window.
fn colors_asked(view: &mut View) -> Vec<ColorsOwed> {
    std::iter::from_fn(|| view.next_effect())
        .map(|effect| match effect {
            Effect::ColorBlock(owed) => owed,
            other => panic!("not colors: {other:?}"),
        })
        .collect()
}

/// The colors the view asks for now, of one block.
fn colors_owed(view: &mut View) -> ColorsOwed {
    match colors_asked(view).as_slice() {
        [owed] => owed.clone(),
        others => panic!("{} blocks are to be colored", others.len()),
    }
}

/// A view of `text` as block 1, a long one that has its colors.
fn colored_view_of(text: &str) -> (View, Arc<AtomicUsize>) {
    let (mut view, asked) = counting_view_of(block("src/a.rs", text));
    let owed = colors_owed(&mut view);
    view.take(answer_to(&owed));
    (view, asked)
}

/// Every colored run in the window, as `line: text`.
fn colored_runs(view: &View) -> Vec<String> {
    let mut colored = Vec::new();
    for row in view.frame().rows {
        if let Row::Line { line, runs, .. } = row {
            let runs = runs.iter().filter(|run| run.color != Color::Plain);
            colored.extend(runs.map(|run| format!("{line}: {}", run.text)));
        }
    }
    colored
}

/// The `fn` of each of the lines 1 to 19, which 20 rows show below the header, but for `plain`.
fn a_keyword_in_each_line_but(plain: &[usize]) -> Vec<String> {
    let lines = (1..20).filter(|line| !plain.contains(line));
    lines.map(|line| format!("{line}: fn")).collect()
}

fn changed(change: WireBlockChange) -> Input {
    pushed(Push::BlockChanged {
        document: "main".to_string(),
        change,
    })
}

#[test]
fn a_letter_in_a_long_block_is_shown_before_its_colors() {
    let (mut view, asked) = colored_view_of(&long_text());
    put_the_head_at(&mut view, 13);
    press(&mut view, "i x");
    assert!(view.next_request().is_some());

    view.take(typed(vec![change(1, 13, "x")]));

    assert_eq!(colored_runs(&view), a_keyword_in_each_line_but(&[]));
    let Row::Line { runs, .. } = &view.frame().rows[2] else {
        panic!("row 2 is line 2");
    };
    assert_eq!(joined(runs), "fn xa() {}");
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    let owed = colors_owed(&mut view);
    assert_eq!((owed.block, owed.version.as_str()), (1, &*version(1)));
    assert_eq!(owed.file, "src/a.rs");
    assert_eq!(owed.text, view.blocks()[0].text);
}

#[test]
fn colors_for_an_older_version_are_dropped() {
    let (mut view, _) = colored_view_of(&long_text());
    view.take(changed(replacing(1, (0, 1), "x")));
    let first = colors_owed(&mut view);
    view.take(changed(change(2, 2, "y")));
    let carried = colored_runs(&view);
    assert_eq!(carried, a_keyword_in_each_line_but(&[1]));

    view.take(colored(&view, &first.version, vec![]));

    assert_eq!(colored_runs(&view), carried);
    let second = colors_owed(&mut view);
    view.take(colored(
        &view,
        &second.version,
        vec![colored_as(0..3, Color::Type)],
    ));
    assert_eq!(colored_runs(&view), ["1: xny"]);
}

/// The color can be wrong for a moment, as when a quote typed in a string ends it. The answer puts it right.
#[test]
fn an_edit_inside_or_at_the_end_of_a_comment_of_a_long_block_leaves_it_in_one_color() {
    let comment = "// some words here";
    let end = comment.len();
    let text = format!("{comment}\n{}", long_text());
    for (edited, expected) in [
        (change(1, 5, "x"), "// soxme words here"),
        (change(1, 5, "é"), "// soéme words here"),
        (replacing(1, (4, 9), ""), "// sords here"),
        (change(1, end, "x"), "// some words herex"),
        (change(1, end, "é"), "// some words hereé"),
        (replacing(1, (end - 1, end), ""), "// some words her"),
    ] {
        let (mut view, _) = counting_view_of(block("src/a.rs", &text));
        let of_the_comment = colored_as(0..end, Color::Comment);
        let spans = [vec![of_the_comment], keywords_of(&text)].concat();
        view.take(colored(&view, &version(0), spans));

        view.take(changed(edited));

        let Row::Line { runs, .. } = &view.frame().rows[1] else {
            panic!("row 1 is line 1");
        };
        assert_eq!(runs, &[run(expected, Color::Comment)]);
        assert_eq!(colored_runs(&view)[1], "2: fn", "{expected}");
    }
}

#[test]
fn a_new_long_block_is_plain_until_colored() {
    let (mut view, asked) = counting_view_of(block("src/a.rs", &long_text()));

    assert_eq!(view.frame().rows.len(), 20);
    assert!(colored_runs(&view).is_empty());
    let owed = colors_owed(&mut view);
    assert_eq!(owed.text, long_text());

    view.take(answer_to(&owed));

    assert_eq!(colored_runs(&view), a_keyword_in_each_line_but(&[]));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
    assert_eq!(view.next_effect(), None);
}

#[test]
fn a_short_block_is_colored_at_once() {
    let (mut view, asked) = counting_view_of(block(A_PATH, VERSION_A));

    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert_eq!(view.next_effect(), None);
}

/// Nobody asks for the colors of a short block, and an answer that names one is not taken: this is the
/// guard that keeps the colors it was given at once.
#[test]
fn a_short_block_takes_no_colors_from_outside() {
    let mut view = View::opening(None, Box::new(GrammarColors::new()), default_mapping());
    view.take(document(vec![block("src/a.rs", LINE)]));
    view.take(Input::Resize { rows: 20 });
    let at_once = colored_runs(&view);
    assert!(!at_once.is_empty());

    view.take(colored(&view, &version(0), vec![]));

    assert_eq!(colored_runs(&view), at_once);
}

#[test]
fn a_block_of_16_kib_is_a_long_one() {
    for (length, at_once, owed) in [(16 * 1024 - 1, 1, 0), (16 * 1024, 0, 1)] {
        let (mut view, asked) = counting_view_of(block("src/a.rs", &"x".repeat(length)));

        assert_eq!(asked.load(Ordering::SeqCst), at_once, "{length}");
        assert_eq!(colors_asked(&mut view).len(), owed, "{length}");
    }
}

#[test]
fn each_long_block_is_asked_for_and_answered_by_itself() {
    let below = WireBlock {
        number: 2,
        ..block("src/b.rs", &long_text())
    };
    let (mut view, _) = counting_view_of(block("src/a.rs", &long_text()));
    view.take(document(vec![block("src/a.rs", &long_text()), below]));

    let owed = colors_asked(&mut view);
    let blocks: Vec<u64> = owed.iter().map(|owed| owed.block).collect();
    assert_eq!(blocks, [1, 2]);

    // Both are at the same version.
    view.take(answer_with(&owed[1], keywords_of(LINE)));
    assert!(colored_runs(&view).is_empty());
    view.take(Input::Wheel { rows: 2_049 });
    assert_eq!(colored_runs(&view), ["1: fn"]);
}

/// A person types in line 10 while an agent changes line 2.
#[test]
fn two_edits_far_apart_leave_the_colors_between_them() {
    let (mut view, _) = colored_view_of(&long_text());

    view.take(changed(replacing(1, (90, 91), "x")));
    view.take(changed(replacing(2, (10, 11), "u")));

    assert_eq!(colored_runs(&view), a_keyword_in_each_line_but(&[2, 10]));
    // Only the newest text is to be colored.
    let owed = colors_owed(&mut view);
    assert_eq!(owed.version, version(2));

    view.take(colored(
        &view,
        &version(2),
        vec![colored_as(0..2, Color::Type)],
    ));
    assert_eq!(colored_runs(&view), ["1: fn"]);

    // The next edit is asked for again.
    view.take(changed(change(3, 5, "x")));
    assert_eq!(colors_owed(&mut view).version, version(3));
}

/// What was asked and not answered is still owed.
#[test]
fn a_text_that_was_asked_for_and_not_answered_leaves_the_next_to_be_asked_for_once() {
    let (mut view, _) = colored_view_of(&long_text());

    view.take(changed(change(1, 95, "x")));
    colors_owed(&mut view);
    view.take(changed(change(2, 13, "é")));

    let owed = colors_owed(&mut view);
    assert_eq!(owed.version, version(2));
    assert_eq!(owed.text, view.blocks()[0].text);
    assert_eq!(view.next_effect(), None);
}

#[test]
fn colors_that_do_not_fit_the_text_are_dropped() {
    let text = format!("é{}", long_text());
    let end = text.len();
    let keyword = |bytes| colored_as(bytes, Color::Keyword);
    let backwards = Range { start: 12, end: 4 };
    for spans in [
        vec![keyword(end - 1..end + 1)],
        vec![keyword(end + 5..end + 9)],
        vec![keyword(1..4)],
        vec![keyword(0..1)],
        vec![keyword(12..14), keyword(2..4)],
        vec![keyword(2..6), keyword(5..8)],
        vec![keyword(backwards)],
    ] {
        let (mut view, _) = colored_view_of(&text);
        let before = view.frame();

        view.take(colored(&view, &version(0), spans.clone()));

        assert_eq!(view.frame(), before, "{spans:?}");
        view.take(changed(change(1, 0, "x")));
        view.take(Input::Wheel { rows: 100_000 });
        assert_eq!(view.frame().rows.len(), 20, "{spans:?}");
    }
}

/// A rename changes the language of a file and no version, so the answer for the old name can still come.
#[test]
fn the_colors_of_a_renamed_file_are_owed_again() {
    let text = long_text();
    let (mut view, _) = counting_view_of(block("src/a.rs", &text));
    colors_owed(&mut view);

    view.take(document(vec![block("src/a.toml", &text)]));

    let owed = colors_owed(&mut view);
    assert_eq!(owed.file, "src/a.toml");
    assert_eq!(owed.text, text);
    view.take(answer_to(&owed));
    assert_eq!(colored_runs(&view), a_keyword_in_each_line_but(&[]));
}

#[test]
fn an_answer_for_a_file_s_old_name_is_dropped_after_a_rename() {
    let text = long_text();
    let (mut view, _) = counting_view_of(block("src/a.rs", &text));
    let of_the_old_name = colors_owed(&mut view);
    view.take(document(vec![block("src/a.toml", &text)]));
    let of_the_new_name = colors_owed(&mut view);
    assert_eq!(of_the_old_name.version, of_the_new_name.version);

    view.take(answer_to(&of_the_old_name));
    assert!(colored_runs(&view).is_empty());

    // It does not take the place of the right colors either, if it comes after them.
    let right = vec![colored_as(3..4, Color::Property)];
    view.take(answer_with(&of_the_new_name, right));
    view.take(answer_to(&of_the_old_name));
    assert_eq!(colored_runs(&view), ["1: a"]);
}

/// A core that is started again may use a number and a version anew for another part of the same file.
/// The spans of the old part fit the new one, as the lines of this text are all the same.
#[test]
fn an_answer_for_other_lines_at_the_same_version_is_dropped() {
    let text = long_text();
    let (mut view, _) = counting_view_of(block("src/a.rs", &text));
    let of_the_old_part = colors_owed(&mut view);
    view.take(document(vec![WireBlock {
        lines: (3, 2050),
        ..block("src/a.rs", &text)
    }]));
    let of_the_new_part = colors_owed(&mut view);
    assert_eq!(of_the_old_part.version, of_the_new_part.version);

    view.take(answer_to(&of_the_old_part));
    assert!(colored_runs(&view).is_empty());

    // It does not take the place of the right colors either, if it comes after them.
    view.take(answer_to(&of_the_new_part));
    let right = colored_runs(&view);
    assert_eq!(right.first().map(String::as_str), Some("3: fn"));
    let wrong = vec![colored_as(3..4, Color::Property)];
    view.take(answer_with(&of_the_old_part, wrong));
    assert_eq!(colored_runs(&view), right);
}

#[test]
fn a_block_can_grow_long_and_get_short_while_colors_are_owed() {
    let short = LINE.repeat(1600);
    let added = LINE.repeat(100);
    let grown = short.len() + added.len();
    let (mut view, asked) = counting_view_of(block("src/a.rs", &short));

    view.take(changed(change(1, 20, &added)));
    let owed = colors_owed(&mut view);
    assert_eq!(owed.text, view.blocks()[0].text);
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    view.take(changed(replacing(2, (0, grown - 10), "")));
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    assert_eq!(view.next_effect(), None);
    view.take(colored(&view, &version(1), keywords_of(LINE)));
    assert!(colored_runs(&view).is_empty());

    view.take(changed(change(3, 0, &long_text())));
    let owed = colors_owed(&mut view);
    assert_eq!(owed.text, view.blocks()[0].text);
    view.take(answer_to(&owed));
    assert_eq!(colored_runs(&view).len(), 19);
}

/// A block that is out of date keeps its text, its version and its colors.
#[test]
fn a_block_that_is_out_of_date_still_takes_the_colors_of_its_text() {
    for state in ["lost", "unreadable"] {
        let (mut view, _) = colored_view_of(&long_text());
        view.take(changed(replacing(1, (0, 1), "x")));
        let owed = colors_owed(&mut view);

        view.take(document(vec![WireBlock {
            state: state.to_string(),
            version: String::new(),
            last_change: 5,
            ..block("src/a.rs", "")
        }]));

        let carried = a_keyword_in_each_line_but(&[1]);
        assert_eq!(colored_runs(&view), carried, "{state}");
        assert_eq!(view.next_effect(), None, "{state}");
        view.take(answer_with(&owed, vec![colored_as(0..2, Color::Keyword)]));
        assert_eq!(colored_runs(&view), ["1: xn"], "{state}");
    }
}
