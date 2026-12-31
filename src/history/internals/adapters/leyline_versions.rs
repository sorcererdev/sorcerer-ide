//! The store of the versions on the disk: the version store port over Leyline's record.
//!
//! This is where the feature's words become Leyline's.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sorcerer_leyline_record::{
    Author, Before, Cause, Change, ChangeId, HandedIn, Known, LocalRecord, Person, RecordError,
    RecordId, Records, StepId,
};

use crate::history::internals::adapters::histories_folder::HistoriesFolder;
use crate::history::internals::domain::change_to_keep::{
    By, FileOfAChange, How, PersonNamed, ReadyChange, WasThere,
};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::internals::ports::version_store::VersionStore;
use crate::workspace::FilePath;

/// The record of the repository at `root`, one SQLite file among those of all projects. It is opened at the first change,
/// and begun then where there is none: a project in which nothing changed has no record.
pub struct LeylineVersions {
    histories: HistoriesFolder,
    root: PathBuf,
    open: Mutex<Option<OpenRecord>>,
}

pub(super) struct OpenRecord {
    records: Records,
    id: Option<RecordId>,
    pub(super) record: LocalRecord,
}

impl LeylineVersions {
    pub fn of_the_repository_at(root: &Path, histories: HistoriesFolder) -> LeylineVersions {
        LeylineVersions {
            histories,
            root: root.to_path_buf(),
            open: Mutex::default(),
        }
    }

    /// Does `work` with the open record. That is taken out while it is used and put back only after work that went well. So
    /// after an error, and after a panic, the next work opens it anew.
    fn with_the_record<T>(
        &self,
        work: impl FnOnce(&mut LocalRecord) -> Result<T, RecordError>,
    ) -> Result<T, NotKept> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let still_there = open.take().filter(|open| open.is_still_of(&self.root));
        let mut used = match still_there {
            Some(open) => open,
            None => OpenRecord::of(&self.histories, &self.root)?,
        };
        let done = work(&mut used.record).map_err(not_recorded)?;
        *open = Some(used);
        Ok(done)
    }
}

impl VersionStore for LeylineVersions {
    fn keep(&self, change: &ReadyChange) -> Result<(), NotKept> {
        let change = as_leyline_has_it(change);
        self.with_the_record(|record| record.record_change(&change).map(drop))
    }

    /// Where the project has no record it has no file, and none is begun for the question.
    fn has(&self, file: &FilePath) -> Result<bool, NotKept> {
        let known = records_in(&self.histories)?.of_project(&self.root);
        if let Known::New { .. } = known.map_err(not_opened)? {
            return Ok(false);
        }
        self.with_the_record(|record| {
            let its_own_step = record.definition_at(file.as_str(), "")?;
            Ok(its_own_step.is_some())
        })
    }
}

impl OpenRecord {
    /// Opens the record of the repository at `root`, and begins one where there is none.
    pub(super) fn of(histories: &HistoriesFolder, root: &Path) -> Result<OpenRecord, NotKept> {
        let records = records_in(histories)?;
        let record = records.open(root).map_err(not_opened)?;
        let id = id_of_the_record(&records, root);
        Ok(OpenRecord {
            records,
            id,
            record,
        })
    }

    /// Whether the project has this record yet. The system lets a program write on in a file that was deleted, and nobody
    /// would ever find what is in it.
    pub(super) fn is_still_of(&self, root: &Path) -> bool {
        self.id.is_some() && self.id == id_of_the_record(&self.records, root)
    }
}

pub(super) fn records_in(histories: &HistoriesFolder) -> Result<Records, NotKept> {
    let records = histories.records();
    records.map_err(|why| NotKept::NoStore { why })
}

/// `None` where there is no record, or where it cannot be told.
fn id_of_the_record(records: &Records, root: &Path) -> Option<RecordId> {
    match records.of_project(root) {
        Ok(Known::This(id)) => Some(id),
        Ok(Known::New { .. }) | Err(_) => None,
    }
}

