//! The random bytes port: something that nobody can guess, for any command that needs it.

/// Gives random bytes.
///
/// A command that makes a secret or a number of its own asks this rather than the operating system, so that a test
/// knows what it gets. When the core runs, `main.rs` injects the system's; a test injects counted ones.
///
/// It is shared by every feature, across threads, so it is `Send + Sync`.
pub trait RandomBytes: Send + Sync {
    /// Sixteen bytes, others each time. Nobody who saw all those before can tell the next.
    fn sixteen(&self) -> [u8; 16];
}
