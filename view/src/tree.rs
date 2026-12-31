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
    /// What the core said last is in the paths that were open once. One that opens again has its rows at once.
    closed: BTreeMap<String, OpenPath>,
    /// They are worked out when what is open changes, and not for each key.
    rows: Vec<TreeRow>,
    /// The row that a key acts on.
    cursor: usize,
    /// Where the cursor is to go, while the core has not said all that is on the way there and no person has moved it.
    wanted: Option<PlaceInTheTree>,
    hand: Hand,
    scroll: Scroll,
}

/// Where the hand is of the person who went over the rows last. What a key opens is brought into sight. Under a pointer the
/// rows stay where they are, so that a second click is on the same row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hand {
    OnTheKeys,
    OnThePointer,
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
    /// The core could not say what is in it, and this is why.
    Unreadable(String),
}

/// The paths that the core is asked for in one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathsDue {
    pub folders: Vec<String>,
    pub files: Vec<String>,
}

/// The line of the code that the tree opens on, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlaceInTheTree {
    pub file: String,
    pub line: usize,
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

/// Rows that a person waits for, as what they press next is for one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowsAwaited {
    /// Those on the way to the code that the tree opened on: the root, the folders down to its file, and that. Where some of
    /// it is gone or cannot be read, the row nearest to the code is the one.
    OnTheWay(Vec<String>),
    /// Those in the folder or the file with this path, which was opened. Without them there is none to act on.
    In(String),
}

/// What has become of rows that a person waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BecameOfTheRows {
    /// The core is still to say what is in some of the paths.
    ToCome,
    /// They are there, or a row that says why there are none. On the way to a place that is as far as it goes.
    There,
    /// The folder or the file that was opened is gone, or cannot be read.
    Missing,
}

