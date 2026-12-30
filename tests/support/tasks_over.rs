//! The tasks in memory over the parts of a core that a test has built already.

use std::sync::Arc;
use std::time::SystemTime;

use sorcerer_ide::agents::main::Agents;
use sorcerer_ide::documents::main::Documents;
use sorcerer_ide::platform::adapters::fixed_clock::FixedClock;
use sorcerer_ide::tasks::main::Tasks;

/// The tasks of the core that has these two, for a `Protocol` over them. Their clock stands at the start of 1970.
pub fn tasks_over(agents: &Arc<Agents>, documents: &Arc<Documents>) -> Arc<Tasks> {
    Arc::new(Tasks::in_memory(
        Arc::clone(documents),
        Arc::clone(agents),
        Arc::new(FixedClock::at(SystemTime::UNIX_EPOCH)),
    ))
}
