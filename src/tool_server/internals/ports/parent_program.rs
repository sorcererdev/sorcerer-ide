//! The parent program port of the tool server feature: ends the program that started this process.

/// The program that started this process, which for a bridge with a ticket is the program of an agent.
///
/// The feature's commands depend on this trait, never on what implements it. When the program runs, `main.rs` fills it with
/// the parent of this process; in tests, with a double that counts.
pub trait ParentProgram: Send + Sync {
    /// Asks it to end, and does not wait until it has. When it is gone already nobody is asked.
    fn end(&self);
}
