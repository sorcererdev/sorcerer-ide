//! Selections: positions in the document's text, and the stretches between them.
// spellbook:region view-files-of-a-folder (from view/src/selections/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod following;
pub mod hidden_indent;
pub mod indentation;
pub mod matches;
pub mod objects;
pub mod pair_objects;
pub mod position;
pub mod row_of_text;
pub mod row_starts;
pub mod selection;
pub mod selection_set;
pub mod spots;
pub mod targets;
pub mod text;
pub mod through_the_list;
pub mod whole_lines;
pub mod words;
// spellbook:end view-files-of-a-folder
// spellbook:region view-folders-of-a-folder (from view/src/selections/*/mod.rs; edit .sorcerer/spellbook/regions.toml, not this block)
// spellbook:end view-folders-of-a-folder
