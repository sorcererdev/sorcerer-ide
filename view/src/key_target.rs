//! Which text a key was pressed for: one that the window shows, or one that has gone since.

/// What a key, or a row of actions, was typed for. A person types fast, and somebody else may remove the block
/// with the cursor while keys wait for the core. The cursor is in another block then, which they did not type
/// for. So those keys still do all that they are bound to, but no edit: an `escape` leaves typing, and an `x`
/// is let go. What they type into a prompt is no edit, and goes into its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyTarget {
    /// The text that is shown.
    #[default]
    Current,
    /// A text that is shown no more.
    Gone,
}
