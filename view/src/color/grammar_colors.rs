//! Color from the grammars: each language's own highlight query, run by `tree-sitter-highlight`.

use std::sync::OnceLock;

use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

use crate::color::capture_names::color_of_capture;
use crate::color::colors::{Color, Colors, Span};
use crate::color::language_of_file::{Language, language_of_file};

/// The longest text colored: 512 KiB, or 524,288 bytes. A longer one is left plain, so that one
/// huge file cannot hold up the view.
const LONGEST_TEXT: usize = 512 * 1024;

/// Our own rules for Rust, read after the grammar's: enum values, modules, control flow, operators, and
/// functions and types where they are defined.
const MORE_OF_RUST: &str = include_str!("rust_highlights.scm");

/// Color from each language's own highlight query. The language is chosen by the file's ending
/// (`rs`, `toml`, `json`, `md`, `yml`, `yaml`); a file of any other kind, or a text over 512 KiB,
/// gives no spans. Where captures nest, the innermost listed one wins. Each grammar's query is
/// compiled the first time a file of its language is colored.
///
/// In line 35 of version A of `fixed_clock.rs`, `    fn now(&self) -> SystemTime {`, the
/// keyword `fn` is bytes 4 to 6 of the line:
///
/// ```
/// use sorcerer_ide_view::color::{Color, Colors, GrammarColors};
/// let line = "    fn now(&self) -> SystemTime {";
/// let spans = GrammarColors::new().color("src/platform/adapters/fixed_clock.rs", line);
/// assert_eq!(spans[0].bytes, 4..6);
/// assert_eq!(spans[0].color, Color::Keyword);
/// ```
#[derive(Default)]
pub struct GrammarColors {
    rust: OnceLock<Grammar>,
    toml: OnceLock<Grammar>,
    json: OnceLock<Grammar>,
    markdown: OnceLock<Grammar>,
    yaml: OnceLock<Grammar>,
}

impl GrammarColors {
    /// Color with no query compiled yet.
    pub fn new() -> GrammarColors {
        GrammarColors::default()
    }

    fn grammar(&self, language: Language) -> &Grammar {
        let compiled = match language {
            Language::Rust => &self.rust,
            Language::Toml => &self.toml,
            Language::Json => &self.json,
            Language::Markdown => &self.markdown,
            Language::Yaml => &self.yaml,
        };
        compiled.get_or_init(|| Grammar::of(language))
    }
}

impl Colors for GrammarColors {
    fn color(&self, file: &str, text: &str) -> Vec<Span> {
        match language_of_file(file) {
            Some(language) if text.len() <= LONGEST_TEXT => self.grammar(language).spans_of(text),
            _ => Vec::new(),
        }
    }
}

/// One language's compiled highlight query, and the color of each capture name it was told to
/// report, in the order of those names.
struct Grammar {
    query: HighlightConfiguration,
    colors: Vec<Color>,
}

impl Grammar {
    /// The grammar of `language`, told to report only the capture names that have a color.
    fn of(language: Language) -> Grammar {
        let (grammar, highlights) = grammar_and_highlights(language);
        let mut query = HighlightConfiguration::new(grammar, "", &highlights, "", "")
            .expect("the highlight query of a language compiles");
        let colored: Vec<String> = query
            .names()
            .iter()
            .filter(|name| color_of_capture(name).is_some())
            .map(|name| name.to_string())
            .collect();
        query.configure(&colored);
        let colors = colored
            .iter()
            .filter_map(|name| color_of_capture(name))
            .collect();
        Grammar { query, colors }
    }

    /// The colored stretches of `text`, each with the color of the innermost capture open over
    /// it. A text that does not parse still gives the stretches its grammar can find.
    fn spans_of(&self, text: &str) -> Vec<Span> {
        let mut highlighter = Highlighter::new();
        let Ok(events) = highlighter.highlight(&self.query, text.as_bytes(), None, None, |_| None)
        else {
            return Vec::new();
        };
        let mut open: Vec<Color> = Vec::new();
        let mut spans = Vec::new();
        for event in events.map_while(Result::ok) {
            match event {
                HighlightEvent::HighlightStart(capture) => open.push(self.colors[capture.0]),
                HighlightEvent::HighlightEnd => {
                    open.pop();
                }
                HighlightEvent::Source { start, end } => {
                    if let Some(&color) = open.last().filter(|_| start < end) {
                        spans.push(Span {
                            bytes: start..end,
                            color,
                        });
                    }
                }
            }
        }
        spans
    }
}

/// The grammar of `language` and its highlight query: the grammar's own, with more rules for Rust. For
/// Markdown it is the query of its blocks.
fn grammar_and_highlights(language: Language) -> (tree_sitter::Language, String) {
    match language {
        Language::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            [tree_sitter_rust::HIGHLIGHTS_QUERY, MORE_OF_RUST].join("\n"),
        ),
        Language::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY.to_string(),
        ),
        Language::Json => (
            tree_sitter_json::LANGUAGE.into(),
            tree_sitter_json::HIGHLIGHTS_QUERY.to_string(),
        ),
        Language::Markdown => (
            tree_sitter_md::LANGUAGE.into(),
            tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.to_string(),
        ),
        Language::Yaml => (
            tree_sitter_yaml::LANGUAGE.into(),
            tree_sitter_yaml::HIGHLIGHTS_QUERY.to_string(),
        ),
    }
}
