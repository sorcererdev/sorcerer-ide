//! What a person waits for while the core has not answered, and which of it has lasted so long that it is to be said. The
//! view has no clock: the window times each wait, and gives back the one that lasts.

/// One thing that the core has yet to say. Each has its number, so that two waits of a kind are never taken for the same:
/// with `u u` pressed, the answer to the first undo is request 7 and that to the second is request 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreWait {
    /// The answer to the request that was sent last. That for the versions of a definition is not among them while the panel
    /// waits for it.
    Answer { request: u64 },
    /// What the panel of the versions has asked for last, from the question on, sent or not.
    Versions { opening: u64, question: u64 },
    /// The end of the first reading of the repository, while this list is open that finds something in it.
    Repository { list: u64 },
}

/// Whether a wait has lasted so long that it is said. Until then nothing is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Waited {
    #[default]
    NotLong,
    Long,
}

/// The numbers of the waits, and those of them that have lasted long.
#[derive(Debug, Default)]
pub(crate) struct Waits {
    /// How many requests were sent, the watching of the document by each link among them.
    requests: u64,
    /// How often a list was opened that finds something in the repository, or had another core to wait for.
    lists: u64,
    /// Those that the window gave back. One that is over can be among them still, and nobody asks for it again.
    long: Vec<CoreWait>,
}

impl Waits {
    pub(crate) fn a_request_was_sent(&mut self) {
        self.requests += 1;
    }

    pub(crate) fn a_list_was_opened(&mut self) {
        self.lists += 1;
    }

    /// The document is asked for again, and an open list waits for what may be another core.
    pub(crate) fn the_link_was_opened_again(&mut self) {
        self.a_request_was_sent();
        self.a_list_was_opened();
    }

    /// That for the answer to the request that was sent last.
    pub(crate) fn for_the_answer(&self) -> CoreWait {
        CoreWait::Answer {
            request: self.requests,
        }
    }

    /// That of the list that was opened last.
    pub(crate) fn for_the_repository(&self) -> CoreWait {
        CoreWait::Repository { list: self.lists }
    }

    /// `wait`, which is one of those that there are `now`, has lasted long. What is over is forgotten.
    pub(crate) fn has_lasted_long(&mut self, wait: CoreWait, now: &[CoreWait]) {
        self.long.retain(|long| now.contains(long));
        self.long.push(wait);
    }

    pub(crate) fn waited(&self, wait: CoreWait) -> Waited {
        if self.long.contains(&wait) {
            Waited::Long
        } else {
            Waited::NotLong
        }
    }
}
