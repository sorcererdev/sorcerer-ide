//! The files of the repository with their texts and definitions, as they were last read, and what is found in them.

use std::ops::Range;
use std::sync::Arc;

use crate::kernel::hash::Version;
use crate::kernel::node_id::NodeId;
use crate::kernel::sought::Sought;
use crate::workspace::{FileMark, FilePath, ListedDefinition, TextAndDefinitions, ToGit};

use super::fit::{Fitted, TypedWord, joined};
use super::lines_found::{FoundLine, lines_with};

/// The most rows that a search for definitions or files gives.
pub const MOST_ROWS: usize = 50;

/// What a person looks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Definitions,
    Files,
    /// The lines of every file that have the typed text.
    Lines,
}

/// Whether a search for files finds those that Git ignores too. One for definitions or lines never does, as such a file is
/// not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoredFiles {
    /// For an agent, which is not shown a file such as `.env`.
    LeftOut,
    /// For a person.
    Found,
}

/// Every file of the repository in path order, each with its text and its definitions once it was read. A value: a reading
/// makes a new one for each part that it has read, and those who search go on with the one they have.
#[derive(Clone, Debug, Default)]
pub struct Repository {
    files: Vec<Arc<ListedFile>>,
    /// Those that Git ignores, in path order. They are found as files and never read, so nothing more is known of them.
    ignored: Arc<[FilePath]>,
    known: Known,
}

/// How much of the repository is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Known {
    #[default]
    Nothing,
    /// Which files there are.
    Files,
    /// Their texts and definitions too: a first reading has ended.
    Definitions,
}

#[derive(Debug)]
struct ListedFile {
    path: FilePath,
    /// `None` until it is read.
    read: Option<Arc<ReadFile>>,
    /// Whether the last reading of it failed. Then `read` is what was read before that, and the next reading tries again.
    last_reading_failed: bool,
}

/// What came of the reading of one file.
#[derive(Debug)]
pub enum HowRead {
    /// It is as it was read last, or it is gone, which the next list of the files says.
    AsBefore,
    Anew(ReadFile),
    /// The disk could not give it, or its reading panicked.
    Failed,
}

/// A file as it was read.
#[derive(Debug)]
pub struct ReadFile {
    /// The mark that it had just before it was read.
    mark: FileMark,
    /// `None` when it has no text to search: its bytes are not UTF-8, or too many.
    text: Option<ReadText>,
    /// Those of the last text that parsed, which may be an older one than `text`. `None` when none ever did.
    definitions: Option<Arc<DefinitionsOfAText>>,
}

/// A text as it was read.
#[derive(Debug)]
struct ReadText {
    text: Box<str>,
    version: Version,
}

/// What is defined in a text that parsed. The nodes and the lines are of its version and of no other.
#[derive(Debug)]
struct DefinitionsOfAText {
    version: Version,
    /// In the order of the file: each before those that are inside it.
    each: Vec<NamedDefinition>,
}

/// A definition with its long name.
#[derive(Debug)]
struct NamedDefinition {
    node: NodeId,
    word: String,
    /// `FixedClock::now`, or the name alone where nothing is around it.
    long_name: Box<str>,
    /// Where `now` begins in it.
    name_starts_at: usize,
    /// The first and last lines of its block.
    lines: (usize, usize),
}

/// One row of what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundRow {
    /// `FixedClock::now`. For a line it is that of the smallest definition around it. Empty for a file, and for a line
    /// that is in none.
    pub name: String,
    /// `fn`. Empty where `name` is.
    pub word: String,
    pub file: FilePath,
    /// Whether Git ignores the file, which only the row of a whole file ever says.
    pub to_git: ToGit,
    /// The node of the definition. `None` where there is none.
    pub node: Option<NodeId>,
    /// The bytes of `name` that are what was typed.
    pub in_name: Vec<Range<usize>>,
    /// The bytes of the path that are.
    pub in_file: Vec<Range<usize>>,
    /// The line, where lines were looked for.
    pub line: Option<FoundLine>,
}

/// Whether there are more rows than were given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    Nothing,
    LeftOut,
}

impl Repository {
    /// The repository with the files at `paths` and those that Git ignores, both in path order. Those that were there keep
    /// what was read of them.
    pub fn with_files(&self, paths: Vec<FilePath>, ignored: Vec<FilePath>) -> Repository {
        let as_it_was = |path: FilePath| match self.place_of(&path) {
            Some(place) => Arc::clone(&self.files[place]),
            None => Arc::new(ListedFile::not_read_yet(path)),
        };
        Repository {
            files: paths.into_iter().map(as_it_was).collect(),
            ignored: ignored.into(),
            known: self.known.max(Known::Files),
        }
    }

