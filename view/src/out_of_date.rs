//! Whether the text that this window has of a block is the text of its file now, and if not, why. This is
//! the one place that knows the states of a block by name.
//!
//! What the window has of a block is two facts, and neither depends on the other: the text, which only a
//! text from the core takes the place of, and what is said here of it. Moving, selecting, copying and
//! painting ask for the text alone. An edit asks for this alone.

use sorcerer_ide::protocol::messages::WireBlock;

/// The state of a block whose text the core gave.
pub(crate) const SHOWN: &str = "shown";

/// The state of a block that the core does not find in its file.
pub(crate) const LOST: &str = "lost";

/// Why a text is not that of its file now.
pub(crate) enum OutOfDate<'a> {
    /// `lost`: the block is not found in its file. That may be gone from the disk, or be there and not parse, as
    /// after a merge that left its marks, or have no such node any more.
    BlockIsNotFound,
    /// `unreadable`: the core's reason, such as `src/a.rs is not UTF-8 text.`
    FileCannotBeRead(Option<&'a str>),
    /// A state that this window does not know, by its name.
    Other(&'a str),
}

/// Why the text of `block` is not that of its file, or `None` when it is: when the core gave it.
pub(crate) fn why_out_of_date(block: &WireBlock) -> Option<OutOfDate<'_>> {
    match block.state.as_str() {
        SHOWN => None,
        LOST => Some(OutOfDate::BlockIsNotFound),
        "unreadable" => Some(OutOfDate::FileCannotBeRead(block.reason.as_deref())),
        other => Some(OutOfDate::Other(other)),
    }
}

/// Whether the text of `block` is that of its file, as the core gave it.
pub(crate) fn is_up_to_date(block: &WireBlock) -> bool {
    why_out_of_date(block).is_none()
}

impl OutOfDate<'_> {
    /// Whether the next change that a reply gives ends it. The core tells of a file that goes and of its
    /// return in order, and the return is a change from the text that went, which is the one kept. Any
    /// other reason is read and not told of, so a change says nothing of the text kept, and the document is
    /// read again.
    pub(crate) fn ends_with_a_change(&self) -> bool {
        matches!(self, OutOfDate::BlockIsNotFound)
    }

    /// Whether the core tells of its end with the list of the blocks, where the block has its text. It does so
    /// of a block that was not found, and of a file that could not be read. It may not tell of the end of any
    /// other reason.
    pub(crate) fn ends_with_the_list(&self) -> bool {
        matches!(
            self,
            OutOfDate::BlockIsNotFound | OutOfDate::FileCannotBeRead(_)
        )
    }

    /// What the block's header says of it: `lost`, or `unreadable: ` and the reason.
    pub(crate) fn header_text(&self) -> String {
        match self {
            OutOfDate::BlockIsNotFound => LOST.to_string(),
            OutOfDate::FileCannotBeRead(reason) => {
                format!("unreadable: {}", reason.unwrap_or("it cannot be read"))
            }
            OutOfDate::Other(state) => state.to_string(),
        }
    }

    /// What the status row says of an edit in the text of `file`, such as
    /// `src/a.rs cannot be read, so nothing in it can be changed`. Of a block that is lost it says what a
    /// person can do, and names no key for it, as a mapping says which keys there are.
    pub(crate) fn refusal_text(&self, file: &str) -> String {
        let so = "so nothing in it can be changed";
        match self {
            OutOfDate::BlockIsNotFound => format!(
                "no text for this block is found in {file} now: mend the file, or take the block out"
            ),
            OutOfDate::FileCannotBeRead(None) => format!("{file} cannot be read, {so}"),
            OutOfDate::FileCannotBeRead(Some(reason)) => {
                format!("{file} cannot be read, {so}: {reason}")
            }
            OutOfDate::Other(state) => format!("{file} is {state}, {so}"),
        }
    }
}
