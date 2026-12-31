//! The `versions_at` query of the history feature: the versions of the definition at a place.

use std::collections::BTreeMap;
use std::panic::resume_unwind;
use std::thread;
use std::time::SystemTime;

use crate::history::internals::domain::history_refusal::{HistoryRefusal, cannot_be_read_text};
use crate::history::internals::domain::kept_version::{
    DefinitionNamed, KeptVersion, TextOfAVersion, VersionId,
};
use crate::history::internals::domain::line::IsKept;
use crate::history::internals::domain::lines_counted::LinesCounted;
use crate::history::internals::domain::named_parts::{InTheStore, NamedPart, TextInParts};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::main::History;
use crate::history::queries::is_it_kept::is_it_kept;
use crate::history::queries::is_never_kept::is_never_kept;
use crate::history::queries::place_now::{HistoryPlace, PlaceNow, place_now};
use crate::history::queries::that_may_be_shown::that_may_be_shown;
use crate::kernel::hash::Hash;

use crate::workspace::FilePath;

/// How many versions are given at most, however many are asked for.
pub const MOST_VERSIONS: usize = 1_000;

/// How many lines are read at most for the counts of one answer. A person waits for the list, and the counts are the
/// smaller part of it. The versions below have none then: those of a definition of 200 lines have them for the last 100.
const MOST_LINES_READ: usize = 20_000;

/// What the caller asks `versions_at` for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionsAtRequest {
    pub place: HistoryPlace,
    /// How many versions at most, the newest first.
    pub most: usize,
}

/// The versions of one definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionsFound {
    /// The definition as it is called in the text of now.
    pub of: DefinitionNamed,
    /// The hash of the text that it has now, by which `bring_back` knows that a person who chooses a version has read it.
    pub seen: Hash,
    /// What it is in plain words, such as `function`. Empty for a file of a language that is not known here.
    pub kind: String,
    /// When this was asked, by which a person reads the times.
    pub asked_at: SystemTime,
    /// There when the text of now is not that of the newest version.
    pub now: Option<TextNow>,
    /// The newest first.
    pub versions: Vec<VersionWithCounts>,
    /// Whether there are older ones than these.
    pub more: bool,
    /// Why there is no version, or why the newest changes may be missing, for a person to read. `None` when all is well.
    pub why: Option<String>,
}

/// The text of now, which no version has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextNow {
    /// Whether the file is not saved. A file that is, is on its way to the history.
    pub is_unsaved: bool,
    /// From the newest version to it. `None` where there is none, or where they are too long to count.
    pub counts: Option<LinesCounted>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionWithCounts {
    pub version: KeptVersion,
    /// From the version before to this one. `None` where that one is not known, and where they are too long to count.
    pub counts: Option<LinesCounted>,
}

/// The `versions_at` query: the versions of the smallest definition around the place, the newest first, by whom each is and
/// how it came to be.
///
/// 1. Find the place in the file as it is now, unsaved edits included, and the definition around it. It is the file itself
///    where there is no smaller one, and where the file does not parse.
/// 2. Find which definition of the history that is, by its name and, where several have one name, by its text.
/// 3. Read its newest versions, without those of a file that Git ignores.
/// 4. Say whether the text of now is in the history, and count the lines that each version changed.
///
/// The cursor in `now` of `fixed_clock.rs`, saved three times, gives three versions of `impl Clock for FixedClock.now`. For
/// a file that has no history, and one that cannot be read, the answer has no versions and says why.
///
/// A query changes nothing and never calls a command, so it can run while a command is running and while a change is
/// written. It begins no store.
pub fn versions_at(
    history: &History,
    request: &VersionsAtRequest,
) -> Result<VersionsFound, HistoryRefusal> {
    let place = place_now(history, &request.place)?;
    if let Some(never) = is_never_kept(history, &place.file) {
        let asked = Asked::about(history, place);
        return Ok(asked.without_versions(None, never.text().to_string()));
    }
    let stored = match text_in_the_store(history, &place.file) {
        Ok(stored) => stored,
        Err(not_read) => {
            let asked = Asked::about(history, place);
            return Ok(asked.without_versions(None, cannot_be_read_text(&not_read.why())));
        }
    };
    let (asked, stored) = both_in_parts(history, place, stored);
    let most = request.most.clamp(1, MOST_VERSIONS);
    Ok(
        match newest_versions(history, &asked, stored.as_ref(), most) {
            Ok(newest) => asked.with(history, newest),
            Err(NoVersions::CannotBeRead(why)) => {
                asked.without_versions(None, cannot_be_read_text(&why))
            }
            Err(NoVersions::OneOfSeveral) => {
                let now = asked.now(None);
                asked.without_versions(Some(now), one_of_several_text(&asked.of.name))
            }
        },
    )
}

