//! How the link between an agent and the core fails, and how the agent's end of it finishes.

/// Why the core could not listen for sessions, or an agent could not reach the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolsLinkError {
    /// No core is serving this repository.
    NoCore,
    /// A core is already serving this repository.
    AlreadyServing,
    /// This system has no sockets of the kind the link needs.
    NotOnThisSystem,
    /// The link failed, with the reason in words.
    Broken(String),
}

/// Which side ended a bridge between an agent and the core.
///
/// Claude Code closing its end gives `InputEnded`; `sorcerer-ide stop` while Claude Code is
/// still connected gives `CoreClosed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeEnd {
    /// The agent sends nothing more, or no longer reads.
    InputEnded,
    /// The core closed the connection while the agent could still send.
    CoreClosed,
}
