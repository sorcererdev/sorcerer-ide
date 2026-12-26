//! The counting parser adapter: the parser port of the workspace feature for a test that asks how
//! often a text was parsed, or that has something happen during a parse.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::kernel::text::Text;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::line_facts::LineFacts;
use crate::workspace::internals::ports::parser::{Parsed, Parser};

use super::tree_sitter_parser::TreeSitterParser;

/// What a test has happen during a parse.
type Happening = Box<dyn FnOnce() + Send>;

/// The parser of the running core, with a count of the texts it parsed, and with what a test has
/// happen during the next parse.
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Default)]
pub struct CountingParser {
    parser: TreeSitterParser,
    parses: AtomicUsize,
    during_the_next: Mutex<Option<Happening>>,
}

impl CountingParser {
    /// How many texts were parsed so far.
    pub fn parses(&self) -> usize {
        self.parses.load(Ordering::SeqCst)
    }

    /// Has `happening` run once, on the thread of the next parse, before that parse answers.
    pub fn during_the_next(&self, happening: Happening) {
        *self.waiting() = Some(happening);
    }

    /// Runs what waits for this parse, if anything does. It is taken out first, so a parse that it
    /// asks for itself runs nothing more.
    fn let_it_happen(&self) {
        let happening = self.waiting().take();
        if let Some(happening) = happening {
            happening();
        }
    }

    fn waiting(&self) -> MutexGuard<'_, Option<Happening>> {
        // A poisoned lock is taken over: what waits is only ever swapped whole.
        self.during_the_next
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Parser for CountingParser {
    fn parse(&self, file: &FilePath, text: &Text) -> Parsed {
        self.parses.fetch_add(1, Ordering::SeqCst);
        self.let_it_happen();
        self.parser.parse(file, text)
    }

    fn line_facts(&self, file: &FilePath) -> LineFacts {
        self.parser.line_facts(file)
    }

    fn same_language(&self, one: &FilePath, other: &FilePath) -> bool {
        self.parser.same_language(one, other)
    }
}
