//! The `read_the_repository` command of the definitions feature: brings its list up to date.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use crate::definitions::internals::domain::repository::{HowRead, ReadFile, Repository, What};
use crate::definitions::main::Definitions;
use crate::workspace::Refusal;
use crate::workspace::queries::every_file::every_file;
use crate::workspace::queries::file_mark::file_mark;
use crate::workspace::queries::text_and_definitions::{
    TextAndDefinitionsRequest, text_and_definitions,
};

/// How many files are read before those who search see them.
const FILES_IN_A_PART: usize = 256;

/// The most bytes of a file whose definitions are looked for: 2 MB. A longer one, such as a table that a program wrote,
/// takes too long to parse. It has no definitions, and its text is searched all the same.
pub const LONGEST_FILE_PARSED: usize = 2_000_000;

/// The most bytes of a file that is read at all: 16 MB. A longer one is listed as a file and nothing more, and no byte of
/// it is read.
const LONGEST_FILE_READ: u64 = 16_000_000;

/// The `read_the_repository` command: lists the files of the repository, and reads the text and the definitions of each
/// that is other than it was read last. Every other file is only asked for its mark, so the second reading of a
/// repository where one file was saved reads one file.
/// A file of any language is read, as its text is searched. One over 2 MB is not parsed, so it has no definitions, and
/// one over 16 MB is not read at all. One that does not parse now keeps the definitions that it was last read with. One
/// that cannot be read keeps all that is known of it, is among `FoundRows::not_read`, and is tried again each time.
/// A file that Git ignores is listed and never read: it has no text and no definitions here.
///
/// Those who search find what is read so far. `tell` is called with `Files` when other files are there than before, with
/// `Definitions` when any was read or is gone, and with both by the first reading: from then on a search misses nothing.
/// No lock is held that a search needs while it is called.
///
/// Refused when the files cannot be listed; the list stays as it was. When there was none yet a search is refused from
/// then on, and both are told too, so that nobody waits for a reading to end. It ends early, at the next 256 files, once
/// `end_readings` was called. Two readings never run at once: the second waits.
pub fn read_the_repository(definitions: &Definitions, tell: impl Fn(What)) -> Result<(), Refusal> {
    let _reading = definitions.one_reading_at_a_time.lock();
    let before = definitions.list.now().unwrap_or_default();
    let listed = with_the_files_there_are(definitions, &before).inspect_err(|refusal| {
        if definitions.list.is_refused_from_now_on(refusal) {
            tell(What::Files);
            tell(What::Definitions);
        }
    })?;
    if !before.is_complete(What::Files) || !listed.has_the_files_of(&before) {
        tell(What::Files);
    }
    let Some(read) = with_every_file_read(definitions, &listed) else {
        return Ok(());
    };
    let nothing_new = Arc::ptr_eq(&read, &listed) && listed.has_every_file_of(&before);
    if !before.is_complete(What::Definitions) || !nothing_new {
        definitions.list.swap_in(Arc::new(read.all_read()));
        tell(What::Definitions);
    }
    Ok(())
}

/// The repository with the files that are there now, which those who search see from here on.
fn with_the_files_there_are(
    definitions: &Definitions,
    before: &Repository,
) -> Result<Arc<Repository>, Refusal> {
    let there_are = every_file(&definitions.workspace)?;
    let listed = Arc::new(before.with_files(there_are.kept, there_are.ignored));
    definitions.list.swap_in(Arc::clone(&listed));
    Ok(listed)
}

/// The repository once every file was read that is other than before: `listed` itself when none is. `None` when readings
/// ended meanwhile.
fn with_every_file_read(
    definitions: &Definitions,
    listed: &Arc<Repository>,
) -> Option<Arc<Repository>> {
    let count = listed.number_of_files();
    let mut parts = (0..count)
        .step_by(FILES_IN_A_PART)
        .map(|first| first..count.min(first + FILES_IN_A_PART));
    parts.try_fold(Arc::clone(listed), |so_far, part| {
        if definitions.list.have_ended() {
            return None;
        }
        let read = files_read(definitions, &so_far, part);
        if read.is_empty() {
            return Some(so_far);
        }
        let with_the_part = Arc::new(so_far.with_read(read));
        definitions.list.swap_in(Arc::clone(&with_the_part));
        Some(with_the_part)
    })
}

/// The files of `part` that are other than after the last reading, each with its place. One whose reading panics is one
/// that has failed, and is tried again by the next reading.
fn files_read(
    definitions: &Definitions,
    repository: &Repository,
    part: Range<usize>,
) -> Vec<(usize, HowRead)> {
    let read = Mutex::new(BTreeMap::new());
    definitions.workers.do_each(part.len(), &|number| {
        let place = part.start + number;
        let how = read_if_it_is_another(definitions, repository, place);
        let mut read = read.lock().unwrap_or_else(PoisonError::into_inner);
        read.insert(place, how);
    });
    let mut read = read.into_inner().unwrap_or_else(PoisonError::into_inner);
    // A reading that panicked has left nothing.
    part.map(|place| (place, read.remove(&place).unwrap_or(HowRead::Failed)))
        .filter(|(place, how)| repository.is_news(*place, how))
        .collect()
}

/// Reads the file at `place`, unless it has the mark that it was read with last. A file that cannot be read stays as
/// it was.
fn read_if_it_is_another(
    definitions: &Definitions,
    repository: &Repository,
    place: usize,
) -> HowRead {
    let (path, last_mark) = repository.file_at(place);
    // The mark comes first: a file that changes while it is read then has another one next time, and is read again.
    let mark = match file_mark(&definitions.workspace, path) {
        Ok(Some(mark)) => mark,
        Ok(None) => return HowRead::AsBefore,
        Err(refusal) => return with_no_text(&refusal),
    };
    if last_mark == Some(&mark) {
        return HowRead::AsBefore;
    }
    if mark.length() > LONGEST_FILE_READ {
        return HowRead::Anew(ReadFile::without_text(mark));
    }
    let request = TextAndDefinitionsRequest {
        file: path.clone(),
        longest_parsed: LONGEST_FILE_PARSED,
    };
    match text_and_definitions(&definitions.workspace, &request) {
        Ok(read) => HowRead::Anew(repository.file_read_anew(place, mark, read)),
        Err(Refusal::NotUtf8 { .. }) => HowRead::Anew(ReadFile::without_text(mark)),
        Err(refusal) => with_no_text(&refusal),
    }
}

/// Only a disk that cannot say is a failure. Any other refusal says that no file of the repository is there: it went a
/// moment ago, or it is a link that leads out of the repository.
fn with_no_text(refusal: &Refusal) -> HowRead {
    match refusal {
        Refusal::Disk { .. } => HowRead::Failed,
        _ => HowRead::AsBefore,
    }
}
