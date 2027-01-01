//! The `find` query of the definitions feature: the definitions, the files or the lines that have what was typed.

use std::sync::{Mutex, PoisonError};

use crate::definitions::internals::domain::lines_found::{FirstRows, MOST_LINES};
use crate::definitions::internals::domain::repository::{
    FoundRow, IgnoredFiles, Repository, Rest, What, with_the_file_first,
};
use crate::definitions::main::Definitions;
use crate::kernel::sought::Sought;
use crate::workspace::queries::file_to_git::file_to_git;
use crate::workspace::{FilePath, Refusal, ToGit};

/// What a person looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindRequest {
    pub what: What,
    /// For definitions and files, words with spaces between them, such as `now clock`, and empty for the first ones there
    /// are. For lines, a text that is on one line, with its blanks, and nothing is found when it is empty.
    pub typed: String,
    /// Whether files that Git ignores are found, where files are looked for.
    pub ignored: IgnoredFiles,
}

/// What was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRows {
    /// The best 50 at most, the best first. Of lines the first 200, in the order of the files and of their lines.
    pub rows: Vec<FoundRow>,
    /// Whether the repository was read to its end at least once. Until then there may be more.
    pub complete: bool,
    /// Whether more were found than `rows` has.
    pub rest: Rest,
    /// The files whose last reading failed, in path order: what is found in them may be old or missing. None where files
    /// were looked for, as a path is known without a reading.
    pub not_read: Vec<FilePath>,
}

/// The `find` query: the definitions, the files or the lines of the repository that have what was typed.
///
/// `now` finds the definition `now`, then `now_or_never`, `run_now`, `unknown` and `narrow`. `now clock` finds only those
/// that also have `clock` in their long name or their path. A small letter is found in any case, a capital only as itself.
///
/// Lines are found by the rules of `/`: a plain text, in any case unless it has a capital. `self.time` finds the line 36 of
/// version A of `src/platform/adapters/fixed_clock.rs`, in `FixedClock::now`.
///
/// A person finds the files that Git ignores too, below every other: the list has them, but for those of an ignored folder
/// with more than 1,000. A line that is the whole path of a file finds that file first, wherever it is: with
/// `target/debug/build.log` typed, the disk is asked for that one file.
///
/// It searches the list as it was read last, and reads no file. Refused when the files could never be listed.
///
/// A query changes nothing and never calls a command, so it can run while a command is running.
pub fn find(definitions: &Definitions, request: &FindRequest) -> Result<FoundRows, Refusal> {
    let repository = definitions.list.now()?;
    let (rows, rest) = match request.what {
        What::Definitions => repository.found(request.what, &request.typed, request.ignored),
        What::Files => files_found(definitions, &repository, request),
        What::Lines => match Sought::of(&request.typed) {
            Some(sought) => first_lines_with(definitions, &repository, &sought),
            None => (Vec::new(), Rest::Nothing),
        },
    };
    Ok(FoundRows {
        rows,
        complete: repository.is_complete(request.what),
        rest,
        not_read: match request.what {
            What::Definitions | What::Lines => repository.not_read(),
            What::Files => Vec::new(),
        },
    })
}

/// The files of the list that have what was typed. For a person the file whose whole path that is comes first.
fn files_found(
    definitions: &Definitions,
    repository: &Repository,
    request: &FindRequest,
) -> (Vec<FoundRow>, Rest) {
    let found = repository.found(What::Files, &request.typed, request.ignored);
    let whole_path = match request.ignored {
        IgnoredFiles::Found => FilePath::new(request.typed.trim()).ok(),
        IgnoredFiles::LeftOut => None,
    };
    let whole_path = whole_path.filter(|path| !path.is_the_editors_own());
    let Some(path) = whole_path else {
        return found;
    };
    match to_git_wherever_it_is(definitions, repository, &path) {
        Some(to_git) => with_the_file_first(&path, to_git, found),
        None => found,
    }
}

/// Whether Git ignores the file at `path`. The disk is asked where the list does not have it: it may be in an ignored
/// folder with too many files. `None` when no file is there, or the disk cannot say, as most of what is typed is no path.
fn to_git_wherever_it_is(
    definitions: &Definitions,
    repository: &Repository,
    path: &FilePath,
) -> Option<ToGit> {
    let on_the_disk = || file_to_git(&definitions.workspace, path).ok().flatten();
    repository.to_git(path).or_else(on_the_disk)
}

/// The first lines of the repository that have `sought`. Many files are searched at once, and no file is once enough lines
/// of those before it are known.
fn first_lines_with(
    definitions: &Definitions,
    repository: &Repository,
    sought: &Sought,
) -> (Vec<FoundRow>, Rest) {
    let first_rows = Mutex::new(FirstRows::default());
    let now = || first_rows.lock().unwrap_or_else(PoisonError::into_inner);
    let files = repository.number_of_files();
    definitions.workers.do_each(files, &|place| {
        if !now().needs(place) {
            return;
        }
        let rows = repository.lines_with(sought, place, MOST_LINES + 1);
        if !rows.is_empty() {
            let mut first_rows = now();
            *first_rows = std::mem::take(&mut *first_rows).with(place, rows);
        }
    });
    let first_rows = first_rows.into_inner();
    first_rows
        .unwrap_or_else(PoisonError::into_inner)
        .into_rows()
}