    /// The repository after a reading of the file at each place in `read`.
    pub fn with_read(&self, read: Vec<(usize, HowRead)>) -> Repository {
        let mut after = self.clone();
        for (place, how) in read {
            after.files[place] = Arc::new(self.files[place].after(how));
        }
        after
    }

    /// Whether the file at `place` is another once it was read like this.
    pub fn is_news(&self, place: usize, how: &HowRead) -> bool {
        let failed_before = self.files[place].last_reading_failed;
        match how {
            HowRead::AsBefore => failed_before,
            HowRead::Anew(_) => true,
            HowRead::Failed => !failed_before,
        }
    }

    /// The same, once every file was read.
    pub fn all_read(&self) -> Repository {
        Repository {
            known: Known::Definitions,
            ..self.clone()
        }
    }

    pub fn number_of_files(&self) -> usize {
        self.files.len()
    }

    /// The path of the file at `place`, and the mark that it had when it was read.
    pub fn file_at(&self, place: usize) -> (&FilePath, Option<&FileMark>) {
        let file = &self.files[place];
        (&file.path, file.read.as_ref().map(|read| &read.mark))
    }

    /// The file at `path` as it was read, if it had `mark` then: with the mark it has now, nothing in it is another since.
    pub fn read_with(&self, path: &FilePath, mark: &FileMark) -> Option<&ReadFile> {
        let read = self.files[self.place_of(path)?].read.as_deref()?;
        (read.mark == *mark).then_some(read)
    }

    /// The files whose last reading failed, in path order. What is known of one is what was read before, or nothing.
    pub fn not_read(&self) -> Vec<FilePath> {
        let failed = self.files.iter().filter(|file| file.last_reading_failed);
        failed.map(|file| file.path.clone()).collect()
    }

    /// The file at `place` with what was read of it now, which had `mark` just before.
    ///
    /// Where the text does not parse, the file keeps the definitions that it was last read with: whoever types in it has
    /// it broken for a moment, and finds them there once it is mended, before the next reading.
    pub fn file_read_anew(
        &self,
        place: usize,
        mark: FileMark,
        read: TextAndDefinitions,
    ) -> ReadFile {
        let last = self.files[place].read.as_ref();
        let definitions = match read.definitions {
            Some(listed) => Some(Arc::new(DefinitionsOfAText::of(read.version, listed))),
            None => last.and_then(|last| last.definitions.clone()),
        };
        ReadFile {
            mark,
            text: Some(ReadText {
                text: read.text.into(),
                version: read.version,
            }),
            definitions,
        }
    }

    /// Whether all that there is of `what` is known. Until then a search may miss some.
    pub fn is_complete(&self, what: What) -> bool {
        match what {
            What::Definitions | What::Lines => self.known >= Known::Definitions,
            What::Files => self.known >= Known::Files,
        }
    }

    /// Whether `other` has the same files, those that Git ignores too, whatever is in them.
    pub fn has_the_files_of(&self, other: &Repository) -> bool {
        self.files.len() == other.files.len()
            && self.has_every_file_of(other)
            && self.ignored == other.ignored
    }

    /// Whether each file that `other` has is here too. Those that Git ignores do not count, as nothing is read of them.
    pub fn has_every_file_of(&self, other: &Repository) -> bool {
        let is_here = |file: &Arc<ListedFile>| self.place_of(&file.path).is_some();
        other.files.iter().all(is_here)
    }

