//! What the view takes, as plain data.

use sorcerer_ide::protocol::messages::Message;

use crate::color::colors::Span;
use crate::core_wait::CoreWait;
use crate::keys::key::KeyPress;
use crate::keys::lookup::KeysWait;
use crate::theme_list::Themes;

/// One thing for the view to take: a message from the core, or something the window saw.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "an input is taken as it comes, and no long list of them is kept"
)]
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
    /// A click on this row beside the text, counted from 0 at the top of the window. Below the last row it is a click on
    /// none.
    ClickBeside { row: usize },
    /// The wheel turned by `rows` over the rows beside the text: down when positive.
    WheelBeside { rows: i32 },
    /// The window now has `rows` rows for the text and the open list of keys together.
    Resize { rows: usize },
    /// So many columns fit in the window now, the margin not counted. The lines are broken into rows for it.
    Width { columns: usize },
    /// What the clipboard holds, once the view has asked for it ([`Effect::ReadClipboard`]): `None` when
    /// that is no text.
    ///
    /// [`Effect::ReadClipboard`]: crate::effect::Effect::ReadClipboard
    Clipboard(Option<String>),
    /// What the window has to say to the person, such as the name of the theme that it paints in now. It is in the status
    /// row until the next key.
    Notice(String),
    /// The color themes that the window has, and the one that it paints in now.
    Themes(Themes),
    /// A moment has passed since the view asked for one (`View::wants_a_moment`).
    AMomentPassed,
    /// The keys that have begun have waited as long as the view asked (`View::wait_wanted`).
    KeysHaveWaited(KeysWait),
    /// The window has become the active one, as when a person comes back to it from another program. The
    /// core then looks at the disk. It is no key: nothing that has begun ends.
    BecameActive,
    /// All the stars are to go one step on, as the window has it at a steady pace. It is no key: nothing
    /// that has begun ends. Where no star is in sight it changes nothing that is seen.
    StarsMoveOn,
    /// It is so many seconds since the start of 1970 now, in UTC. The window tells it with each second while an agent is at
    /// work, for the clocks that say how long. It is no key: nothing that has begun ends.
    TimeIs { seconds: u64 },
    /// This has lasted 250 ms, and the view still had it among its `View::core_waits`. Until then nothing is said of a
    /// wait. One that is over by now changes nothing. It is no key: nothing that has begun ends.
    CoreWaitedFor(CoreWait),
    /// The core has closed the connection. Nothing that was asked for on it is answered any more.
    LinkClosed,
    /// There is another connection, which watches the same document. What comes from the core next is that
    /// document.
    LinkOpened,
    /// The text of the composition that is open now: a dead key's accent, or the letters of an input
    /// method. Empty: it was given up. Each is the whole text so far, not what is new.
    Composing(String),
    /// The composition has ended with this text, which is typed as if keys had typed it. Empty: nothing is.
    Composed(String),
    /// The colors of a long block, once the view has asked for them ([`Effect::ColorBlock`]). They are
    /// taken only when the block, its file's name, its version and its lines are all those of the block now,
    /// and when they fit its text. Otherwise they are dropped. So they may come in any order.
    ///
    /// [`Effect::ColorBlock`]: crate::effect::Effect::ColorBlock
    Colored(Colored),
}

/// Where the pointer is: a row of the frame, from 0 at its top, and a column as the row is drawn.
/// With version A of `fixed_clock.rs` shown from its header, line 36 is row 36 and its `self`
/// starts at column 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub row: usize,
    pub column: usize,
}

/// The colors of the whole text of block number `block` of `file` at `version`, in order and apart, as
/// [`Colors::color`] gives them.
///
/// [`Colors::color`]: crate::color::colors::Colors::color
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colored {
    pub block: u64,
    pub version: String,
    /// The file's name when the colors were asked for: a rename changes its language, and no version.
    pub file: String,
    /// The block's first and last line when the colors were asked for, as [`ColorsOwed::lines`] had them.
    ///
    /// [`ColorsOwed::lines`]: crate::effect::ColorsOwed::lines
    pub lines: (usize, usize),
    pub spans: Vec<Span>,
}
