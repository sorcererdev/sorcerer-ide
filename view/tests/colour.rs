//! Syntax colour from the grammars' own highlight queries: what each stretch of a file is, and
//! how those stretches land on the runs of a frame. Version A of `fixed_clock.rs` is the example.

mod support;

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use sorcerer_ide::protocol::messages::{
    Answer, Message, Push, Reply, WireBlock, WireBlockChange, WireDocument, WireEdit,
};
use sorcerer_ide_view::colour::capture_names::colour_of_capture;
use sorcerer_ide_view::colour::colours::{Colour, Colours, Span};
use sorcerer_ide_view::colour::grammar_colours::GrammarColours;
use sorcerer_ide_view::frame::{Row, Run};
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::keys::built_in::default_mapping;
use sorcerer_ide_view::link::settle::settle;
use sorcerer_ide_view::view::View;
use support::{A_PATH, TestCore, VERSION_A};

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

/// The colour of each byte of `bytes`: the span that holds it, or `Plain`.
fn colours_of(spans: &[Span], bytes: Range<usize>) -> Vec<Colour> {
    bytes
        .map(|byte| {
            spans
                .iter()
                .find(|span| span.bytes.contains(&byte))
                .map_or(Colour::Plain, |span| span.colour)
        })
        .collect()
}

/// Whether every byte of `word`, the first one in `text`, has `colour`.
fn word_has(text: &str, spans: &[Span], word: &str, colour: Colour) -> bool {
    let bytes = word_bytes(text, 0..text.len(), word);
    colours_of(spans, bytes).iter().all(|each| *each == colour)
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
        unsaved: false,
    }
}

fn document(blocks: Vec<WireBlock>) -> Input {
    Input::FromCore(Message::Reply(Reply::Ok(Answer::Document(WireDocument {
        name: "main".to_string(),
        blocks,
    }))))
}

/// The runs of line `line` in a view of one block of `text` coloured from the grammars.
fn runs_of_line(file: &str, text: &str, line: usize) -> Vec<Run> {
    let mut view = View::opening(None, Box::new(GrammarColours::new()), default_mapping());
    view.take(document(vec![block(file, text)]));
    view.take(Input::Resize { rows: 100 });
    match &view.frame().rows[line] {
        Row::Line { runs, .. } => runs.clone(),
        other => panic!("not a line: {other:?}"),
    }
}

fn run(text: &str, colour: Colour) -> Run {
    Run {
        text: text.to_string(),
        colour,
    }
}

