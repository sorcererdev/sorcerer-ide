//! The tasks that the core has, as it told of them on this connection.

use std::collections::BTreeSet;

use sorcerer_ide::protocol::messages::WireTask;

/// The tasks of the core, and those that the person had it forget. A connection begins with none.
#[derive(Debug, Default)]
pub(crate) struct Tasks {
    listed: Vec<WireTask>,
    at_work: usize,
    forgotten: BTreeSet<u64>,
}

impl Tasks {
    /// The core told of `listed`, oldest first, on `working` of which an agent is at work. A list that was on its way when
    /// the core forgot a task still has it, and that one is left out.
    pub(crate) fn hear_of(&mut self, working: usize, listed: &[WireTask]) {
        let is_kept = |task: &&WireTask| !self.forgotten.contains(&task.number);
        self.listed = listed.iter().filter(is_kept).cloned().collect();
        self.at_work = working;
    }

    /// The core has forgotten task `number`. It never gives the number again.
    pub(crate) fn forget(&mut self, number: u64) {
        self.forgotten.insert(number);
        self.listed.retain(|task| task.number != number);
    }

    pub(crate) fn listed(&self) -> &[WireTask] {
        &self.listed
    }

    pub(crate) fn at_work(&self) -> usize {
        self.at_work
    }
}
