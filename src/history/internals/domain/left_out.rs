//! The paths whose text is not to be kept, so that it does not go in as what was there before either.

use std::collections::BTreeSet;

use crate::workspace::FilePath;

use super::change_to_keep::{ChangeInLine, FileOfAChange};

/// Each path whose last change was left out, with the text that this change gave it.
///
/// A change says what was there before it, too. So once `.env` is no longer ignored, its next change would bring the text
/// from the time when it was. Of a path that is in here nobody says what was there before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    paths: BTreeSet<FilePath>,
}

impl LeftOut {
    pub fn has(&self, file: &FilePath) -> bool {
        self.paths.contains(file)
    }

    /// These paths after `change`, of which the files in `stay_out` were left out. A path is here until a text of it goes
    /// in, or until it has no file.
    pub fn after(mut self, change: &ChangeInLine, stay_out: &BTreeSet<FilePath>) -> LeftOut {
        for FileOfAChange { file, after, .. } in &change.files {
            if after.is_some() && stay_out.contains(file) {
                self.paths.insert(file.clone());
            } else {
                self.paths.remove(file);
            }
        }
        self
    }
}
