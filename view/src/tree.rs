//! The tree of the files: which folders and files are open, what the core said is inside each, the rows that this makes,
//! and the cursor on one of them. It asks for nothing itself: a path is *due* once the core is to be asked, and the view
//! asks.

use std::collections::BTreeMap;

use sorcerer_ide::protocol::messages::{
    WireBlock, WireDefinitionInside, WireEntry, WireFileInside, WireFolder, WireNode,
};

use crate::actions::action::RowStep;
use crate::frame::Side;
use crate::scroll::Scroll;
use crate::tree_rows::{Fold, RowName, TreeRow, TreeRowIs, is_below, rows_of_the_definitions};

/// The path of the root, which is always open and has no row.
const ROOT: &str = "";

/// The columns that the tree takes, and no more than a third of the window.
const COLUMNS: usize = 32;

/// The most paths that the core is asked for at once. It refuses more.
const MOST_PATHS: usize = 256;

/// Where the core gives no reason of its own.
const CANNOT_BE_READ: &str = "it cannot be read";

/// Shown when a person wants a row in the document that only says something.
const NOTHING_TO_SHOW: &str = "this row is no code: there is nothing to show";

/// The tree, which stays as it is while it is closed.
pub(crate) struct Tree {
    /// What is open, by its path. A path in here is seen only while each folder that it is in is open too.
    open: BTreeMap<String, OpenPath>,
    /// They are worked out when what is open changes, and not for each key.
    rows: Vec<TreeRow>,
    /// The row that a key acts on.
    cursor: usize,
    scroll: Scroll,
}

/// A folder or a file that is open.
struct OpenPath {
    is: PathIs,
    reading: Reading,
    inside: Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PathIs {
    Folder,
    File,
}

/// Whether the core is to say what is in an open path now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// It has said so.
    Done,
    /// It is to be asked.
    Due,
    /// It has been asked. A path that becomes due again meanwhile is `Due`, whatever the answer says.
    Awaited,
}

/// What the core said last is in an open path.
enum Inside {
    /// It has said nothing yet.
    NotRead,
    /// What a folder has, and how many more than that.
    Entries(Vec<WireEntry>, usize),
    Definitions(Vec<WireDefinitionInside>),
    /// Why there is nothing to show.
    Nothing(String),
}

/// The paths that the core is asked for in one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathsDue {
    pub folders: Vec<String>,
    pub files: Vec<String>,
}

/// What a person wants in the document who takes the row with the cursor.
pub(crate) enum Taken {
    /// The definition at `node` of `file`, or the whole file.
    Block {
        file: String,
        node: Option<WireNode>,
    },
    Folder,
    Nothing(String),
}

impl Default for Tree {
    fn default() -> Tree {
        let root = OpenPath::just_opened(PathIs::Folder);
        Tree {
            open: BTreeMap::from([(ROOT.to_string(), root)]),
            rows: Vec::new(),
            cursor: 0,
            scroll: Scroll::default(),
        }
    }
}

impl OpenPath {
    fn just_opened(is: PathIs) -> OpenPath {
        OpenPath {
            is,
            reading: Reading::Due,
            inside: Inside::NotRead,
        }
    }
}

impl Tree {
    /// The columns that the tree takes of the `told` ones of the window: 32, and 20 of 60. The last one is blank.
    pub(crate) fn columns(told: Option<usize>) -> usize {
        told.map_or(COLUMNS, |told| COLUMNS.min(told / 3))
    }

    // --- What the core is asked ---

    /// Has every open path read again. What is known of each is shown until then.
    pub(crate) fn have_all_read(&mut self) {
        for open in self.open.values_mut() {
            open.reading = Reading::Due;
        }
    }

    /// Has the file at `path` and the folder that it is in read again, where they are open.
    pub(crate) fn have_the_file_read(&mut self, path: &str) {
        for path in [path, folder_of(path)] {
            if let Some(open) = self.open.get_mut(path) {
                open.reading = Reading::Due;
            }
        }
    }

    pub(crate) fn has_paths_due(&self) -> bool {
        self.paths_due().next().is_some()
    }

