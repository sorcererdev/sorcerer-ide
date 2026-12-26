//! The counting parser adapter: the parser port of the workspace feature for a test that asks how
//! often a text was parsed.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::kernel::text::Text;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::ports::parser::{Parsed, Parser};

use super::tree_sitter_parser::TreeSitterParser;

/// The parser of the running core, with a count of the texts it parsed.
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug, Default)]
pub struct CountingParser {
    parser: TreeSitterParser,
    parses: AtomicUsize,
}

impl CountingParser {
    /// How many texts were parsed so far.
    pub fn parses(&self) -> usize {
        self.parses.load(Ordering::SeqCst)
    }
}

impl Parser for CountingParser {
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed {
        self.parses.fetch_add(1, Ordering::SeqCst);
        self.parser.parse(file, text)
    }

    fn line_facts(&self, file: &FilePath) -> LineFacts {
        self.parser.line_facts(file)
    }

    fn same_language(&self, one: &FilePath, other: &FilePath) -> bool {
        self.parser.same_language(one, other)
    }
}