impl Default for Tree {
    fn default() -> Tree {
        let root = OpenPath::just_opened(PathIs::Folder);
        Tree {
            open: BTreeMap::from([(ROOT.to_string(), root)]),
            closed: BTreeMap::new(),
            rows: Vec::new(),
            cursor: 0,
            wanted: None,
            hand: Hand::OnTheKeys,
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

impl RowsAwaited {
    /// The paths that the core is to be asked for.
    fn paths(&self) -> &[String] {
        match self {
            RowsAwaited::OnTheWay(paths) => paths,
            RowsAwaited::In(path) => std::slice::from_ref(path),
        }
    }
}

impl Inside {
    /// Whether the core has said what is in the path, if only that it is empty.
    fn is_read(&self) -> bool {
        !matches!(self, Inside::NotRead | Inside::Unreadable(_))
    }
}

impl Tree {
    /// The columns that the tree takes of the `told` ones of the window: 32, and 20 of 60. The last one is blank.
    pub(crate) fn columns(told: Option<usize>) -> usize {
        told.map_or(COLUMNS, |told| COLUMNS.min(told / 3))
    }

    // --- What the core is asked ---

    /// The tree opens, and all that is open in it is read again. With a `place` its folders and its file are open too, and
    /// the cursor goes there. With none the tree is as it was left.
    ///
    /// Where the core never said what is on the way there, that way is given: what is pressed next is for the row that the
    /// cursor goes to.
    pub(crate) fn opened_on(&mut self, place: Option<PlaceInTheTree>) -> Option<RowsAwaited> {
        if let Some(place) = &place {
            self.open_down_to(&place.file);
        }
        let to_wait_for = self.way_never_read(place.as_ref());
        self.wanted = place;
        self.hand = Hand::OnTheKeys;
        self.have_all_read();
        self.go_to_the_place_wanted();
        to_wait_for
    }

    /// Opens the folders on the way to `file`, and the file. What is known of them is shown at once.
    fn open_down_to(&mut self, file: &str) {
        for (path, is) in way_to(file) {
            let is_open = self.open.get(path).is_some_and(|open| open.is == is);
            if !is_open {
                self.put_among_the_open(path, is);
            }
        }
        self.make_the_rows();
    }

    /// The way to `place`, or the root with none, where the core never said what is in some of it. It is waited for as a
    /// whole: what is known of the rest may be older than the folder that is new.
    fn way_never_read(&self, place: Option<&PlaceInTheTree>) -> Option<RowsAwaited> {
        let file = place.map_or(ROOT, |place| &place.file);
        let is_new = |(path, _)| {
            let open = self.open.get(path);
            open.is_some_and(|open| matches!(open.inside, Inside::NotRead))
        };
        let way = || way_to(file).map(|(path, _)| path.to_string());
        way_to(file)
            .any(is_new)
            .then(|| RowsAwaited::OnTheWay(way().collect()))
    }

    /// Has every open path read again. What is known of each is shown until then.
    pub(crate) fn have_all_read(&mut self) {
        for open in self.open.values_mut() {
            open.reading = Reading::Due;
        }
    }

    /// Something became of `file`: it was changed, made, deleted or renamed, or it is not what a row says of it. It is
    /// read again where it is open, and so is the open folder that shows it.
    ///
    /// A folder that is closed has nothing to read again. Where the core never spoke of that folder it may be as new as
    /// the file: for `src/new/a.rs` the open `src` is read again, which has no `new` yet.
    pub(crate) fn hear_of_a_file(&mut self, file: &str) {
        let shown = self.in_the_nearest_open_folder(file);
        let folder = folder_of(shown);
        let is_closed_in_it = shown != file && self.has_the_folder(folder, shown);
        let folder = (!is_closed_in_it).then_some(folder);
        for path in folder.into_iter().chain([file]) {
            if let Some(open) = self.open.get_mut(path) {
                open.reading = Reading::Due;
            }
        }
    }

    /// `src/new` for `src/new/deep/a.rs`, where `src` is open and `src/new` is not: what an open folder would show of
    /// `path`. The root is always open.
    fn in_the_nearest_open_folder<'path>(&self, path: &'path str) -> &'path str {
        let folder = folder_of(path);
        if self.open.contains_key(folder) {
            path
        } else {
            self.in_the_nearest_open_folder(folder)
        }
    }

    /// Whether the core said that the folder at `path` is in `folder`.
    fn has_the_folder(&self, folder: &str, path: &str) -> bool {
        let is_it = |entry: &WireEntry| {
            kind_of(entry) == Some(PathIs::Folder) && path_in(folder, &entry.name) == path
        };
        match self.open.get(folder).map(|open| &open.inside) {
            Some(Inside::Entries(entries, _)) => entries.iter().any(is_it),
            _ => false,
        }
    }

    pub(crate) fn has_paths_due(&self) -> bool {
        self.paths_due().next().is_some()
    }

    /// The paths that are due, 256 at most, or only those of the rows that are to be asked for `alone`. They are awaited
    /// with this.
    pub(crate) fn take_what_is_due(&mut self, alone: Option<&RowsAwaited>) -> Option<PathsDue> {
        let is_to_be_asked =
            |path: &&str| alone.is_none_or(|alone| alone.paths().iter().any(|one| one == path));
        let due = self.paths_due().filter(is_to_be_asked).take(MOST_PATHS);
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

    /// Takes what is in these `folders` and `files`. The cursor goes nearer to the place that the tree opened on, until it
    /// is there or a person moves it. After that it stays on its row.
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
        self.go_to_the_place_wanted();
    }

    /// The core answered nothing but `why`, which each path that it was asked for says.
    pub(crate) fn take_a_refusal(&mut self, why: &str) {
        for open in self.open.values_mut() {
            if open.reading == Reading::Awaited {
                open.inside = unreadable(Some(why));
            }
        }
        self.have_what_is_awaited(Reading::Done);
        self.make_the_rows();
        self.go_to_the_place_wanted();
    }

    /// What has become of the `rows` that a person waits for.
    pub(crate) fn what_became_of(&self, rows: &RowsAwaited) -> BecameOfTheRows {
        if !self.has_read(rows.paths().iter().map(String::as_str)) {
            return BecameOfTheRows::ToCome;
        }
        match rows {
            RowsAwaited::OnTheWay(_) => BecameOfTheRows::There,
            RowsAwaited::In(path) => match self.open.get(path) {
                Some(open) if open.inside.is_read() => BecameOfTheRows::There,
                _ => BecameOfTheRows::Missing,
            },
        }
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
                let inside = if folder.entries.is_empty() && folder.more == 0 {
                    Inside::Nothing("empty".to_string())
                } else {
                    Inside::Entries(folder.entries.clone(), folder.more)
                };
                self.put_inside(&folder.path, inside);
            }
            "gone" => self.take_the_end_of(&folder.path),
            _ => self.put_inside(&folder.path, unreadable(folder.reason.as_deref())),
        }
    }

    fn take_a_file(&mut self, file: &WireFileInside) {
        let inside = match file.is.as_str() {
            "listed" if !file.definitions.is_empty() => {
                Inside::Definitions(file.definitions.clone())
            }
            "listed" | "has_none" => Inside::Nothing("no definitions".to_string()),
            "does_not_parse" => Inside::Nothing("it does not parse".to_string()),
            "gone" => return self.take_the_end_of(&file.file),
            _ => unreadable(file.reason.as_deref()),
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

    /// Nothing is at `path` any more: it closes, and the open folder that showed it is read again.
    fn take_the_end_of(&mut self, path: &str) {
        if path == ROOT {
            return self.put_inside(ROOT, unreadable(Some("the folder is gone")));
        }
        self.open.remove(path);
        self.hear_of_a_file(path);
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

    /// Works out the rows. The cursor stays on what it is on, and that stays where it is on the screen: the rows that come
    /// or go above it move under nobody's hand. Where its row went, the cursor is on the one that is at its place now.
    fn make_the_rows(&mut self) {
        let was_on = self.rows.get(self.cursor).map(|row| row.name.clone());
        let above_it = self.cursor.saturating_sub(self.scroll.top());
        let was_in_sight = self.scroll.shows(self.cursor);
        let mut rows = Vec::new();
        self.add_the_rows_in(ROOT, 0, &mut rows);
        self.rows = rows;

        let last = self.rows.len().saturating_sub(1);
        let its_row = was_on.and_then(|name| self.row_of(&name));
        self.cursor = its_row.unwrap_or(self.cursor.min(last));
        let top = self.cursor.saturating_sub(above_it);
        self.scroll = self.scroll.beginning_at(top, self.rows.len());
        if was_in_sight {
            self.show_the_cursor();
        }
    }

    /// Adds the rows in the open `folder`, and below each open one of them its own.
    fn add_the_rows_in(&self, folder: &str, depth: usize, rows: &mut Vec<TreeRow>) {
        let (entries, more) = match self.open.get(folder).map(|open| &open.inside) {
            Some(Inside::Entries(entries, more)) => (entries, *more),
            Some(Inside::Nothing(why) | Inside::Unreadable(why)) => {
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
            Some(Inside::Nothing(why) | Inside::Unreadable(why)) => {
                vec![TreeRow::saying(why.clone(), file, depth)]
            }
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
    ///
    /// Where the core never said what is in the path that opens, its rows are given: what is pressed next is for them.
    pub(crate) fn go_in(&mut self) -> Option<RowsAwaited> {
        let (path, is, fold) = self.at_the_cursor()?;
        if fold == Fold::Closed {
            return self.open(path, is);
        }
        if self.rows_below_the_cursor() > 0 {
            self.go_to(self.cursor + 1);
        }
        None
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

    /// Opens the folder or the file with the cursor, or closes it where it is open. It gives the rows that are to be
    /// waited for, as [`Tree::go_in`] does.
    pub(crate) fn open_or_close(&mut self) -> Option<RowsAwaited> {
        match self.at_the_cursor()? {
            (path, is, Fold::Closed) => self.open(path, is),
            (path, _, Fold::Open) => {
                self.close(&path);
                None
            }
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
    fn open(&mut self, path: String, is: PathIs) -> Option<RowsAwaited> {
        for (below, open) in &mut self.open {
            if is_below(below, &path) {
                open.reading = Reading::Due;
            }
        }
        self.put_among_the_open(&path, is);
        self.make_the_rows();
        let to_wait_for = self.rows_not_read_at_the_cursor();
        if to_wait_for.is_none() {
            self.show_what_is_below_the_cursor();
        }
        to_wait_for
    }

    /// `path` is open, and is to be read. What the core said of it before it was closed is shown until then.
    fn put_among_the_open(&mut self, path: &str, is: PathIs) {
        let known = self.closed.remove(path).filter(|known| known.is == is);
        let open = OpenPath {
            reading: Reading::Due,
            ..known.unwrap_or_else(|| OpenPath::just_opened(is))
        };
        self.open.insert(path.to_string(), open);
    }

    fn close(&mut self, path: &str) {
        if let Some(closed) = self.open.remove(path)
            && closed.inside.is_read()
        {
            self.closed.insert(path.to_string(), closed);
        }
        self.make_the_rows();
    }

    fn the_cursors_path_is_not_read(&self) -> bool {
        self.rows_not_read_at_the_cursor().is_some()
    }

    /// The rows in the path of the row with the cursor, where it is open and the core has not said yet what is in it.
    pub(crate) fn rows_not_read_at_the_cursor(&self) -> Option<RowsAwaited> {
        let (path, ..) = self.at_the_cursor()?;
        let open = self.open.get(&path)?;
        matches!(open.inside, Inside::NotRead).then_some(RowsAwaited::In(path))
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

    /// A person goes over the rows or takes one. From now on the cursor goes where they send it, and not to the place that
    /// the tree opened on. With no row there yet nobody could, and the place stays wanted.
    pub(crate) fn a_person_goes_over_it(&mut self, hand: Hand) {
        self.hand = hand;
        if !self.rows.is_empty() {
            self.wanted = None;
        }
    }

    /// What the row `row` of the window is of. `None` below the last one.
    pub(crate) fn name_of_the_row_at(&self, row: usize) -> Option<RowName> {
        let is_seen = row < self.scroll.rows_shown();
        let row = self.rows.get(self.scroll.top() + row);
        row.filter(|_| is_seen).map(|row| row.name.clone())
    }

    /// Where the row of `name` is now, if it is there. A definition is where its text is, also where another of its name came
    /// above it. Once nothing has that text any more it is the one of its name at the same place among them.
    pub(crate) fn row_of(&self, name: &RowName) -> Option<usize> {
        let first = |is_it: fn(&RowName, &RowName) -> bool| {
            self.rows.iter().position(|row| is_it(&row.name, name))
        };
        first(RowName::is_the_node_of).or_else(|| first(RowName::has_the_name_of))
    }

    /// Puts the cursor on the row nearest to the place wanted: the smallest definition around the line, else the file, else
    /// the deepest folder on the way there. Once all of that way has been read the cursor is there, and what changes later
    /// moves it no more.
    fn go_to_the_place_wanted(&mut self) {
        let Some(place) = self.wanted.clone() else {
            return;
        };
        let is_on_the_way = |row: &TreeRow| is_on_the_way_to(&place, row);
        if let Some(nearest) = self.rows.iter().rposition(is_on_the_way) {
            self.cursor = nearest;
            if !self.scroll.shows(nearest) {
                self.show_the_cursor_in_the_middle();
            }
        }
        if self.has_read(way_to(&place.file).map(|(path, _)| path)) {
            self.wanted = None;
        }
    }

    /// Whether the core has nothing more to say of these `paths`. One that nobody sees does not count, as it is never asked
    /// for: its folder is gone, or beyond the first 1,000 entries of the one that it is in.
    fn has_read<'path>(&self, paths: impl IntoIterator<Item = &'path str>) -> bool {
        let is_read = |path: &str| {
            let open = self.open.get(path);
            open.is_none_or(|open| open.reading == Reading::Done || !self.is_in_open_folders(path))
        };
        paths.into_iter().all(is_read)
    }

    pub(crate) fn go_to(&mut self, row: usize) {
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

    /// The window begins half its height above the cursor: a row out of sight is seen with what is around it.
    fn show_the_cursor_in_the_middle(&mut self) {
        let above = self.scroll.rows_shown() / 2;
        let top = self.cursor.saturating_sub(above);
        self.scroll = self.scroll.beginning_at(top, self.rows.len());
        self.show_the_cursor();
    }

    fn show_the_cursor(&mut self) {
        if !self.rows.is_empty() {
            self.scroll = self.scroll.showing(self.cursor..=self.cursor);
        }
    }

    /// Moves the window by as little as shows the rows in the one with the cursor, as many as there is room for.
    fn show_what_is_below_the_cursor(&mut self) {
        if self.hand == Hand::OnThePointer {
            return;
        }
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

    /// The number of the one of `blocks` that shows the definition with the cursor and no more.
    pub(crate) fn block_of_the_row(&self, blocks: &[WireBlock]) -> Option<u64> {
        self.rows.get(self.cursor)?.block_of_its_own(blocks)
    }
}

fn unreadable(reason: Option<&str>) -> Inside {
    Inside::Unreadable(reason.unwrap_or(CANNOT_BE_READ).to_string())
}

/// The root, each folder on the way to `file`, and the file: the root, `src`, `src/kernel` and `src/kernel/text.rs`. The way
/// to the root is the root alone.
fn way_to(file: &str) -> impl Iterator<Item = (&str, PathIs)> {
    let ends = file.match_indices('/').map(|(end, _)| end);
    let folders = ends.map(|end| (&file[..end], PathIs::Folder));
    let itself = (file != ROOT).then_some((file, PathIs::File));
    let root = (ROOT, PathIs::Folder);
    std::iter::once(root).chain(folders).chain(itself)
}

/// What `entry` is, where it is something that opens. A link does not.
fn kind_of(entry: &WireEntry) -> Option<PathIs> {
    match entry.is.as_str() {
        "folder" => Some(PathIs::Folder),
        "file" => Some(PathIs::File),
        _ => None,
    }
}

/// Whether `row` is of a folder around the file of `place`, of that file, or of a definition around its line.
fn is_on_the_way_to(place: &PlaceInTheTree, row: &TreeRow) -> bool {
    match (&row.name, &row.is) {
        (RowName::Path(path), _) => *path == place.file || is_below(&place.file, path),
        (RowName::Definition { file, .. }, TreeRowIs::Definition { lines, .. }) => {
            *file == place.file && (lines.0..=lines.1).contains(&place.line)
        }
        _ => false,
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
