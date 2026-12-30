//! What a program of an agent is started with, and why it may not start.

use std::fmt;

use super::ticket::Ticket;

/// One start of a program that works on one instruction and then ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramStart {
    /// All that the agent is told. It is text from a person, so it goes to the program's input and never among its
    /// arguments.
    pub instruction: String,
    /// What its bridge shows to the core.
    pub ticket: Ticket,
    /// The name of its conversation, by which a later program could go on with it.
    pub conversation: ConversationId,
    /// The names of the core's tools, such as `read_node`. It may call these and nothing else.
    pub tools: Vec<String>,
}

/// The name of one conversation with an agent: a UUID made of random bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationId(String);

impl ConversationId {
    /// The UUID, of version 4, of sixteen random bytes: six bits of them are given up to say which version it is.
    pub(in crate::agents) fn of(random: [u8; 16]) -> ConversationId {
        let mut bytes = random;
        bytes[6] = bytes[6] & 0x0f | 0x40;
        bytes[8] = bytes[8] & 0x3f | 0x80;
        let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let parts = [
            &digits[..8],
            &digits[8..12],
            &digits[12..16],
            &digits[16..20],
            &digits[20..],
        ];
        ConversationId(parts.join("-"))
    }
}

impl fmt::Display for ConversationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Why no program was started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotStarted {
    /// It is not installed where the core looks for it.
    NotFound,
    /// The core starts no programs on this system.
    NotOnThisSystem,
    /// It is there, and the system would not start it.
    Failed,
}
