//! The `claim_line` query of the tool server feature: how the bridge of a program that the core started shows its ticket,
//! as a line and back.

use serde_json::{Value, json};

use crate::agents::Ticket;

/// A notification of our own: MCP answers none, and passes over one that it does not know.
const METHOD: &str = "sorcerer/claim";

/// What the first line of a connection says of a ticket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::tool_server) enum Shown {
    /// Nothing: the session is one that a person started.
    Nothing,
    Ticket(Ticket),
    /// It is a claim, and what it shows cannot be a ticket.
    NoTicket,
}

/// The `claim_line` query: the line, without its end, that shows `ticket`. It is
/// `{"jsonrpc":"2.0","method":"sorcerer/claim","params":{"ticket":"9f0c4e…"}}`.
pub(in crate::tool_server) fn claim_line(ticket: &Ticket) -> String {
    let params = json!({"ticket": ticket.digits()});
    json!({"jsonrpc": "2.0", "method": METHOD, "params": params}).to_string()
}

/// What `line` shows. Any line but a claim shows nothing, one that is no message among them.
pub(in crate::tool_server) fn shown_in(line: &[u8]) -> Shown {
    let message: Value = serde_json::from_slice(line).unwrap_or_default();
    if message["method"] != METHOD {
        return Shown::Nothing;
    }
    let ticket = message["params"]["ticket"].as_str();
    ticket
        .and_then(Ticket::read)
        .map_or(Shown::NoTicket, Shown::Ticket)
}
