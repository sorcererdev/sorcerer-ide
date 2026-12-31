//! The `close_window` command of the documents feature: notes that a window is gone.

use crate::documents::internals::domain::cursors::WindowNumber;
use crate::documents::main::Documents;

/// The `close_window` command: `window` shows no document any more, so its cursor holds no block. For one that
/// `open_window` was never called for nothing happens.
pub fn close_window(documents: &Documents, window: WindowNumber) {
    documents.held.close_window(window);
}
