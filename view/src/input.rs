//! What the view takes, as plain data.

use sorcerer_ide::protocol::messages::Reply;

use crate::keys::key::KeyPress;

/// One thing for the view to take: a reply from the core, or something the window saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A reply from the core, in the order the requests were sent.
    FromCore(Reply),
    /// A key was pressed, or is held down and repeats.
    Key(KeyPress),
    /// The wheel moved the text by `rows`: down when positive, up when negative.
    Scroll { rows: i32 },
    /// The window now shows `rows` rows of text.
    Resize { rows: usize },
}