/// The definition that a person asks about, in the text of now.
struct Asked {
    of: DefinitionNamed,
    part: NamedPart,
    whole: TextInParts,
    is_unsaved: bool,
    at: SystemTime,
}

/// The versions that were read, and whether there are older ones.
struct Newest {
    versions: Vec<KeptVersion>,
    more: bool,
}

enum NoVersions {
    CannotBeRead(String),
    OneOfSeveral,
}

impl From<NotKept> for NoVersions {
    fn from(not_read: NotKept) -> NoVersions {
        NoVersions::CannotBeRead(not_read.why())
    }
}

fn newest_versions(
    history: &History,
    asked: &Asked,
    stored: Option<&TextInParts>,
    most: usize,
) -> Result<Newest, NoVersions> {
    let none = Newest {
        versions: Vec::new(),
        more: false,
    };
    let Some(stored) = stored else {
        return Ok(none);
    };
    let name = match asked.whole.found_in(&asked.part, stored) {
        InTheStore::Named(name) => name,
        InTheStore::NotYet => return Ok(none),
        InTheStore::OneOfSeveral => return Err(NoVersions::OneOfSeveral),
    };
    let named = DefinitionNamed {
        file: asked.of.file.clone(),
        name,
    };
    let read = history.kept.newest(&named, most + 1)?;
    let more = read.len() > most;
    let newest = read.into_iter().take(most).collect();
    Ok(Newest {
        versions: that_may_be_shown(history, newest),
        more,
    })
}

/// The text of the file that the store has last, in its definitions. `None` where it does not have the file.
fn text_in_the_store(history: &History, file: &FilePath) -> Result<Option<String>, NotKept> {
    let newest = history
        .kept
        .newest(&DefinitionNamed::whole(file.clone()), 1)?;
    let Some(newest) = newest.first() else {
        return Ok(None);
    };
    Ok(match history.kept.text_of(newest.id)? {
        TextOfAVersion::Text(text) => Some(text),
        TextOfAVersion::Gone | TextOfAVersion::NotThere => None,
    })
}

/// What is asked about, and the definitions of the text that the store has last.
///
/// To cut a text of 6,000 lines takes 22 ms, and a person waits. So one text is cut once, and two are cut at the same time.
fn both_in_parts(
    history: &History,
    place: PlaceNow,
    stored: Option<String>,
) -> (Asked, Option<TextInParts>) {
    let Some(stored) = stored else {
        return (Asked::about(history, place), None);
    };
    if stored == place.text {
        let asked = Asked::about(history, place);
        let stored = asked.whole.clone();
        return (asked, Some(stored));
    }
    let file = place.file.clone();
    thread::scope(|scope| {
        let stored = scope.spawn(|| history.names.in_parts(&file, stored));
        let asked = Asked::about(history, place);
        let stored = stored.join().unwrap_or_else(|panic| resume_unwind(panic));
        (asked, Some(stored))
    })
}

impl Asked {
    fn about(history: &History, place: PlaceNow) -> Asked {
        let whole = history.names.in_parts(&place.file, place.text);
        let part = whole.around(place.byte).clone();
        Asked {
            of: DefinitionNamed {
                file: place.file,
                name: part.name.clone(),
            },
            part,
            whole,
            is_unsaved: place.is_unsaved,
            at: history.clock.now(),
        }
    }