    /// The paths that are due, 256 at most. They are awaited with this.
    pub(crate) fn take_what_is_due(&mut self) -> Option<PathsDue> {
        let due = self.paths_due().take(MOST_PATHS);
        let paths: Vec<String> = due.map(str::to_string).collect();
        if paths.is_empty() {
            return None;
        }
        let mut asked = PathsDue {
            folders: Vec::new(),
            files: Vec::new(),
        };
        for path in paths {
            let Some(open) = self.open.get_mut(&path) else {
                continue;
            };
            open.reading = Reading::Awaited;
            match open.is {
                PathIs::Folder => asked.folders.push(path),
                PathIs::File => asked.files.push(path),
            }
        }
        Some(asked)
    }

    /// The paths that are seen to be open and are due.
    fn paths_due(&self) -> impl Iterator<Item = &str> {
        let is_due = |(path, open): &(&String, &OpenPath)| {
            open.reading == Reading::Due && self.is_in_open_folders(path)
        };
        let due = self.open.iter().filter(is_due);
        due.map(|(path, _)| path.as_str())
    }

    fn is_in_open_folders(&self, path: &str) -> bool {
        path.is_empty() || {
            let folder = folder_of(path);
            self.open.contains_key(folder) && self.is_in_open_folders(folder)
        }
    }

    // --- What the core says ---

    /// Takes what is in these `folders` and `files`. The cursor and the window stay on the rows that they are on. Where the
    /// cursor's row went, the cursor is on the row that is at its place now.
    ///
    /// The core answers as much at once as it can in a moment. What it was asked for and has not come to is due again.
    /// Where it has come to nothing at all, asking again would never end, and each path says that it cannot be read.
    pub(crate) fn take_what_is_inside(&mut self, folders: &[WireFolder], files: &[WireFileInside]) {
        if folders.is_empty() && files.is_empty() {
            return self.take_a_refusal(CANNOT_BE_READ);
        }
        let was_not_read = self.the_cursors_path_is_not_read();
        for folder in folders {
            self.take_a_folder(folder);
        }
        for file in files {
            self.take_a_file(file);
        }
        self.have_what_is_awaited(Reading::Due);
        self.make_the_rows();
        if was_not_read && !self.the_cursors_path_is_not_read() {
            self.show_what_is_below_the_cursor();
        }
    }

    /// The core answered nothing but `why`, which each path that it was asked for says.
    pub(crate) fn take_a_refusal(&mut self, why: &str) {
        for open in self.open.values_mut() {
            if open.reading == Reading::Awaited {
                open.inside = nothing_as(Some(why));
            }
        }
        self.have_what_is_awaited(Reading::Done);
        self.make_the_rows();
    }

    fn have_what_is_awaited(&mut self, reading: Reading) {
        for open in self.open.values_mut() {
            if open.reading == Reading::Awaited {
                open.reading = reading;
            }
        }
    }

    fn take_a_folder(&mut self, folder: &WireFolder) {
        match folder.is.as_str() {
            "there" => {
                self.close_what_is_not_in(&folder.path, &folder.entries);
                let inside = Inside::Entries(folder.entries.clone(), folder.more);
                self.put_inside(&folder.path, inside);
            }
            "gone" => self.take_the_end_of(&folder.path),
            _ => self.put_inside(&folder.path, nothing_as(folder.reason.as_deref())),
        }
    }

    fn take_a_file(&mut self, file: &WireFileInside) {
        let inside = match file.is.as_str() {
            "listed" if !file.definitions.is_empty() => {
                Inside::Definitions(file.definitions.clone())
            }
            "listed" | "has_none" => nothing_as(Some("no definitions")),
            "does_not_parse" => nothing_as(Some("it does not parse")),
            "gone" => return self.take_the_end_of(&file.file),
            _ => nothing_as(file.reason.as_deref()),
        };
        self.put_inside(&file.file, inside);
    }

    fn put_inside(&mut self, path: &str, inside: Inside) {
        let Some(open) = self.open.get_mut(path) else {
            return;
        };
        open.inside = inside;
        if open.reading == Reading::Awaited {
            open.reading = Reading::Done;
        }
    }

