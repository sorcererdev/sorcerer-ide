//! What the status row says of the blocks that agents bring and take out.

use crate::exchange::Way;
use crate::review_rows::count_text;
use crate::view::View;
use crate::view::starting::key_at_the_start;

impl View {
    /// What an undo or a redo of an agent's step says of the blocks that `went`: `4 blocks went: ctrl-r brings them back`,
    /// with the key that the mapping has. `None` where none went.
    pub(super) fn what_went_text(&self, way: Way, went: &[u64]) -> Option<String> {
        let that_brings_it_back = match way {
            Way::Undo => "redo",
            Way::Redo => "undo",
        };
        (!went.is_empty()).then(|| {
            let blocks = count_text(went.len(), "block");
            format!(
                "{blocks} went: {}",
                self.brings_back_text(that_brings_it_back, went.len())
            )
        })
    }

    /// `u brings them back` for the action `undo` and more than one block.
    fn brings_back_text(&self, action: &str, blocks: usize) -> String {
        let key = key_at_the_start(self.keys.mapping(), action);
        let what = if blocks == 1 { "it" } else { "them" };
        format!("{key} brings {what} back")
    }
}
