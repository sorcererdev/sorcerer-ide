//! The `push_list_read` command of the protocol feature: tells every connection that watches that the list of the
//! repository is another.

use crate::definitions::What;
use crate::protocol::main::Protocol;
use crate::protocol::messages::{Push, WireWhat};

/// The `push_list_read` command: tells every connection that watches, whichever document it watches, that other
/// definitions or other files can be found than before.
///
/// It is called by the one thread that reads the repository, once the new list is there. So a window whose search was
/// answered from the list before asks again. A connection that has a request being answered is told after the reply. It never
/// waits for a client to read.
pub fn push_list_read(protocol: &Protocol, what: What) {
    let what = match what {
        // The lines are read with the definitions, and a window from before lines could be found knows no other word.
        What::Definitions | What::Lines => WireWhat::Definitions,
        What::Files => WireWhat::Files,
    };
    protocol.link.push(&Push::ListRead { what });
}
