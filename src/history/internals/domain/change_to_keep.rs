//! A change on its way to the store: which files went from what to what, by whom, how and when.

use std::collections::BTreeSet;
use std::time::SystemTime;

use crate::agents::WhoItIs;
use crate::kernel::text::Text;
use crate::workspace::FilePath;

use super::kept_version::VersionId;
use super::left_out::LeftOut;

/// The longest text that is kept, in bytes. A longer one is most often written by a program.
const LONGEST_KEPT: usize = 2_000_000;

/// What was at a file's path before a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WasThere {
    Text(Text),
    NoFile,
    /// Nobody can say. The store then names nobody as the author of what is there after the change.
    NotKnown,
}

/// One file of a change: what was there before, and what is there after it, `None` for no file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileOfAChange {
    pub file: FilePath,
    pub before: WasThere,
    pub after: Option<Text>,
}

/// Who made a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    ThePerson,
    Agent(WhoItIs),
    /// It was found on the disk, or who made it is not known.
    Nobody,
}

/// How a change came to be one that is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The person had it written to the disk.
    Saved,
    /// The person had not saved it, and then an agent changed the file, deleted it or renamed it, or the person had an old
    /// version brought back.
    BuiltOn,
    /// The person had the text of this version brought back.
    BroughtBack(VersionId),
    ByAnAgent,
    /// It was found on the disk. A change by nobody always is.
    OnTheDisk,
}

/// A change as it waits in line. It has at least one file, and each file of it went to something else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeInLine {
    pub files: Vec<FileOfAChange>,
    pub by: By,
    pub how: How,
    pub at: SystemTime,
}

/// Whose commits this folder would make, as Git writes a person: a name and an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonNamed {
    pub name: String,
    pub email: String,
}

/// A change as it is handed to the store, each time word for word the same: a store knows by `id` that it has it already,
/// and refuses another change under the same id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadyChange {
    /// Random bytes that were drawn for this change alone.
    pub id: [u8; 16],
    pub change: ChangeInLine,
    /// Who made it, or for whom the agent worked that did. It is `None` where the change is by nobody.
    pub person: Option<PersonNamed>,
}

impl FileOfAChange {
    /// Whether it says that something became something else. A text that is as before says nothing, and neither does a
    /// file that is not there where nobody knows whether one was.
    fn says_something(&self) -> bool {
        match (&self.before, &self.after) {
            (WasThere::Text(before), Some(after)) => before != after,
            (WasThere::NoFile | WasThere::NotKnown, None) => false,
            (WasThere::Text(_), None) | (WasThere::NoFile | WasThere::NotKnown, Some(_)) => true,
        }
    }

    /// The same file with nothing said of a text before that is too long to keep.
    fn without_a_long_text_before(self) -> FileOfAChange {
        match &self.before {
            WasThere::Text(before) if before.len() > LONGEST_KEPT => self.with_nobody_named(),
            _ => self,
        }
    }

    fn with_nobody_named(self) -> FileOfAChange {
        FileOfAChange {
            before: WasThere::NotKnown,
            ..self
        }
    }

    /// Whether the text after it is over 2 MB.
    pub fn is_too_long(&self) -> bool {
        self.after
            .as_ref()
            .is_some_and(|text| text.len() > LONGEST_KEPT)
    }
}

impl ChangeInLine {
    /// The change of those of `files` that became something else. `None` where none did, as when a person typed a word and
    /// took it out again.
    pub fn of(files: Vec<FileOfAChange>, by: By, how: How, at: SystemTime) -> Option<ChangeInLine> {
        let files: Vec<_> = files
            .into_iter()
            .filter(FileOfAChange::says_something)
            .collect();
        (!files.is_empty()).then_some(ChangeInLine { files, by, how, at })
    }

    /// The change without the files in `stay_out`. `None` where no file is left.
    ///
    /// A rename is a file that went and one that came with its text. Where the one that went is left out, as `.env` is when
    /// it becomes `notes.txt`, the one that came has a text that nobody knows the author of: what was there before is then
    /// not known, and no one is named for all of it. It is not known either where the last change of a path was left out.
    pub fn without(
        self,
        stay_out: &BTreeSet<FilePath>,
        left_out_before: &LeftOut,
    ) -> Option<ChangeInLine> {
        let (out, kept): (Vec<_>, Vec<_>) = self
            .files
            .into_iter()
            .partition(|one| stay_out.contains(&one.file));
        let one_that_went_is_out = out.iter().any(|one| one.after.is_none());
        let files = kept.into_iter().map(|one| match one.before {
            WasThere::NoFile if one_that_went_is_out => one.with_nobody_named(),
            WasThere::Text(_) if left_out_before.has(&one.file) => one.with_nobody_named(),
            _ => one.without_a_long_text_before(),
        });
        ChangeInLine::of(files.collect(), self.by, self.how, self.at)
    }
}

impl ReadyChange {
    /// `change` as it is handed in from now on, for `person`. Without a person nobody is named, for an agent's change
    /// neither: an agent works for somebody.
    pub fn of(change: ChangeInLine, id: [u8; 16], person: Option<PersonNamed>) -> ReadyChange {
        if person.is_none() || change.by == By::Nobody {
            let change = ChangeInLine {
                by: By::Nobody,
                how: How::OnTheDisk,
                ..change
            };
            return ReadyChange {
                id,
                change,
                person: None,
            };
        }
        ReadyChange { id, change, person }
    }
}
