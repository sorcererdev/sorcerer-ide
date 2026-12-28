//! How a command ended: the files to keep, what to announce, and the reply.

use super::author::Event;
use super::open_files::OpenFiles;
use super::refusal::Refusal;

/// What a command gives back when it is run on the open files (see `OpenFilesCell::change`).
///
/// A refused command may still have files to keep and events to announce. With the file rewritten
/// on the disk as version D, a replace that names a node of version A is refused as `ReadAgain`,
/// `open` holds D, and `events` is the one change from A to D by the disk.
pub struct Outcome<T> {
    /// The open files after the command.
    pub open: OpenFiles,
    /// What happened to them, in order.
    pub events: Vec<Event>,
    pub reply: Result<T, Refusal>,
}

impl<T> Outcome<T> {
    /// The command did what was asked.
    pub fn done(open: OpenFiles, events: Vec<Event>, reply: T) -> Outcome<T> {
        Outcome {
            open,
            events,
            reply: Ok(reply),
        }
    }

    /// The command was refused, after the `events` that `open` keeps all the same: a change the
    /// look took in from the disk, a file it found gone, or the files a save wrote before it stopped. Often
    /// there are none.
    pub fn refused(open: OpenFiles, events: Vec<Event>, refusal: Refusal) -> Outcome<T> {
        Outcome {
            open,
            events,
            reply: Err(refusal),
        }
    }
}

impl Outcome<Vec<Event>> {
    /// The command did what was asked, and its reply is the events.
    pub fn told(open: OpenFiles, events: Vec<Event>) -> Outcome<Vec<Event>> {
        Outcome::done(open, events.clone(), events)
    }
}
