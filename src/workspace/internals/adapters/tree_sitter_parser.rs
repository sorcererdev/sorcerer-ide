//! The tree-sitter parser adapter: the parser port of the workspace feature, as the running core
//! and the tests use it.

use tree_sitter::{Tree, TreeCursor};

use crate::kernel::text::Text;
use crate::kernel::tree::Parse;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::ports::parser::{Parsed, Parser};

use super::language::Language;
use super::tidy_spans::{Span, tidied};
use super::yaml_guard;
use super::yaml_kept_lines::a_scalar_keeps_a_blank_line;

/// The parser built on tree-sitter: the grammar of the language a path names, and no spans for a
/// path that names none, such as `LICENSE`. It keeps named nodes only, the grammar's root among
/// them, so the Rust `fn a() {}` gives `source_file`, `function_item`, `identifier`, `parameters`
/// and `block`. The spans of every language but Rust are tidied (see `tidied`).
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug, Default)]
pub struct TreeSitterParser;

impl Parser for TreeSitterParser {
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed {
        match Language::of(file) {
            Some(language) => parse_as(language, &text.to_string()),
            None => Parsed {
                spans: Vec::new(),
                parse: Parse::Clean,
            },
        }
    }

    fn line_facts(&self, file: &FilePath) -> LineFacts {
        Language::of(file).map_or_else(LineFacts::default, Language::line_facts)
    }

    fn same_language(&self, one: &FilePath, other: &FilePath) -> bool {
        Language::of(one) == Language::of(other)
    }
}

/// The nodes of a text in pre-order, or none when it does not parse cleanly: the nodes of a broken
/// parse are guesses. A YAML text whose blank lines are not all spacing counts as broken, so that
/// no edit beside one of its nodes changes a value unseen (see `yaml_kept_lines`).
fn parse_as(language: Language, source: &str) -> Parsed {
    let spans = clean_tree_of(language, source)
        .map(|tree| named_nodes_in_pre_order(tree.walk()))
        .filter(|spans| language != Language::Yaml || !a_scalar_keeps_a_blank_line(source, spans));
    match spans {
        Some(spans) => Parsed {
            spans: tidied(language, source, spans),
            parse: Parse::Clean,
        },
        None => Parsed {
            spans: Vec::new(),
            parse: Parse::Broken,
        },
    }
}

/// The grammar's tree, or `None` when the text does not parse cleanly. A tree-sitter parser cannot
/// be shared between threads, so each call makes its own.
fn clean_tree_of(language: Language, source: &str) -> Option<Tree> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language.grammar())
        .expect("each grammar fits the tree-sitter version it is built with");
    if language == Language::Yaml {
        return yaml_guard::clean_tree(parser, source);
    }
    parser
        .parse(source, None)
        .filter(|tree| !tree.root_node().has_error())
}

fn named_nodes_in_pre_order(mut cursor: TreeCursor<'_>) -> Vec<Span> {
    let mut spans = Vec::new();
    loop {
        let node = cursor.node();
        if node.is_named() {
            spans.push((node.kind().to_string(), node.byte_range()));
        }
        if !move_to_next_in_pre_order(&mut cursor) {
            return spans;
        }
    }
}

/// Moves to the first child, else the next sibling, else the next sibling of the nearest
/// ancestor that has one. False when the walk is over.
fn move_to_next_in_pre_order(cursor: &mut TreeCursor<'_>) -> bool {
    if cursor.goto_first_child() {
        return true;
    }
    loop {
        if cursor.goto_next_sibling() {
            return true;
        }
        if !cursor.goto_parent() {
            return false;
        }
    }
}