    /// The best rows of `what` for `typed`, at most 50, the best first, and whether there are more. Lines are not looked
    /// for here: `lines_with` gives those of one file.
    ///
    /// The first word that is typed says how good a row is. It is looked for in the short name and in the long one, and the
    /// better counts: `now` is the whole of `FixedClock::now` in short, and `fixedclock` is its start in long. Of two that
    /// are as good, the one found in the shorter text comes first, and then the order of the repository. Each other word
    /// only has to be there, in any of the five ways: in the long name or in the path.
    ///
    /// With nothing typed they are the first 50 in the order of the repository. A file that Git ignores is below every
    /// other, however good it is.
    pub fn found(&self, what: What, typed: &str, ignored: IgnoredFiles) -> (Vec<FoundRow>, Rest) {
        let mut words = typed.split_whitespace().map(TypedWord::new);
        let Some(first) = words.next() else {
            return self.first_rows(what, ignored);
        };
        let others: Vec<TypedWord> = words.collect();
        let fitting: Vec<_> = self
            .rows(what, ignored)
            .filter_map(|(place, row)| {
                let fitted = row.best_fit(&first)?;
                let has_all = others.iter().all(|word| row.has(word));
                has_all.then_some((fitted, place, row))
            })
            .collect();
        let rest = Rest::of(fitting.len(), MOST_ROWS);
        let best = the_best(fitting, |(fitted, place, row)| {
            (row.to_git, *fitted, *place)
        });
        let rows = best
            .into_iter()
            .map(|(_, _, row)| row.with_marks(&first, &others))
            .collect();
        (rows, rest)
    }

    /// The first 50 in the order of the repository.
    fn first_rows(&self, what: What, ignored: IgnoredFiles) -> (Vec<FoundRow>, Rest) {
        let one_too_many = self.rows(what, ignored).take(MOST_ROWS + 1);
        let mut rows: Vec<FoundRow> = one_too_many.map(|(_, row)| row.with_no_marks()).collect();
        let rest = Rest::of(rows.len(), MOST_ROWS);
        rows.truncate(MOST_ROWS);
        (rows, rest)
    }

    /// The first lines of the file at `place` that have `sought`, and at most `most` of them. A file that was not read
    /// yet, or that has no text, has none.
    pub fn lines_with(&self, sought: &Sought, place: usize, most: usize) -> Vec<FoundRow> {
        self.files[place].lines_with(sought, most)
    }

    /// Whether Git ignores the file at `path`, or `None` where that is not on the list.
    pub fn to_git(&self, path: &FilePath) -> Option<ToGit> {
        let is_ignored = || self.ignored.binary_search(path).is_ok();
        match self.place_of(path) {
            Some(_) => Some(ToGit::Kept),
            None => is_ignored().then_some(ToGit::Ignored),
        }
    }

    /// Every row that there is of `what`, each with its place: that of its file, and its own among those of the file. The
    /// editor's own files are not among the files: a person reads those as the notes.
    fn rows(
        &self,
        what: What,
        ignored: IgnoredFiles,
    ) -> impl Iterator<Item = ((usize, usize), Row<'_>)> {
        let of_each_file = self
            .files
            .iter()
            .enumerate()
            .flat_map(move |(place, file)| {
                let of_the_file = file.rows(what).enumerate();
                of_the_file.map(move |(own, row)| ((place, own), row))
            });
        let ignored: &[FilePath] = match (what, ignored) {
            (What::Files, IgnoredFiles::Found) => &self.ignored,
            _ => &[],
        };
        let places = self.files.len()..;
        let ignored = places.zip(ignored);
        of_each_file
            .chain(ignored.map(|(place, path)| ((place, 0), Row::of_a_file(path, ToGit::Ignored))))
            .filter(move |(_, row)| what != What::Files || !row.path.is_the_editors_own())
    }

    fn place_of(&self, path: &FilePath) -> Option<usize> {
        self.files.binary_search_by(|file| file.path.cmp(path)).ok()
    }
}

/// The first 50 of `rows` in the order of `key`, which no two of them share. All others are never sorted.
fn the_best<R, K: Ord>(mut rows: Vec<R>, key: impl Fn(&R) -> K) -> Vec<R> {
    if rows.len() > MOST_ROWS {
        rows.select_nth_unstable_by_key(MOST_ROWS, &key);
        rows.truncate(MOST_ROWS);
    }
    rows.sort_unstable_by_key(key);
    rows
}

/// What was `found`, with the file at `path` for its first row, all of whose path was typed. It is there once, and there
/// are 50 rows at most still.
pub fn with_the_file_first(
    path: &FilePath,
    to_git: ToGit,
    (rows, rest): (Vec<FoundRow>, Rest),
) -> (Vec<FoundRow>, Rest) {
    let first = FoundRow {
        in_file: std::iter::once(0..path.as_str().len()).collect(),
        ..Row::of_a_file(path, to_git).with_no_marks()
    };
    let others = rows.into_iter().filter(|row| row.file != *path);
    let mut rows: Vec<FoundRow> = std::iter::once(first).chain(others).collect();
    let rest = match rest {
        Rest::LeftOut => Rest::LeftOut,
        Rest::Nothing => Rest::of(rows.len(), MOST_ROWS),
    };
    rows.truncate(MOST_ROWS);
    (rows, rest)
}

