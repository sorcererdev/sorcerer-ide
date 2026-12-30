#![cfg(target_os = "macos")]
//! What macOS says of movement. GPUI does not ask it.

use objc2_app_kit::NSWorkspace;

/// Whether the person has set macOS to reduce motion, in the settings for accessibility.
pub(crate) fn is_to_be_reduced() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
