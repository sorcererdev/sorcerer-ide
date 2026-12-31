//! The kept versions on the disk, read back: the kept versions port over Leyline's record.
//!
//! This is where Leyline's words become the feature's again.

use std::collections::BTreeMap;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sorcerer_leyline_record::{
    Author, AuthorId, Cause, Certainty, KeptStep, Known, Link, LocalRecord, Note, Parent, Place,
    RecordError, StepId, Stored,
};

use crate::history::internals::adapters::histories_folder::HistoriesFolder;
use crate::history::internals::adapters::leyline_versions::{
    OpenRecord, not_opened, not_recorded, records_in,
};
use crate::history::internals::adapters::record_opening::{HowFar, Opening};
use crate::history::internals::domain::kept_version::{
    Before, CameToBe, DefinitionNamed, GoesOnFrom, KeptVersion, MadeBy, TextOfAVersion, VersionId,
};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::internals::ports::kept_versions::KeptVersions;
use crate::workspace::FilePath;

/// The same record that `LeylineVersions` writes, open a second time: who reads does not wait for a write, which can take
/// 35 ms, nor for another program that writes. Only the opening does, and nobody waits for that longer than 100 ms.
pub struct LeylineReading {
    histories: HistoriesFolder,
    root: PathBuf,
    connection: Mutex<Connection>,
}

/// How far the reading of the record is. While one thread opens it no other one does.
#[derive(Default)]
enum Connection {
    #[default]
    Closed,
    /// It took too long for whoever asked.
    Opening(Opening),
    Open(Box<OpenRecord>),
}

impl LeylineReading {
    pub fn of_the_repository_at(root: &Path, histories: HistoriesFolder) -> LeylineReading {
        LeylineReading {
            histories,
            root: root.to_path_buf(),
            connection: Mutex::default(),
        }
    }

    /// What `read` finds in the record, and `None` where the project has none. After an error, and after a panic, the next
    /// one opens the record anew.
    fn reading<T>(
        &self,
        read: impl FnOnce(&LocalRecord) -> Result<T, RecordError>,
    ) -> Result<Option<T>, NotKept> {
        let connection = self.connection.lock();
        let mut connection = connection.unwrap_or_else(PoisonError::into_inner);
        let Some(open) = self.taken_open(&mut connection)? else {
            return Ok(None);
        };
        let found = read(&open.record).map_err(not_recorded)?;
        *connection = Connection::Open(open);
        Ok(Some(found))
    }

    /// The open record, taken out of `connection`. `None` where the project has none, as one that was deleted meanwhile.
    ///
    /// Where it takes longer to open than a person is to wait, that is refused and the opening goes on. There is one at a
    /// time, and the next question takes it up.
    fn taken_open(&self, connection: &mut Connection) -> Result<Option<Box<OpenRecord>>, NotKept> {
        if let Some(open) = self.open_by_now(connection) {
            return Ok(Some(open));
        }
        if !self.has_a_record()? {
            return Ok(None);
        }
        let opening = match mem::take(connection) {
            Connection::Opening(opening) => opening,
            _ => Opening::begun(&self.histories, &self.root),
        };
        match opening.in_a_moment() {
            HowFar::Ended(opened) => opened.map(Some),
            HowFar::NotYet(opening) => {
                *connection = Connection::Opening(opening);
                Err(in_use_just_now())
            }
        }
    }

    fn has_a_record(&self) -> Result<bool, NotKept> {
        let known = records_in(&self.histories)?.of_project(&self.root);
        Ok(!matches!(known.map_err(not_opened)?, Known::New { .. }))
    }

    /// The record that is open, or that an earlier question had opened and did not wait for, taken out of `connection`. What
    /// opening goes on stays in `connection`, and what is of no use any more goes: a record that is not the project's now, and
    /// the trouble that an opening met, which can be over since.
    fn open_by_now(&self, connection: &mut Connection) -> Option<Box<OpenRecord>> {
        let open = match mem::take(connection) {
            Connection::Closed => return None,
            Connection::Open(open) => open,
            Connection::Opening(opening) => match opening.by_now() {
                HowFar::Ended(opened) => opened.ok()?,
                HowFar::NotYet(opening) => {
                    *connection = Connection::Opening(opening);
                    return None;
                }
            },
        };
        open.is_still_of(&self.root).then_some(open)
    }
}

impl KeptVersions for LeylineReading {
    fn newest(&self, of: &DefinitionNamed, most: usize) -> Result<Vec<KeptVersion>, NotKept> {
        let found = self.reading(|record| {
            let Some(newest) = record.definition_at(of.file.as_str(), &of.name)? else {
                return Ok(Vec::new());
            };
            let steps = record.history(&newest.definition, most)?;
            StepsRead::of(record, steps).as_versions()
        })?;
        Ok(found.unwrap_or_default())
    }

    fn version(&self, id: VersionId) -> Result<Option<KeptVersion>, NotKept> {
        let found = self.reading(|record| {
            let step = record.step(&StepId(id.bytes()))?;
            let versions = StepsRead::of(record, step.into_iter().collect()).as_versions()?;
            Ok(versions.into_iter().next())
        })?;
        Ok(found.flatten())
    }

    fn text_of(&self, id: VersionId) -> Result<TextOfAVersion, NotKept> {
        let found = self.reading(|record| {
            let Some(kept) = record.step(&StepId(id.bytes()))? else {
                return Ok(TextOfAVersion::NotThere);
            };
            let Some(text) = kept.step.text else {
                return Ok(TextOfAVersion::Gone);
            };
            Ok(match record.text(&text)? {
                Stored::Bytes(bytes) => as_text(bytes),
                Stored::Erased { .. } | Stored::Missing(_) => TextOfAVersion::NotThere,
            })
        })?;
        Ok(found.unwrap_or(TextOfAVersion::NotThere))
    }
}

