//! Whether the text that this window has of a block is the text of its file now, and if not, why. This is
//! the one place that knows the states of a block by name.
//!
//! What the window has of a block is two facts, and neither depends on the other: the text, which only a
//! text from the core takes the place of, and what is said here of it. Moving, selecting, copying and
//! painting ask for the text alone. An edit asks for this alone.

use sorcerer_ide::protocol::messages::WireBlock;

/// The state of a block whose text the core gave.
pub(crate) const SHOWN: &str = "shown";

/// The state of a block whose file is gone.
pub(crate) const LOST: &str = "lost";

/// Why a text is not that of its file now.
pub(crate) enum OutOfDate<'a> {
    /// `lost`: the file is gone from the disk.
    FileIsGone,
    /// `behind`: the file has changed, and the core gives its text in a moment.
    FileHasChanged,
    /// `unreadable`: the core's reason, such as `src/a.rs is not UTF-8 text.`
    FileCannotBeRead(Option<&'a str>),
    /// A state that this window does not know, by its name.
    Other(&'a str),
}

/// Why the text of `block` is not that of its file, or `None` when it is: when the core gave it.
pub(crate) fn why_out_of_date(block: &WireBlock) -> Option<OutOfDate<'_>> {
    match block.state.as_str() {
        SHOWN => None,
        LOST => Some(OutOfDate::FileIsGone),
        "behind" => Some(OutOfDate::FileHasChanged),
        "unreadable" => Some(OutOfDate::FileCannotBeRead(block.reason.as_deref())),
        other => Some(OutOfDate::Other(other)),
    }
}

/// Whether the text of `block` is that of its file, as the core gave it.
pub(crate) fn is_up_to_date(block: &WireBlock) -> bool {
    why_out_of_date(block).is_none()
}

impl OutOfDate<'_> {
    /// Whether the core has a text to give in a moment, and may not tell when it does.
    pub(crate) fn passes_in_a_moment(&self) -> bool {
        matches!(self, OutOfDate::FileHasChanged)
    }

    /// Whether the next change that a reply gives ends it. The core tells of a file that goes and of its
    /// return in order, and the return is a change from the text that went, which is the one kept. Any
    /// other reason is read and not told of, so a change says nothing of the text kept, and the document is
    /// read again.
    pub(crate) fn ends_with_a_change(&self) -> bool {
        matches!(self, OutOfDate::FileIsGone)
    }

    /// Whether the core tells of its end with the list of the blocks, where the block has its text. It does so
    /// of a file that was gone or could not be read. It may not tell of the end of any other reason.
    pub(crate) fn ends_with_the_list(&self) -> bool {
        matches!(self, OutOfDate::FileIsGone | OutOfDate::FileCannotBeRead(_))
    }

    /// What the block's header ends with: `behind`, `lost`, or `unreadable: ` and the reason.
    pub(crate) fn header_text(&self) -> String {
        match self {
            OutOfDate::FileIsGone => LOST.to_string(),
            OutOfDate::FileHasChanged => "behind".to_string(),
            OutOfDate::FileCannotBeRead(reason) => {
                format!("unreadable: {}", reason.unwrap_or("it cannot be read"))
            }
            OutOfDate::Other(state) => state.to_string(),
        }
    }

    /// What the status row says of an edit in the text of `file`, such as
    /// `src/a.rs is gone, so nothing in it can be changed`.
    pub(crate) fn refusal_text(&self, file: &str) -> String {
        let so = "so nothing in it can be changed";
        match self {
            OutOfDate::FileIsGone => format!("{file} is gone, {so}"),
            OutOfDate::FileHasChanged => {
                format!("{file} has changed and is being read again, {so} yet")
            }
            OutOfDate::FileCannotBeRead(None) => format!("{file} cannot be read, {so}"),
            OutOfDate::FileCannotBeRead(Some(reason)) => {
                format!("{file} cannot be read, {so}: {reason}")
            }
            OutOfDate::Other(state) => format!("{file} is {state}, {so}"),
        }
    }
}