    fn text(&self) -> &str {
        &self.whole.text[self.part.bytes.clone()]
    }

    fn now(&self, counts: Option<LinesCounted>) -> TextNow {
        TextNow {
            is_unsaved: self.is_unsaved,
            counts,
        }
    }

    fn without_versions(&self, now: Option<TextNow>, why: String) -> VersionsFound {
        VersionsFound {
            of: self.of.clone(),
            seen: Hash::of(&[self.text().as_bytes()]),
            kind: self.part.kind.clone(),
            asked_at: self.at,
            now,
            versions: Vec::new(),
            more: false,
            why: Some(why),
        }
    }

    fn with(&self, history: &History, newest: Newest) -> VersionsFound {
        let not_kept = match is_it_kept(history) {
            IsKept::NotKept { why } => Some(not_kept_text(&why)),
            IsKept::Kept | IsKept::NothingYet => None,
        };
        let Some(last) = newest.versions.first().map(|last| last.id) else {
            let why = not_kept.unwrap_or_else(|| not_there_yet_text(self.is_unsaved).to_string());
            return self.without_versions(Some(self.now(None)), why);
        };
        let mut texts = TextsRead::default();
        let now = match texts.of(history, last) {
            Some(text) if text == self.text() => None,
            Some(text) => Some(self.now(LinesCounted::between(&text, self.text()))),
            None => None,
        };
        let versions = newest.versions.into_iter();
        let versions = versions.map(|version| VersionWithCounts {
            counts: texts.counts_of(history, &version),
            version,
        });
        VersionsFound {
            of: self.of.clone(),
            seen: Hash::of(&[self.text().as_bytes()]),
            kind: self.part.kind.clone(),
            asked_at: self.at,
            now,
            versions: versions.collect(),
            more: newest.more,
            why: not_kept,
        }
    }
}

/// The texts of the versions of one answer. Each is read once, though the text after one change is the one before the next.
#[derive(Default)]
struct TextsRead {
    read: BTreeMap<VersionId, Option<String>>,
    lines: usize,
    /// Whether no other text is read: enough lines were, or one text could not be read. Each of up to 100 others could have
    /// the person wait as long as that one did.
    is_at_the_end: bool,
}

impl TextsRead {
    /// The text of a version, empty for one that is the end of its definition. `None` where it is not there, or cannot be
    /// read now, and once enough was read.
    fn of(&mut self, history: &History, id: VersionId) -> Option<String> {
        if let Some(text) = self.read.get(&id) {
            return text.clone();
        }
        if self.is_at_the_end {
            return None;
        }
        let kept = history.kept.text_of(id);
        self.is_at_the_end = kept.is_err();
        let text = match kept {
            Ok(TextOfAVersion::Text(text)) => Some(text),
            Ok(TextOfAVersion::Gone) => Some(String::new()),
            Ok(TextOfAVersion::NotThere) | Err(_) => None,
        };
        self.lines += text.as_ref().map_or(0, |text| text.lines().count());
        self.is_at_the_end |= self.lines > MOST_LINES_READ;
        self.read.insert(id, text.clone());
        text
    }

    fn counts_of(&mut self, history: &History, version: &KeptVersion) -> Option<LinesCounted> {
        if version.has_nothing_to_compare_with() {
            return None;
        }
        let after = self.of(history, version.id)?;
        let before = match version.goes_on_from() {
            Some(from) => self.of(history, from.id)?,
            None => String::new(),
        };
        LinesCounted::between(&before, &after)
    }
}

fn not_kept_text(why: &str) -> String {
    format!("the history is not kept now: {why}")
}

fn not_there_yet_text(is_unsaved: bool) -> &'static str {
    if is_unsaved {
        "nothing is in the history under this name yet. Save the file, also if you gave it another name"
    } else {
        "nothing is in the history of this yet"
    }
}

fn one_of_several_text(name: &str) -> String {
    format!(
        "several are called {name} and the file is not saved, so which versions are its own cannot be told. Save the file"
    )
}