    /// Nothing is at `path` any more: it closes, and the folder that it was in is read again.
    fn take_the_end_of(&mut self, path: &str) {
        if path == ROOT {
            return self.put_inside(ROOT, nothing_as(Some("the folder is gone")));
        }
        self.open.remove(path);
        self.have_the_file_read(path);
    }

    /// Closes what was open in `folder` and is not among its `entries` now, or is something else.
    fn close_what_is_not_in(&mut self, folder: &str, entries: &[WireEntry]) {
        let is_there = |path: &str, is: PathIs| {
            let is_it = |entry: &WireEntry| {
                kind_of(entry) == Some(is) && path_in(folder, &entry.name) == path
            };
            entries.iter().any(is_it)
        };
        self.open.retain(|path, open| {
            path.is_empty() || folder_of(path) != folder || is_there(path, open.is)
        });
    }

    // --- The rows ---

    /// Works out the rows. The cursor and the top of the window stay on what they are on.
    fn make_the_rows(&mut self) {
        let name_at = |row: usize| self.rows.get(row).map(|row| row.name.clone());
        let (cursor, top) = (name_at(self.cursor), name_at(self.scroll.top()));
        let was_in_sight = self.scroll.shows(self.cursor);
        let mut rows = Vec::new();
        self.add_the_rows_in(ROOT, 0, &mut rows);
        self.rows = rows;

        let place_of = |name: Option<RowName>| {
            let name = name?;
            self.rows.iter().position(|row| row.name == name)
        };
        let last = self.rows.len().saturating_sub(1);
        let cursor = place_of(cursor).unwrap_or(self.cursor.min(last));
        let top = place_of(top).unwrap_or(self.scroll.top());
        self.cursor = cursor;
        self.scroll = self.scroll.beginning_at(top, self.rows.len());
        if was_in_sight {
            self.show_the_cursor();
        }
    }

    /// Adds the rows in the open `folder`, and below each open one of them its own.
    fn add_the_rows_in(&self, folder: &str, depth: usize, rows: &mut Vec<TreeRow>) {
        let (entries, more) = match self.open.get(folder).map(|open| &open.inside) {
            Some(Inside::Entries(entries, more)) => (entries, *more),
            Some(Inside::Nothing(why)) => {
                return rows.push(TreeRow::saying(why.clone(), folder, depth));
            }
            Some(Inside::NotRead | Inside::Definitions(_)) | None => return,
        };
        for entry in entries {
            let path = path_in(folder, &entry.name);
            let fold = self.fold_of(&path, entry);
            rows.push(TreeRow::of_an_entry(path.clone(), entry, depth, fold));
            match kind_of(entry).filter(|_| fold == Fold::Open) {
                Some(PathIs::Folder) => self.add_the_rows_in(&path, depth + 1, rows),
                Some(PathIs::File) => {
                    rows.extend(self.rows_in_the_file(&path, depth + 1, entry.ignored));
                }
                None => {}
            }
        }
        if more > 0 {
            rows.push(TreeRow::saying(more_text(more), folder, depth));
        }
    }

    fn rows_in_the_file(&self, file: &str, depth: usize, stands_back: bool) -> Vec<TreeRow> {
        match self.open.get(file).map(|open| &open.inside) {
            Some(Inside::Definitions(definitions)) => {
                rows_of_the_definitions(file, definitions, depth, stands_back)
            }
            Some(Inside::Nothing(why)) => vec![TreeRow::saying(why.clone(), file, depth)],
            Some(Inside::NotRead | Inside::Entries(..)) | None => Vec::new(),
        }
    }

    fn fold_of(&self, path: &str, entry: &WireEntry) -> Fold {
        match self.open.get(path) {
            Some(open) if kind_of(entry) == Some(open.is) => Fold::Open,
            _ => Fold::Closed,
        }
    }

    // --- Opening and closing ---

    /// Opens the folder or the file with the cursor. On an open one the cursor goes to the first row in it.
    pub(crate) fn go_in(&mut self) {
        match self.at_the_cursor() {
            Some((path, is, Fold::Closed)) => self.open(path, is),
            Some((_, _, Fold::Open)) if self.rows_below_the_cursor() > 0 => {
                self.go_to(self.cursor + 1);
            }
            Some((_, _, Fold::Open)) | None => {}
        }
    }