/// With a record that cannot be opened no change can be kept, whichever it is.
pub(super) fn not_opened(error: RecordError) -> NotKept {
    let why = why_text(&error);
    if error.helps_to_try_again() {
        NotKept::TryAgain { why }
    } else {
        NotKept::NoStore { why }
    }
}

/// The record was opened, so an error for good is mostly one of this change. The first two are of the record: a newer
/// program may have carried it over to its own format meanwhile.
pub(super) fn not_recorded(error: RecordError) -> NotKept {
    let why = why_text(&error);
    match error {
        RecordError::Newer { .. } | RecordError::Damaged(_) => NotKept::NoStore { why },
        _ if error.helps_to_try_again() => NotKept::TryAgain { why },
        _ => NotKept::Refused { why },
    }
}

/// The error for a person. What they need first is first, and the long path of the record is last, as a window cuts off the
/// end of a title.
fn why_text(error: &RecordError) -> String {
    match error {
        RecordError::Newer {
            file,
            format,
            known,
        } => format!(
            "a newer version of the editor wrote it. It has the format {format}, and this one reads up to {known}. \
             It was not touched: {file}"
        ),
        RecordError::NotARecord(file) => {
            format!("it is broken or is no history. It was not touched: {file}")
        }
        RecordError::Damaged(what) => format!("it is damaged. Keep its file: {what}"),
        RecordError::BadList { file, why } => format!(
            "the file that says of which project it is cannot be read. The history is another file, beside it. Once \
             this one is taken away, a project with Git is known again, and one without Git begins anew: {file} ({why})"
        ),
        other => other.to_string(),
    }
}

fn as_leyline_has_it(ready: &ReadyChange) -> Change {
    let change = &ready.change;
    let (author, cause) = author_and_cause(&change.by, change.how, ready.person.as_ref());
    Change {
        id: ChangeId(ready.id),
        files: change.files.iter().map(handed_in).collect(),
        author,
        at_unix_ms: unix_milliseconds(change.at),
        cause,
    }
}

/// Leyline refuses an author with a cause that does not fit, so the two are chosen together. An agent's session is the 16
/// bytes that were drawn for it, as 32 hex characters.
fn author_and_cause(by: &By, how: How, person: Option<&PersonNamed>) -> (Author, Cause) {
    match (by, person) {
        (By::ThePerson, Some(person)) => {
            let cause = match how {
                How::BuiltOn => Cause::PointedAt,
                How::BroughtBack(version) => Cause::BroughtBack(StepId(version.bytes())),
                How::Saved | How::ByAnAgent | How::OnTheDisk => Cause::Saved,
            };
            (Author::Person(named(person)), cause)
        }
        (By::Agent(agent), Some(person)) => {
            let agent = Author::Agent {
                name: agent.program.clone(),
                session: format!("{:032x}", u128::from_be_bytes(agent.drawn)),
                worked_for: named(person),
            };
            (agent, Cause::ByAnAgent)
        }
        (By::Nobody, _) | (_, None) => (Author::Unknown, Cause::FromTheDisk),
    }
}

fn named(person: &PersonNamed) -> Person {
    Person {
        name: person.name.clone(),
        email: person.email.clone(),
    }
}

fn handed_in(one: &FileOfAChange) -> HandedIn {
    HandedIn {
        path: one.file.as_str().to_string(),
        before: match &one.before {
            WasThere::Text(text) => Before::Held(text.to_string().into_bytes()),
            WasThere::NoFile => Before::NoFile,
            WasThere::NotKnown => Before::NotKnown,
        },
        after: one.after.as_ref().map(|text| text.to_string().into_bytes()),
    }
}

/// Before 1970 it is a negative number.
fn unix_milliseconds(at: SystemTime) -> i64 {
    let milliseconds = |long: Duration| i64::try_from(long.as_millis()).unwrap_or(i64::MAX);
    match at.duration_since(UNIX_EPOCH) {
        Ok(since) => milliseconds(since),
        Err(before) => -milliseconds(before.duration()),
    }
}