/// Some steps of the record on the way to versions, with what is read more than once.
struct StepsRead<'a> {
    record: &'a LocalRecord,
    steps: Vec<KeptStep>,
    /// Where each of the steps was.
    places: BTreeMap<StepId, Place>,
}

impl<'a> StepsRead<'a> {
    fn of(record: &'a LocalRecord, steps: Vec<KeptStep>) -> StepsRead<'a> {
        let places = steps.iter().map(|kept| (kept.id, kept.step.place.clone()));
        StepsRead {
            record,
            places: places.collect(),
            steps,
        }
    }

    /// Without a step at a path that no file of a repository can have.
    fn as_versions(&self) -> Result<Vec<KeptVersion>, RecordError> {
        let mut authors = BTreeMap::new();
        let mut versions = Vec::with_capacity(self.steps.len());
        for kept in &self.steps {
            let Some(note) = the_note_to_tell(kept) else {
                continue;
            };
            let by = self.who(&note.author, &mut authors)?;
            let before = self.before(kept)?;
            versions.extend(as_version(kept, note, by, before));
        }
        Ok(versions)
    }

    fn who(
        &self,
        id: &AuthorId,
        authors: &mut BTreeMap<[u8; 32], MadeBy>,
    ) -> Result<MadeBy, RecordError> {
        if let Some(known) = authors.get(&id.0) {
            return Ok(known.clone());
        }
        let by = match self.record.author(id)? {
            Some(Author::Person(person)) => MadeBy::Person { name: person.name },
            Some(Author::Agent { name, .. }) => MadeBy::Agent { program: name },
            Some(Author::Unknown) | None => MadeBy::NotKnown,
        };
        authors.insert(id.0, by.clone());
        Ok(by)
    }

    /// The step before of the same definition. Where there is none it is the one that this was copied or split off from. One
    /// at a path that no file of a repository can have is not shown.
    fn before(&self, kept: &KeptStep) -> Result<Before, RecordError> {
        let parents = kept.step.parents.as_slice();
        let of_link = |link: Link| parents.iter().find(|parent| parent.link == link);
        let Some(parent) = of_link(Link::Went).or_else(|| of_link(Link::CameFrom)) else {
            return Ok(Before::Nothing);
        };
        let place = match self.places.get(&parent.step) {
            Some(place) => Some(place.clone()),
            None => self.record.step(&parent.step)?.map(|kept| kept.step.place),
        };
        let from = place.as_ref().and_then(|place| goes_on_from(parent, place));
        Ok(from.map_or(Before::NotShown, Before::Version))
    }
}

/// Our own thread that records can have it for a moment too.
fn in_use_just_now() -> NotKept {
    NotKept::TryAgain {
        why: "it is in use just now. Ask again in a moment".to_string(),
    }
}

/// Several can have come to one version, on two machines or in two folders. Told is the earliest of whom somebody knows, or
/// else the earliest of all.
fn the_note_to_tell(kept: &KeptStep) -> Option<&Note> {
    let unknown = Author::Unknown.id();
    let known = kept.notes.iter().find(|note| note.author != unknown);
    known.or(kept.notes.first())
}

fn as_version(kept: &KeptStep, note: &Note, by: MadeBy, before: Before) -> Option<KeptVersion> {
    Some(KeptVersion {
        id: VersionId::new(kept.id.0),
        is: definition_at(&kept.step.place)?,
        is_gone: kept.step.text.is_none(),
        at: at_unix_milliseconds(note.at_unix_ms),
        by,
        came: came_to_be(&note.cause),
        before,
    })
}

fn goes_on_from(parent: &Parent, place: &Place) -> Option<GoesOnFrom> {
    Some(GoesOnFrom {
        id: VersionId::new(parent.step.0),
        was: definition_at(place)?,
        is_a_guess: parent.certainty == Certainty::Guessed,
    })
}

fn definition_at(place: &Place) -> Option<DefinitionNamed> {
    Some(DefinitionNamed {
        file: FilePath::new(&place.path).ok()?,
        name: place.name.clone(),
    })
}

fn came_to_be(cause: &Cause) -> CameToBe {
    match cause {
        Cause::Saved => CameToBe::Saved,
        Cause::ByAnAgent => CameToBe::ByAnAgent,
        Cause::FromTheDisk => CameToBe::FoundOnTheDisk,
        Cause::InACommit(_) => CameToBe::InACommit,
        Cause::PointedAt => CameToBe::BuiltOn,
        Cause::BroughtBack(_) => CameToBe::BroughtBack,
        Cause::FirstSeen => CameToBe::FirstSeen,
        Cause::CutAnew => CameToBe::ReadAnew,
        Cause::WhileUncut => CameToBe::WhileNotParsing,
    }
}

fn as_text(bytes: Vec<u8>) -> TextOfAVersion {
    String::from_utf8(bytes).map_or(TextOfAVersion::NotThere, TextOfAVersion::Text)
}

/// The other way than `unix_milliseconds`: a negative number is before 1970.
fn at_unix_milliseconds(milliseconds: i64) -> SystemTime {
    let long = Duration::from_millis(milliseconds.unsigned_abs());
    let at = if milliseconds < 0 {
        UNIX_EPOCH.checked_sub(long)
    } else {
        UNIX_EPOCH.checked_add(long)
    };
    at.unwrap_or(UNIX_EPOCH)
}
