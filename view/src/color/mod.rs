//! Color: the source of syntax color for the view, behind a trait.
// spellbook:region view-files-of-a-folder (from view/src/color/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod capture_names;
pub mod carried;
pub mod colors;
pub mod grammar_colors;
pub mod language_of_file;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/color/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder
pub use colors::{Color, Colors, NoColors, Span};
pub use grammar_colors::GrammarColors;