fn joined(runs: &[Run]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

#[test]
fn line_35_of_version_a_has_its_keyword_function_and_type_and_line_1_is_a_comment() {
    let spans = GrammarColours::new().colour(A_PATH, VERSION_A);
    let line_35 = line_bytes(VERSION_A, 35);
    assert_eq!(
        &VERSION_A[line_35.clone()],
        "    fn now(&self) -> SystemTime {"
    );

    let colour_of = |word| colours_of(&spans, word_bytes(VERSION_A, line_35.clone(), word));
    assert_eq!(colour_of("fn"), [Colour::Keyword; 2]);
    assert_eq!(colour_of("now"), [Colour::Function; 3]);
    assert_eq!(colour_of("SystemTime"), [Colour::Type; 10]);
    let line_1 = line_bytes(VERSION_A, 1);
    assert!(VERSION_A[line_1.clone()].starts_with("//!"));
    assert!(
        colours_of(&spans, line_1)
            .iter()
            .all(|colour| *colour == Colour::Comment)
    );
}

#[test]
fn the_frame_of_version_a_has_those_colours_in_the_runs_of_line_35() {
    let core = TestCore::with_version_a();
    let mut view = View::opening(
        Some(A_PATH.to_string()),
        Box::new(GrammarColours::new()),
        default_mapping(),
    );
    settle(&mut view, &core.watching_main(), WAIT).unwrap();
    view.take(Input::Resize { rows: 39 });

    let frame = view.frame();

    let Row::Line { line, runs, .. } = &frame.rows[35] else {
        panic!("not a line: {:?}", frame.rows[35]);
    };
    assert_eq!(*line, 35);
    assert!(runs.contains(&run("fn", Colour::Keyword)), "{runs:?}");
    assert!(runs.contains(&run("now", Colour::Function)), "{runs:?}");
    assert!(runs.contains(&run("SystemTime", Colour::Type)), "{runs:?}");
    let source: Vec<&str> = VERSION_A.lines().collect();
    for row in &frame.rows[1..] {
        if let Row::Line { line, runs, .. } = row {
            assert_eq!(joined(runs), source[line - 1]);
        }
    }
}

#[test]
fn toml_json_yaml_and_markdown_each_get_their_colours() {
    let colours = GrammarColours::new();

    let toml = "name = \"sorcerer-ide\"\n";
    let spans = colours.colour("Cargo.toml", toml);
    assert!(
        word_has(toml, &spans, "name", Colour::Property),
        "{spans:?}"
    );
    assert!(
        word_has(toml, &spans, "\"sorcerer-ide\"", Colour::Text),
        "{spans:?}"
    );

    let json = "{\"count\": 38, \"name\": \"fixed\"}\n";
    let spans = colours.colour("package.json", json);
    assert!(word_has(json, &spans, "38", Colour::Number), "{spans:?}");
    assert!(
        word_has(json, &spans, "\"fixed\"", Colour::Text),
        "{spans:?}"
    );

    let yaml = "runs-on: macos\n";
    for file in ["ci.yml", "ci.yaml"] {
        let spans = colours.colour(file, yaml);
        assert!(
            word_has(yaml, &spans, "runs-on", Colour::Property),
            "{spans:?}"
        );
    }

    let markdown = "# Title\n\nSome words.\n";
    let spans = colours.colour("README.md", markdown);
    assert!(
        word_has(markdown, &spans, "Title", Colour::Heading),
        "{spans:?}"
    );
}

#[test]
fn a_file_of_no_known_kind_gives_no_spans() {
    assert!(
        GrammarColours::new()
            .colour("LICENSE", "fn now() {}\n")
            .is_empty()
    );
}

#[test]
fn a_text_over_512_kib_gives_no_spans_and_one_of_512_kib_does() {
    let colours = GrammarColours::new();
    let of_length = |length: usize| format!("//{}", "x".repeat(length - 2));

    assert!(colours.colour("src/big.rs", &of_length(524_289)).is_empty());
    assert!(!colours.colour("src/big.rs", &of_length(524_288)).is_empty());
}

#[test]
fn a_text_that_does_not_parse_still_gives_spans() {
    let text = "fn now(&self -> {";

    let spans = GrammarColours::new().colour("src/broken.rs", text);

    assert!(!spans.is_empty());
    assert_well_formed(text, &spans);
}

#[test]
fn spans_are_in_order_apart_and_on_character_boundaries_for_every_fixture() {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/fixtures");
    let colours = GrammarColours::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(fixtures).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let file = name.strip_suffix(".txt").unwrap_or(&name).to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let spans = colours.colour(&file, &text);
        assert!(!spans.is_empty(), "{name} has no colour");
        assert_well_formed(&text, &spans);
        seen += 1;
    }
    assert!(seen >= 6, "only {seen} fixtures");
}

#[test]
fn spans_lie_on_character_boundaries_around_an_accent_and_an_emoji() {
    let text = "fn greet() -> &'static str {\n    \"café 🦀\"\n}\n";

    let spans = GrammarColours::new().colour("src/greet.rs", text);

    assert_well_formed(text, &spans);
    assert!(
        word_has(text, &spans, "\"café 🦀\"", Colour::Text),
        "{spans:?}"
    );
}

#[test]
fn a_capture_name_maps_by_its_longest_listed_start_of_whole_parts() {
    assert_eq!(colour_of_capture("function"), Some(Colour::Function));
    assert_eq!(colour_of_capture("function.method"), Some(Colour::Function));
    assert_eq!(colour_of_capture("string"), Some(Colour::Text));
    assert_eq!(
        colour_of_capture("string.special.key"),
        Some(Colour::Property)
    );
    assert_eq!(colour_of_capture("string.special"), Some(Colour::Text));
    assert_eq!(colour_of_capture("text.title"), Some(Colour::Heading));
    assert_eq!(colour_of_capture("functional"), None);
    assert_eq!(colour_of_capture("variable.parameter"), None);
}

