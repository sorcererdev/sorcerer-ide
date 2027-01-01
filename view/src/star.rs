//! The star, which says that something is at work: how it is drawn now. Where one stands in a text is said beside that text,
//! as the byte that it begins with.

/// The star as a letter of a text.
pub(crate) const STAR: &str = "✦";

/// How all the stars are drawn now. They turn from one to the other together, one step in 700 ms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Star {
    Bright,
    /// It stands back.
    Faint,
}

impl Star {
    /// Once the stars have moved on `step` times: bright at 0, faint at 1, and bright again at 2.
    pub(crate) fn at_step(step: u32) -> Star {
        if step.is_multiple_of(2) {
            Star::Bright
        } else {
            Star::Faint
        }
    }
}
