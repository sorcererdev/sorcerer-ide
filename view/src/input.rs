//! What the view takes, as plain data.

use sorcerer_ide::protocol::messages::Message;

use crate::keys::key::KeyPress;

/// One thing for the view to take: a message from the core, or something the window saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    /// A reply, in the order the requests were sent, or a push between two of them.
    FromCore(Message),
    /// A key was pressed, or is held down and repeats.
    Key(KeyPress),
    /// The button was pressed with the pointer there.
    Click(Pointer),
    /// The pointer moved there with the button held.
    Drag(Pointer),
    /// The wheel turned by `rows`: down when positive, up when negative.
    Wheel { rows: i32 },
    /// The window now has `rows` rows for the text and the open list of keys together.
    Resize { rows: usize },
    /// A moment has passed since the view asked for one (`View::wants_a_moment`).
    AMomentPassed,
}

impl Input {
    /// Whether it waits its turn behind a row of actions that waits for the core, as a key does: what
    /// it does depends on what the row leaves. The wheel, and what nobody pressed, do not wait.
    pub(crate) fn waits_its_turn(&self) -> bool {
        match self {
            Input::Key(_) | Input::Click(_) | Input::Drag(_) => true,
            Input::FromCore(_)
            | Input::Wheel { .. }
            | Input::Resize { .. }
            | Input::AMomentPassed => false,
        }
    }
}

/// Where the pointer is: a row of the frame, from 0 at its top, and a column as the row is drawn.
/// With version A of `fixed_clock.rs` shown from its header, line 36 is row 36 and its `self`
/// starts at column 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub row: usize,
    pub column: usize,
}