#[test]
fn a_tab_before_a_coloured_token_moves_the_run_and_not_the_colour() {
    let text = "fn a() {\n/*é*/\tb();\n}\n";

    let runs = runs_of_line("src/a.rs", text, 2);

    assert_eq!(
        runs,
        [
            run("/*é*/", Colour::Comment),
            run("   ", Colour::Plain),
            run("b", Colour::Function),
            run("(", Colour::Punctuation),
            run(")", Colour::Punctuation),
            run(";", Colour::Punctuation),
        ]
    );
}

#[test]
fn a_line_ended_by_a_carriage_return_keeps_its_colours_and_drops_the_return() {
    let text = "fn a() {}\r\nfn b() {}\r\n";

    let first = runs_of_line("src/a.rs", text, 1);
    let second = runs_of_line("src/a.rs", text, 2);

    assert_eq!(first[0], run("fn", Colour::Keyword));
    assert_eq!(first.last(), Some(&run("}", Colour::Punctuation)));
    assert!(second.contains(&run("b", Colour::Function)), "{second:?}");
    assert_eq!(joined(&first), "fn a() {}");
    assert_eq!(joined(&second), "fn b() {}");
}

#[test]
fn an_accent_and_an_emoji_before_a_coloured_token_leave_the_token_its_colour() {
    let text = "/* é 🦀 */ fn now() {}\n";

    let runs = runs_of_line("src/a.rs", text, 1);

    assert_eq!(runs[0], run("/* é 🦀 */", Colour::Comment));
    assert!(runs.contains(&run("fn", Colour::Keyword)), "{runs:?}");
    assert!(runs.contains(&run("now", Colour::Function)), "{runs:?}");
    assert_eq!(joined(&runs), "/* é 🦀 */ fn now() {}");
}

/// Colour that counts how often it is asked, and gives no spans.
struct CountingColours {
    asked: Arc<AtomicUsize>,
}

impl Colours for CountingColours {
    fn colour(&self, _file: &str, _text: &str) -> Vec<Span> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }
}

#[test]
fn the_colour_of_a_block_is_worked_out_once_for_a_version() {
    let asked = Arc::new(AtomicUsize::new(0));
    let colours = CountingColours {
        asked: Arc::clone(&asked),
    };
    let mut view = View::opening(None, Box::new(colours), default_mapping());
    view.take(document(vec![block(A_PATH, VERSION_A)]));
    view.take(Input::Resize { rows: 20 });

    let first = view.frame();
    let second = view.frame();
    view.take(document(vec![block(A_PATH, VERSION_A)]));

    assert_eq!(first, second);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

/// A view with 20 rows of `block` alone, coloured by a [`CountingColours`], and the count: 1 once
/// the view is made.
fn counting_view_of(block: WireBlock) -> (View, Arc<AtomicUsize>) {
    let asked = Arc::new(AtomicUsize::new(0));
    let colours = CountingColours {
        asked: Arc::clone(&asked),
    };
    let mut view = View::opening(None, Box::new(colours), default_mapping());
    view.take(document(vec![block]));
    view.take(Input::Resize { rows: 20 });
    (view, asked)
}

/// The text of the row above the first block.
fn header_of(view: &View) -> String {
    match &view.frame().rows[0] {
        Row::Header { text } => text.clone(),
        other => panic!("not a header: {other:?}"),
    }
}

fn pushed(push: Push) -> Input {
    Input::FromCore(Message::Push(push))
}

#[test]
fn the_echo_of_an_edit_colours_nothing() {
    let was = block("src/a.rs", "ab\n");
    let (mut view, asked) = counting_view_of(was.clone());
    let change = WireBlockChange {
        block: 1,
        number: 1,
        old: was.version.clone(),
        new: "1".repeat(32),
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
fn a_save_colours_nothing_and_the_header_loses_unsaved() {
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
fn a_block_with_another_version_is_coloured() {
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
fn a_block_of_a_renamed_file_is_coloured() {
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
fn a_block_of_other_lines_or_of_another_length_at_the_same_version_is_coloured() {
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
