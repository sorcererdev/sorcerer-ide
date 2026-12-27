//! Whether the view is to read the document again, and when it asks for it.

/// Whether the document is to be read again, which is asked for once at a time. Only a push, or a
/// moment that has passed, begins a reading. A reply never does, so none leads to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadAgain {
    NotNeeded,
    /// It is asked for once a moment has passed, so that many changes make one reading.
    InAMoment,
    /// It is asked for once nothing else is awaited.
    Needed,
    /// Its reply is awaited.
    Asked,
}

impl ReadAgain {
    /// Something has shown that the copy is not in step. A reply on its way will do: what was told
    /// before it came is in it.
    pub(crate) fn needed(self) -> ReadAgain {
        match self {
            ReadAgain::NotNeeded | ReadAgain::InAMoment => ReadAgain::Needed,
            needed_or_asked => needed_or_asked,
        }
    }

    /// Something in the copy is in doubt, and can wait a moment. One that is to be asked for sooner
    /// will do.
    pub(crate) fn in_a_moment(self) -> ReadAgain {
        match self {
            ReadAgain::NotNeeded => ReadAgain::InAMoment,
            wanted_already => wanted_already,
        }
    }

    /// A reply has come: the one that was awaited, if one was.
    pub(crate) fn answered(self) -> ReadAgain {
        match self {
            ReadAgain::Asked => ReadAgain::NotNeeded,
            not_asked => not_asked,
        }
    }

    /// Whether a request is to be sent now or its reply is awaited.
    pub(crate) fn is_under_way(self) -> bool {
        matches!(self, ReadAgain::Needed | ReadAgain::Asked)
    }
}
