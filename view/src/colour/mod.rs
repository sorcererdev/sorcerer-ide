//! Colour: the source of syntax colour for the view, behind a trait.
// spellbook:region view-files-of-a-folder (from view/src/colour/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod colours;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/colour/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder
pub use colours::{Colour, Colours, NoColours, Span};
