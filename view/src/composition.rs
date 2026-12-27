//! A composition: text that is not typed yet.

/// Text drawn at the cursor and not yet in the document: a dead key's accent, or the letters an input
/// method is still choosing from. Typing `´` and then `e` gives `´` first and `é` when it ends.
///
/// It is never a row of the document, and what it holds is not in the copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
}

/// What a press would do if it came now. It is for the window: a key that would only type its character may
/// go to the system's input method, which knows whether an accent is to be composed with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressWould {
    /// It would type its character, and nothing else: `´` where a person types and no binding names it.
    OnlyType,
    /// It is bound, or it types nothing here: `j` with `j k` bound, or any key where keys are commands.
    DoMore,
    /// Something waits for the core, so what the press does is known only when its turn comes.
    WaitItsTurn,
}