    /// Closes the folder or the file with the cursor. On any other row the cursor goes to the row that this one is in.
    pub(crate) fn go_out(&mut self) {
        if let Some((path, _, Fold::Open)) = self.at_the_cursor() {
            return self.close(&path);
        }
        let Some(row) = self.rows.get(self.cursor) else {
            return;
        };
        let is_around = |other: &TreeRow| other.depth < row.depth;
        if let Some(around) = self.rows[..self.cursor].iter().rposition(is_around) {
            self.go_to(around);
        }
    }

    pub(crate) fn open_or_close(&mut self) {
        match self.at_the_cursor() {
            Some((path, is, Fold::Closed)) => self.open(path, is),
            Some((path, _, Fold::Open)) => self.close(&path),
            None => {}
        }
    }

    /// The path of the row with the cursor, where it is one that opens and closes.
    fn at_the_cursor(&self) -> Option<(String, PathIs, Fold)> {
        let row = self.rows.get(self.cursor)?;
        match (&row.name, &row.is) {
            (RowName::Path(path), TreeRowIs::Folder(fold)) => {
                Some((path.clone(), PathIs::Folder, *fold))
            }
            (RowName::Path(path), TreeRowIs::File(fold)) => {
                Some((path.clone(), PathIs::File, *fold))
            }
            _ => None,
        }
    }

    /// Opens `path`. What was open in it when it closed is open again, and is to be read as well.
    fn open(&mut self, path: String, is: PathIs) {
        for (below, open) in &mut self.open {
            if is_below(below, &path) {
                open.reading = Reading::Due;
            }
        }
        self.open.insert(path, OpenPath::just_opened(is));
        self.make_the_rows();
    }

    fn close(&mut self, path: &str) {
        self.open.remove(path);
        self.make_the_rows();
    }

    fn the_cursors_path_is_not_read(&self) -> bool {
        let path = self.at_the_cursor().map(|(path, ..)| path);
        let open = path.and_then(|path| self.open.get(&path));
        open.is_some_and(|open| matches!(open.inside, Inside::NotRead))
    }

    // --- Going over the rows ---

    pub(crate) fn go(&mut self, step: RowStep) {
        let half = i32::try_from(self.scroll.half_height()).unwrap_or(i32::MAX);
        let last = self.rows.len().saturating_sub(1);
        match step {
            RowStep::Down => self.go_to(self.cursor + 1),
            RowStep::Up => self.go_to(self.cursor.saturating_sub(1)),
            RowStep::HalfWindowDown => self.go_by_a_half_window(half, last),
            RowStep::HalfWindowUp => self.go_by_a_half_window(-half, 0),
            RowStep::First => self.go_to(0),
            RowStep::Last => self.go_to(last),
        }
    }

    fn go_to(&mut self, row: usize) {
        self.cursor = row.min(self.rows.len().saturating_sub(1));
        self.show_the_cursor();
    }

    /// Moves the window by `rows`. Where it stands at that end already the cursor goes to the row `at_the_end`.
    fn go_by_a_half_window(&mut self, rows: i32, at_the_end: usize) {
        let before = self.scroll.top();
        self.scrolled(rows);
        if self.scroll.top() == before {
            self.go_to(at_the_end);
        }
    }

    // --- The window over it ---

    /// Has the tree shown on `height` rows, of which something else has taken `taken` at the bottom. The cursor stays in
    /// sight.
    pub(crate) fn fit(&mut self, height: usize, taken: usize) {
        let total = self.rows.len();
        self.scroll = self
            .scroll
            .resized(height, total)
            .with_rows_taken(taken, total);
        self.show_the_cursor();
    }

