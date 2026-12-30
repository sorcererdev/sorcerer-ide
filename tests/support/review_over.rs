//! A review in memory over the parts of a core that a test has built already.

use std::sync::Arc;
use std::time::SystemTime;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::review::main::Review;
use sorcerer_ide::workspace::main::Workspace;

/// The review of the core that has these three, for a `Protocol` over them. Its clock stands at the start of 1970.
pub fn review_over(
    workspace: &Arc<Workspace>,
    agents: &Arc<Agents>,
    documents: &Arc<Documents>,
) -> Arc<Review> {
    Arc::new(Review::in_memory(
        Arc::clone(workspace),
        Arc::clone(agents),
        Arc::clone(documents),
        Arc::new(FixedClock::at(SystemTime::UNIX_EPOCH)),
    ))
}
