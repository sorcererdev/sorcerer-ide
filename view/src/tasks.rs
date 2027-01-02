//! The tasks that the core has, as it told of them on this connection.

use std::collections::BTreeSet;

use sorcerer_ide::protocol::messages::{WireProgress, WireTask};

/// The tasks of the core, and those that the person had it forget. A connection begins with none.
#[derive(Debug, Default)]
pub(crate) struct Tasks {
    listed: Vec<WireTask>,
    at_work: usize,
    forgotten: BTreeSet<u64>,
    /// The questions that were asked in the code here, and whose end the person did not go to see yet.
    awaited: BTreeSet<u64>,
}

impl Tasks {
    /// The core told of `listed`, oldest first, on `working` of which an agent is at work. A list that was on its way when
    /// the core forgot a task still has it, and that one is left out.
    pub(crate) fn hear_of(&mut self, working: usize, listed: &[WireTask]) {
        let is_kept = |task: &&WireTask| !self.forgotten.contains(&task.number);
        self.listed = listed.iter().filter(is_kept).cloned().collect();
        self.at_work = working;
    }

    /// The core told what the agents at work do now, and what they wrote on. What does not fit the task here is left: the next
    /// list has all of it.
    pub(crate) fn take_progress(&mut self, progress: &[WireProgress]) {
        for task in &mut self.listed {
            let its_own = progress.iter().find(|news| news.task == task.number);
            if let Some(after) = its_own.and_then(|news| task.after(news)) {
                *task = after;
            }
        }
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

    /// When the first of those at work was given, in seconds since the start of 1970.
    pub(crate) fn at_work_since(&self) -> Option<u64> {
        let at_work = self.listed.iter().filter(|task| !is_over(task));
        at_work.map(|task| task.given_at).min()
    }

    // --- Questions that were asked in the code ---

    pub(crate) fn await_the_answer_to(&mut self, number: u64) {
        self.awaited.insert(number);
    }

    /// Where the answer to the newest awaited question is: `task 3 answered: space p` where it stands in the notes, and
    /// `task 3 answered: space r` where it is with the task alone. One that failed has its reason there. `None` while none of
    /// them is over, and for one that the person stopped.
    pub(crate) fn where_the_answer_is(&self) -> Option<String> {
        let mut newest_first = self.listed.iter().rev();
        let (task, how) = newest_first.find_map(|task| {
            let how = match task.state.as_str() {
                "done" => "answered",
                "failed" => "failed",
                _ => return None,
            };
            self.awaited.contains(&task.number).then_some((task, how))
        })?;
        let key = if task.noted { "space p" } else { "space r" };
        Some(format!("task {} {how}: {key}", task.number))
    }

    /// The person went to where the answers are, so those that have come are said no more.
    pub(crate) fn have_the_answers_seen(&mut self) {
        let over = self.listed.iter().filter(|task| is_over(task));
        for task in over {
            self.awaited.remove(&task.number);
        }
    }
}

/// Whether no agent is at work on `task` any more.
pub(crate) fn is_over(task: &WireTask) -> bool {
    matches!(&*task.state, "done" | "stopped" | "failed")
}

/// The file and the lines that `task` was given for. `None` for one that was given where no code was shown: the core names
/// the empty file for it.
pub(crate) fn given_for(task: &WireTask) -> Option<(&str, (usize, usize))> {
    (!task.file.is_empty()).then_some((&*task.file, task.lines))
}