impl Rest {
    /// Of `count` rows, or as many as were looked for, where at most `most` are given.
    pub fn of(count: usize, most: usize) -> Rest {
        if count > most {
            Rest::LeftOut
        } else {
            Rest::Nothing
        }
    }
}

impl ReadFile {
    /// A file with no text to search: its bytes are not UTF-8, or too many to read.
    pub fn without_text(mark: FileMark) -> ReadFile {
        ReadFile {
            mark,
            text: None,
            definitions: None,
        }
    }

    /// The definitions, where they are those of the text with this `version`: in another text their lines are others.
    fn definitions_of(&self, version: Version) -> Option<&DefinitionsOfAText> {
        let known = self.definitions.as_deref();
        known.filter(|known| known.version == version)
    }

    /// The definitions of a text that is known to be this one's.
    fn definitions_of_its_text(&self) -> Option<&DefinitionsOfAText> {
        self.definitions_of(self.text.as_ref()?.version)
    }

    /// Whether the text parsed. One that was not even parsed, as it is too long, did not fail to.
    pub fn did_parse(&self) -> bool {
        self.text.is_none() || self.definitions_of_its_text().is_some()
    }

    /// What is defined in the text, in its order.
    pub fn definitions_listed(&self) -> impl Iterator<Item = ListedDefinition> {
        let known = self.definitions_of_its_text().into_iter();
        known
            .flat_map(|known| &known.each)
            .map(NamedDefinition::listed)
    }
}

impl DefinitionsOfAText {
    fn of(version: Version, listed: Vec<ListedDefinition>) -> DefinitionsOfAText {
        DefinitionsOfAText {
            version,
            each: listed.into_iter().map(NamedDefinition::of).collect(),
        }
    }

    /// The smallest definition that has the line. One comes before those inside it, and no two that stand side by side
    /// share a line, so it is the last that has it.
    fn around(&self, line: usize) -> Option<&NamedDefinition> {
        self.each.iter().rfind(|one| one.has_line(line))
    }
}

impl NamedDefinition {
    fn of(definition: ListedDefinition) -> NamedDefinition {
        let around = match definition.inside {
            Some(around) => format!("{around}::"),
            None => String::new(),
        };
        NamedDefinition {
            node: definition.node,
            word: definition.word,
            long_name: format!("{around}{}", definition.name).into(),
            name_starts_at: around.len(),
            lines: definition.lines,
        }
    }

    fn has_line(&self, number: usize) -> bool {
        let (first, last) = self.lines;
        (first..=last).contains(&number)
    }

    /// The definition as it was before it had its long name.
    fn listed(&self) -> ListedDefinition {
        let (around, name) = self.long_name.split_at(self.name_starts_at);
        ListedDefinition {
            node: self.node,
            name: name.to_string(),
            inside: around.strip_suffix("::").map(str::to_string),
            word: self.word.clone(),
            lines: self.lines,
        }
    }
}

impl ListedFile {
    fn not_read_yet(path: FilePath) -> ListedFile {
        ListedFile {
            path,
            read: None,
            last_reading_failed: false,
        }
    }

    /// The file once it was read like this. After a reading that failed it has what it had before.
    fn after(&self, how: HowRead) -> ListedFile {
        let last_reading_failed = matches!(how, HowRead::Failed);
        ListedFile {
            path: self.path.clone(),
            read: match how {
                HowRead::Anew(read) => Some(Arc::new(read)),
                HowRead::AsBefore | HowRead::Failed => self.read.clone(),
            },
            last_reading_failed,
        }
    }

