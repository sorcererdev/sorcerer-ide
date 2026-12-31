//! A core that serves since before the window was installed. It refuses what it does not know, and goes on.

use sorcerer_ide::protocol::messages::{Reply, WireRefusal};

/// What a person can do about it, in place of the core's text, which is about the message.
const CORE_IS_OLDER: &str = "the core is older than this window and cannot do that: restart it";

/// `reply`, with [`CORE_IS_OLDER`] as its text where the core does not know what it was asked. Any other is as it was.
///
/// A core from before the questions answers `ask_question` with the reason `bad_message` and the text ``The message is not
/// a request: unknown variant `ask_question`, expected one of `status`, …``. A message that is too long has that reason as
/// well and keeps its text.
pub(crate) fn told_for_a_person(reply: Reply) -> Reply {
    match reply {
        Reply::Refused(refusal) if is_of_an_unknown_request(&refusal) => {
            Reply::Refused(WireRefusal {
                text: CORE_IS_OLDER.to_string(),
                ..refusal
            })
        }
        other => other,
    }
}

/// Whether the core refused because it does not know what it was asked.
pub(crate) fn is_of_an_unknown_request(refusal: &WireRefusal) -> bool {
    refusal.reason == "bad_message" && refusal.text.contains("unknown variant")
}
