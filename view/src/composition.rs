//! A composition: text that is not typed yet.

/// Text drawn at the cursor and not yet in the document: a dead key's accent, or the letters an input
/// method is still choosing from. Typing `´` and then `e` gives `´` first and `é` when it ends.
///
/// It is never a row of the document, and what it holds is not in the copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
}
