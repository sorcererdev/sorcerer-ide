//! The `tell_to_review` command of the protocol feature: tells the connections that watch what is to review in some
//! files.

use std::collections::BTreeSet;

use crate::protocol::main::Protocol;
use crate::protocol::messages::Push;
use crate::review::queries::lines_to_review::lines_to_review;
use crate::workspace::FilePath;

/// The `tell_to_review` command: pushes what is to review in each of `files` now, to every connection that watches,
/// whichever document it watches.
///
/// It is called after whatever changes that: by the thread that has the review follow a change, with the files that
/// `follow_changes` of `review` gives, and by the one that answers `Accept` or `Reject`, with the files of the rows. With
/// two lines in place of line 36 of version A every window is told of the lines `(36, 37)` after change 1, and once they
/// are accepted, of none.
///
/// The last one told of a file is right, whichever thread tells it: what is to review is read and put in line in one
/// go. It never waits for a client to read.
pub fn tell_to_review(protocol: &Protocol, files: &BTreeSet<FilePath>) {
    let _one_at_a_time = protocol.telling_what_is_to_review();
    for file in files {
        protocol.link.push(&push_of(protocol, file));
    }
}

fn push_of(protocol: &Protocol, file: &FilePath) -> Push {
    let marked = lines_to_review(&protocol.review, file);
    Push::ToReview {
        file: file.as_str().to_string(),
        change: marked.change.number_or_zero(),
        lines: marked.lines,
        taken_out: marked.taken_out,
    }
}
