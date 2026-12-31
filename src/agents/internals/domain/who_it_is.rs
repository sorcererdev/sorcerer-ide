//! Who an agent is, for one who writes it down for good.

use super::client::Client;

/// The program of a client that never said its name.
const NO_NAME: &str = "agent";

/// An agent for one who writes it down for good: `claude-code`, and which of its sessions.
///
/// It has nothing that counts on this machine or in this run alone, as the number of a session does, and none of a
/// person's words, as the name of a task has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoItIs {
    /// The program's own name, as its client said it, without the version. It is `agent` for one that said none.
    pub program: String,
    /// 16 random bytes that were drawn when the session opened. No two sessions have the same, on any machine.
    pub drawn: [u8; 16],
}

impl WhoItIs {
    /// A session that has just opened, whose client has not said its name yet.
    pub fn just_opened(drawn: [u8; 16]) -> WhoItIs {
        WhoItIs {
            program: NO_NAME.to_string(),
            drawn,
        }
    }

    /// The same session, whose client says that it is `client`. A name of blanks alone is none.
    pub fn whose_client_is(&self, client: &Client) -> WhoItIs {
        let said = client.name().trim();
        WhoItIs {
            program: if said.is_empty() { NO_NAME } else { said }.to_string(),
            drawn: self.drawn,
        }
    }
}
