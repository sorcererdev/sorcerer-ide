//! Folders: a folder named by its path from the repository's root, and what is in it.

use super::file_path::FilePath;
use super::refusal::Refusal;

/// The path of a folder from the repository's root, such as `src/kernel`, and the empty path for the root itself.
///
/// Any other than the root's is safe to join to the root for the reasons that a [`FilePath`] is: it never leaves the root
/// and never goes into `.git`.
///
/// ```
/// use sorcerer_ide::workspace::{FilePath, FolderPath};
///
/// let lib = FilePath::new("src/lib.rs").unwrap();
/// assert_eq!(FolderPath::of(&lib), FolderPath::new("src").unwrap());
/// assert_eq!(FolderPath::new("").unwrap(), FolderPath::root());
/// assert!(FolderPath::new("src/").is_err());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderPath(Option<FilePath>);

impl FolderPath {
    /// The path, or why it is refused, as that of a file would be.
    pub fn new(path: &str) -> Result<FolderPath, Refusal> {
        match path {
            "" => Ok(FolderPath::root()),
            path => Ok(FolderPath(Some(FilePath::new(path)?))),
        }
    }

    pub fn root() -> FolderPath {
        FolderPath(None)
    }

    /// The folder that `file` is in: `src` for `src/lib.rs`, and the root for `README.md`.
    pub fn of(file: &FilePath) -> FolderPath {
        FolderPath(file.folder())
    }

    /// The path, or `None` for the root, which has no name.
    pub fn below_the_root(&self) -> Option<&FilePath> {
        self.0.as_ref()
    }

    /// The names on the way from the root: `src` and `kernel` for `src/kernel`, and none for the root.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().flat_map(|path| path.as_str().split('/'))
    }

    /// The path of what is called `name` in this folder, or why there is none to give: it is `.git`, or a name with a `\`
    /// or a `:` in it.
    pub fn with(&self, name: &str) -> Result<FilePath, Refusal> {
        match &self.0 {
            Some(path) => FilePath::new(&format!("{path}/{name}")),
            None => FilePath::new(name),
        }
    }

    /// What of this folder `file` is, or lies in, with its name. `src` has the file `lib.rs` for `src/lib.rs`, and the
    /// folder `kernel` for `src/kernel/text.rs`. `None` for a file that is elsewhere.
    pub fn entry_with<'a>(&self, file: &'a FilePath) -> Option<(&'a str, EntryIs)> {
        let under = match &self.0 {
            Some(path) => {
                let behind = file.as_str().strip_prefix(path.as_str())?;
                behind.strip_prefix('/')?
            }
            None => file.as_str(),
        };
        Some(match under.split_once('/') {
            Some((folder, _)) => (folder, EntryIs::Folder),
            None => (under, EntryIs::File),
        })
    }
}

/// One thing in a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its own name, such as `text.rs`.
    pub name: String,
    pub is: EntryIs,
    pub to_git: ToGit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryIs {
    Folder,
    File,
    /// A link to a file or a folder, or to nothing. It is named and never followed.
    Link {
        /// Where it leads, in the link's own words, such as `../shared/a.rs`.
        leads_to: String,
    },
}

/// How a file or a folder stands to Git's ignore rules. What is kept comes before what is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToGit {
    /// No rule names it, whether it was ever committed or not.
    Kept,
    /// A rule names it or a folder that it is in.
    Ignored,
}

/// `entries` as a tree shows them: the folders first, then the files and the links, each by name in any case. With them
/// comes how many there are beyond the first `most`, which are left out.
pub fn in_the_order_of_a_tree(mut entries: Vec<Entry>, most: usize) -> (Vec<Entry>, usize) {
    let is_no_folder = |entry: &Entry| entry.is != EntryIs::Folder;
    entries.sort_by_cached_key(|entry| {
        (
            is_no_folder(entry),
            entry.name.to_lowercase(),
            entry.name.clone(),
        )
    });
    let more = entries.len().saturating_sub(most);
    entries.truncate(most);
    (entries, more)
}
