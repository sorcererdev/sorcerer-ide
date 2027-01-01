//! The commands of the protocol feature: the only code that changes its state. Each
//! takes the feature and a request, and returns its outcome.

// spellbook:region files-of-a-folder (from src/protocol/commands/*.rs; edit .sorcerer/spellbook/regions.toml, not this block)
pub mod answer;
pub mod answer_history;
pub mod ask;
pub mod close_watched;
pub mod close_watching;
pub mod listen;
pub mod next_message;
pub mod next_reply;
pub mod pass_told_on;
pub mod push;
pub mod push_list_read;
pub mod push_tasks;
pub mod send;
pub mod serve;
pub mod tell_the_ends;
pub mod tell_to_review;
pub mod watch;
// spellbook:end files-of-a-folder