    /// The file itself, or its definitions in its order. Its lines are not among them: `lines_with` looks for those.
    fn rows(&self, what: What) -> impl Iterator<Item = Row<'_>> {
        let the_file =
            matches!(what, What::Files).then_some(Row::of_a_file(&self.path, ToGit::Kept));
        let read = self.read.iter().filter(move |_| what == What::Definitions);
        let definitions = read
            .flat_map(|read| &read.definitions)
            .flat_map(|known| &known.each);
        the_file
            .into_iter()
            .chain(definitions.map(|definition| Row {
                definition: Some(definition),
                ..Row::of_a_file(&self.path, ToGit::Kept)
            }))
    }

    /// The first lines that have `sought`, each with the smallest definition around it.
    fn lines_with(&self, sought: &Sought, most: usize) -> Vec<FoundRow> {
        let Some(read) = &self.read else {
            return Vec::new();
        };
        let Some(ReadText { text, version }) = &read.text else {
            return Vec::new();
        };
        let definitions = read.definitions_of(*version);
        let row_of = |line: FoundLine| {
            let around = Row {
                definition: definitions.and_then(|known| known.around(line.number)),
                ..Row::of_a_file(&self.path, ToGit::Kept)
            };
            FoundRow {
                line: Some(line),
                ..around.with_no_marks()
            }
        };
        let lines = lines_with(sought, text, *version, most).into_iter();
        lines.map(row_of).collect()
    }
}

/// A file, or a definition of it.
#[derive(Clone, Copy)]
struct Row<'a> {
    path: &'a FilePath,
    to_git: ToGit,
    definition: Option<&'a NamedDefinition>,
}

impl<'a> Row<'a> {
    fn of_a_file(path: &'a FilePath, to_git: ToGit) -> Row<'a> {
        Row {
            path,
            to_git,
            definition: None,
        }
    }

    /// `FixedClock::now`, or the path of a file.
    fn long_name(&self) -> &'a str {
        match self.definition {
            Some(definition) => &definition.long_name,
            None => self.path.as_str(),
        }
    }

    /// Where the short name begins in the long one: `now`, or `clock.rs` in `src/platform/ports/clock.rs`.
    fn short_name_starts_at(&self) -> usize {
        match self.definition {
            Some(definition) => definition.name_starts_at,
            None => self.path.as_str().rfind('/').map_or(0, |slash| slash + 1),
        }
    }

    fn best_fit(&self, word: &TypedWord) -> Option<Fitted> {
        self.where_it_fits_best(word).map(|(fitted, _)| fitted)
    }

    /// How well `word` fits the short name or the long one, whichever is better, and where that one begins in the long one.
    fn where_it_fits_best(&self, word: &TypedWord) -> Option<(Fitted, usize)> {
        let long = self.long_name();
        // Letters that are not in the long name are not in the short one either, which is its end.
        let in_long = word.fitted_in(long)?;
        let short_at = self.short_name_starts_at();
        let in_short = match short_at {
            0 => None,
            _ => word.fitted_in(&long[short_at..]),
        };
        let as_short = in_short.map(|fitted| (fitted, short_at));
        as_short.into_iter().chain([(in_long, 0)]).min()
    }

    fn has(&self, word: &TypedWord) -> bool {
        word.is_in(self.long_name()) || self.definition.is_some() && word.is_in(self.path.as_str())
    }

    fn with_no_marks(&self) -> FoundRow {
        FoundRow {
            name: self
                .definition
                .map_or(String::new(), |one| one.long_name.to_string()),
            word: self
                .definition
                .map_or(String::new(), |one| one.word.to_string()),
            file: self.path.clone(),
            to_git: self.to_git,
            node: self.definition.map(|definition| definition.node),
            in_name: Vec::new(),
            in_file: Vec::new(),
            line: None,
        }
    }

    /// The row with the letters marked that were typed: those of the first word where it fits best, and those of each other
    /// one in the long name, or in the path where the name does not have it.
    fn with_marks(&self, first: &TypedWord, others: &[TypedWord]) -> FoundRow {
        let long = self.long_name();
        let starts_at = self.where_it_fits_best(first).map_or(0, |(_, at)| at);
        let of_the_first = first.marks_in(&long[starts_at..]).into_iter();
        let of_the_first = of_the_first.map(|mark| starts_at + mark.start..starts_at + mark.end);
        let (in_long, in_path): (Vec<&TypedWord>, Vec<&TypedWord>) =
            others.iter().partition(|word| word.is_in(long));
        let of_the_others = in_long.into_iter().flat_map(|word| word.marks_in(long));
        let in_long_name = joined(of_the_first.chain(of_the_others));
        let path = self.path.as_str();
        let in_the_path = joined(in_path.into_iter().flat_map(|word| word.marks_in(path)));
        let (in_name, in_file) = match self.definition {
            Some(_) => (in_long_name, in_the_path),
            None => (Vec::new(), in_long_name),
        };
        FoundRow {
            in_name,
            in_file,
            ..self.with_no_marks()
        }
    }
}