    /// Moves the window by `rows`, down when positive. A cursor that is left behind goes to the row nearest to it that is
    /// in sight.
    pub(crate) fn scrolled(&mut self, rows: i32) {
        self.scroll = self.scroll.scrolled(rows, self.rows.len());
        if self.scroll.rows_shown() > 0 {
            let first = self.scroll.top();
            let last = first + self.scroll.rows_shown() - 1;
            let last_row = self.rows.len().saturating_sub(1);
            self.cursor = self.cursor.clamp(first, last).min(last_row);
        }
    }

    fn show_the_cursor(&mut self) {
        if !self.rows.is_empty() {
            self.scroll = self.scroll.showing(self.cursor..=self.cursor);
        }
    }

    /// Moves the window by as little as shows the rows in the one with the cursor, as many as there is room for.
    fn show_what_is_below_the_cursor(&mut self) {
        let room = self.scroll.rows_shown().saturating_sub(1);
        let below = self.rows_below_the_cursor().min(room);
        self.scroll = self.scroll.showing(self.cursor..=self.cursor + below);
    }

    /// How many rows are in the one with the cursor.
    fn rows_below_the_cursor(&self) -> usize {
        let Some(row) = self.rows.get(self.cursor) else {
            return 0;
        };
        let behind = self.rows[self.cursor + 1..].iter();
        behind.take_while(|other| other.depth > row.depth).count()
    }

    // --- What it shows and gives ---

    /// The tree as a window shows it beside the document that has these `blocks`.
    pub(crate) fn frame(&self, blocks: &[WireBlock], columns: usize) -> Side {
        let first = self.scroll.top();
        let shown = self.rows.iter().skip(first).take(self.scroll.rows_shown());
        let rows: Vec<_> = shown.map(|row| row.drawn(blocks, columns)).collect();
        let cursor = self.cursor.checked_sub(first);
        Side {
            columns,
            cursor: cursor.filter(|cursor| *cursor < rows.len()),
            rows,
        }
    }

    /// All that there is to say of the row with the cursor: the whole path, which the row itself may be too narrow for.
    pub(crate) fn status(&self) -> Option<String> {
        self.rows.get(self.cursor).map(TreeRow::status)
    }

    /// What the person wants in the document who takes the row with the cursor.
    pub(crate) fn to_take(&self) -> Taken {
        let Some(row) = self.rows.get(self.cursor) else {
            return Taken::Nothing(NOTHING_TO_SHOW.to_string());
        };
        match (&row.name, &row.is) {
            (RowName::Path(_), TreeRowIs::Folder(_)) => Taken::Folder,
            (RowName::Path(file), TreeRowIs::File(_)) => Taken::Block {
                file: file.clone(),
                node: None,
            },
            (RowName::Definition { file, .. }, TreeRowIs::Definition { node, .. }) => {
                Taken::Block {
                    file: file.clone(),
                    node: Some(node.clone()),
                }
            }
            (_, TreeRowIs::Link { .. }) => Taken::Nothing(row.status()),
            _ => Taken::Nothing(NOTHING_TO_SHOW.to_string()),
        }
    }
}

fn nothing_as(reason: Option<&str>) -> Inside {
    Inside::Nothing(reason.unwrap_or(CANNOT_BE_READ).to_string())
}

/// What `entry` is, where it is something that opens. A link does not.
fn kind_of(entry: &WireEntry) -> Option<PathIs> {
    match entry.is.as_str() {
        "folder" => Some(PathIs::Folder),
        "file" => Some(PathIs::File),
        _ => None,
    }
}

/// `src/kernel` of `src/kernel/text.rs`, and the root of `README.md`.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(ROOT, |(folder, _)| folder)
}

/// `src/lib.rs` for `lib.rs` in `src`.
fn path_in(folder: &str, name: &str) -> String {
    if folder == ROOT {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// `… 19,000 more: space f finds one by its path`.
fn more_text(more: usize) -> String {
    let more = with_commas(more);
    format!("… {more} more: space f finds one by its path")
}

/// `19,000` for 19000.
fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let first = (digits.len() + 2) % 3 + 1;
    let (beginning, rest) = digits.split_at(first);
    let threes = rest.as_bytes().chunks(3).map(String::from_utf8_lossy);
    threes.fold(beginning.to_string(), |so_far, three| {
        format!("{so_far},{three}")
    })
}
