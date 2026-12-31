//! An opening of the record that nobody waits for to its end.

use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use crate::history::internals::adapters::histories_folder::HistoriesFolder;
use crate::history::internals::adapters::leyline_versions::OpenRecord;
use crate::history::internals::domain::not_kept::NotKept;

/// How long who asks waits for an opening. One that nothing is in the way of takes 2 ms.
const LONGEST_WAIT: Duration = Duration::from_millis(100);

/// The record on its way, opened by a thread of its own. Another program can have it in use, and an opening waits for that
/// 5 s at most.
///
/// The thread takes no lock of this program and nobody joins it, so neither who asks nor the end of the core waits for it.
/// What is in the record is whole wherever the thread ends, as after a crash.
pub(super) struct Opening {
    opened: Receiver<Result<Box<OpenRecord>, NotKept>>,
}

/// What became of an opening so far.
pub(super) enum HowFar {
    NotYet(Opening),
    Ended(Result<Box<OpenRecord>, NotKept>),
}

impl Opening {
    pub(super) fn begun(histories: &HistoriesFolder, root: &Path) -> Opening {
        let (tells, opened) = channel();
        let (histories, root) = (histories.clone(), root.to_path_buf());
        let open = move || {
            let opened = OpenRecord::of(&histories, &root);
            // Whoever asked may be gone.
            drop(tells.send(opened.map(Box::new)));
        };
        // With no thread to be had nobody will ever tell, and that is how it ends then.
        drop(thread::Builder::new().spawn(open));
        Opening { opened }
    }

    /// Without any waiting.
    pub(super) fn by_now(self) -> HowFar {
        self.after(Duration::ZERO)
    }

    pub(super) fn in_a_moment(self) -> HowFar {
        self.after(LONGEST_WAIT)
    }

    /// An opening ends without a word where it panicked, and where it had no thread.
    fn after(self, longest: Duration) -> HowFar {
        match self.opened.recv_timeout(longest) {
            Ok(opened) => HowFar::Ended(opened),
            Err(RecvTimeoutError::Timeout) => HowFar::NotYet(self),
            Err(RecvTimeoutError::Disconnected) => HowFar::Ended(Err(NotKept::TryAgain {
                why: "it could not be opened. Ask again in a moment".to_string(),
            })),
        }
    }
}
