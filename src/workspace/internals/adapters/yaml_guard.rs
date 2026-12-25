//! The guard in front of the YAML grammar, which stops the whole program on a text whose blocks are
//! nested too deep, and with it a core and every unsaved edit in it.
//!
//! The grammar's scanner keeps a list of the blocks that are open: one for each mapping, sequence
//! and block scalar around the place it has reached. After each token it writes the list into a
//! buffer of 1,024 bytes, 10 for itself and 4 for each open block, and tree-sitter aborts the
//! process when it does not fit: 253 open blocks do, and 254 do not. The scanners of the other
//! grammars are safe: Markdown's leaves out what does not fit, TOML's keeps nothing, and JSON has
//! none.
//!
//! Two things together keep the list short:
//!
//! 1. A text that may open more than 140 blocks inside one another is not parsed. While a parse has
//!    met no error, its open blocks are those of the text, so they can be counted beforehand (see
//!    `most_open_blocks`), with 1 more for a block scalar and 1 for a token read ahead.
//! 2. The parse is stopped once it meets an error. From there on the scanner's list no longer
//!    follows the text: `"a" - - -` opens three blocks that YAML does not have. Tree-sitter asks
//!    whether to go on after every 100 steps, and a step opens at most one block.
//!
//! So at most 140 + 2 + 100 = 242 blocks are ever open. A line such as `- a:` counts for 2 or 3, so
//! a file of such lines, each inside the one before, needs more than 46 levels to be refused.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tree_sitter::{ParseOptions, ParseState, Parser, Tree};

/// The most blocks a text may open inside one another and still be parsed.
const MOST_OPEN_BLOCKS: usize = 140;

/// The scanner counts lines and columns in 16 bits, so past this one it takes a place far to the
/// right for one far to the left.
const LAST_COLUMN: usize = i16::MAX as usize;

/// The tree of a YAML text that parses cleanly, or `None` for one that does not or that is nested
/// too deep to try. `parser` is set to the YAML grammar. It is taken whole, since what it notes about
/// this text would be wrong for another.
pub fn clean_tree(mut parser: Parser, source: &str) -> Option<Tree> {
    if is_too_deep(source) {
        return None;
    }
    let met_an_error = Arc::new(AtomicBool::new(false));
    note_the_first_error(&mut parser, Arc::clone(&met_an_error));
    let mut stop_at_an_error = |_: &ParseState| {
        if met_an_error.load(Ordering::Relaxed) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut stop_at_an_error);
    parser
        .parse_with_options(
            &mut |offset, _| source.as_bytes().get(offset..).unwrap_or_default(),
            None,
            Some(options),
        )
        .filter(|tree| !tree.root_node().has_error())
}

/// Sets `met_an_error` when the parser starts to recover from an error. Only its log says so in
/// time: `ParseState::has_error` is false again as soon as the parser has guessed a way on.
fn note_the_first_error(parser: &mut Parser, met_an_error: Arc<AtomicBool>) {
    parser.set_logger(Some(Box::new(move |_, message| {
        if message.starts_with("resume version") {
            met_an_error.store(true, Ordering::Relaxed);
        }
    })));
}

fn is_too_deep(source: &str) -> bool {
    lines_of(source).any(starts_too_far_right) || most_open_blocks(source) > MOST_OPEN_BLOCKS
}

/// The lines as the scanner has them: a `\r` alone ends one too, and a byte order mark is not text.
fn lines_of(source: &str) -> impl Iterator<Item = &str> {
    let after_a_byte_order_mark = source.strip_prefix('\u{feff}').unwrap_or(source);
    after_a_byte_order_mark.split(['\n', '\r'])
}

fn starts_too_far_right(line: &str) -> bool {
    let is_before_the_text = |c: char| is_white(c) || matches!(c, '-' | '?' | ':');
    line.len() - line.trim_start_matches(is_before_the_text).len() > LAST_COLUMN
}

/// The lines of one indent that are still open, and the most blocks they have opened.
struct Level {
    indent: usize,
    blocks: usize,
}

/// At least as many blocks as a text that parses ever has open inside one another, block scalars
/// aside. A line closes the blocks of every line above it that is indented more, and opens its
/// own. In
///
/// ```yaml
/// a:
///   - b: 1
///   - - c
/// ```
///
/// line 1 opens one block, line 2 two, and line 3 two in their place. Of the lines it replaces,
/// one block at the same indent may stay open, as the mapping `a` does around a sequence that is
/// not indented, so line 3 counts as three and the answer is 4.
///
/// A blank line, a comment and a line indented with a tab close nothing. And as the scanner's line
/// number starts again after 65,536 lines, where it may miss that a block has ended, one block is
/// added for every 32,768.
fn most_open_blocks(source: &str) -> usize {
    let mut levels: Vec<Level> = Vec::new();
    let most = lines_of(source)
        .map(|line| {
            let text = line.trim_start_matches(' ');
            let opened = blocks_opened_on(text);
            if text.is_empty() || text.starts_with(['#', '\t']) {
                return blocks_in(&levels) + opened;
            }
            open_a_level(&mut levels, line.len() - text.len(), opened);
            blocks_in(&levels)
        })
        .max();
    most.unwrap_or(0) + lines_of(source).count() / 32_768
}

fn blocks_in(levels: &[Level]) -> usize {
    levels.iter().map(|level| level.blocks).sum()
}

/// Puts a line that opens `opened` blocks in place of the levels indented as much as it or more.
fn open_a_level(levels: &mut Vec<Level>, indent: usize, opened: usize) {
    let shallower = levels.partition_point(|level| level.indent < indent);
    let still_open = usize::from(
        levels
            .get(shallower)
            .is_some_and(|level| level.indent == indent),
    );
    levels.truncate(shallower);
    if still_open + opened > 0 {
        levels.push(Level {
            indent,
            blocks: still_open + opened,
        });
    }
}

/// At least as many blocks as a line opens: one for each `-`, `?` and `:` that stands before its
/// text, as in `- - ? a`, and one for a key, as in `- a: 1`. Any others on the line are inside a
/// word, a quoted text or a flow collection such as `{a: 1, b: 2}`, or are an error.
fn blocks_opened_on(line: &str) -> usize {
    let words = || line.split(is_white).filter(|word| !word.is_empty());
    let is_indicator = |word: &&str| matches!(*word, "-" | "?" | ":");
    let before_the_text = words().take_while(is_indicator).count();
    let has_a_key = words()
        .skip(before_the_text)
        .any(|word| word.ends_with(':'));
    before_the_text + usize::from(has_a_key)
}

fn is_white(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\0')
}
