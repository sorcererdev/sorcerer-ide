//! File paths: a file named by its path from the repository's root, refused if it would leave the
//! root or go into `.git`.

use std::fmt;

use super::refusal::Refusal;

/// The path of a file from the repository's root, with `/` between its parts, such as
/// `src/kernel/text.rs`.
///
/// A path that exists is safe to join to the root: it is not empty, it does not start with `/`,
/// and no part of it is empty, `.` or `..`, so it can only name something under the root. No
/// part is `.git`, in any case (`.GIT` too), so it never names the repository's own records.
/// There is one way to spell each file: `./src/a.rs` and `src//a.rs` are refused, not read as
/// `src/a.rs`. A disk can still give one file two names, by a link or by ignoring case, so the
/// workspace also checks a path against the file's own spelling on the disk (see [`Spelling`])
/// and refuses any other.
///
/// ```
/// use sorcerer_ide::workspace::{FilePath, Refusal};
///
/// assert_eq!(FilePath::new("src/kernel/text.rs").unwrap().as_str(), "src/kernel/text.rs");
/// assert_eq!(
///     FilePath::new("src/../../x"),
///     Err(Refusal::PathOutsideTheRoot { path: "src/../../x".to_string() })
/// );
/// assert_eq!(
///     FilePath::new(".git/config"),
///     Err(Refusal::PathIntoGit { path: ".git/config".to_string() })
/// );
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FilePath(String);

impl FilePath {
    /// The path, or why it is refused. A path that would leave the root is refused as outside it
    /// even when it also names `.git`.
    pub fn new(path: &str) -> Result<FilePath, Refusal> {
        if path.starts_with('/') || path.split('/').any(leaves_the_root) {
            return Err(Refusal::PathOutsideTheRoot {
                path: path.to_string(),
            });
        }
        if path.split('/').any(goes_into_git) {
            return Err(Refusal::PathIntoGit {
                path: path.to_string(),
            });
        }
        Ok(FilePath(path.to_string()))
    }

    /// The path as it was given, such as `src/kernel/text.rs`.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file's own name: `text.rs` for `src/kernel/text.rs`.
    pub fn name(&self) -> &str {
        self.folder_and_name().1
    }

    /// The folder that the file is in, `src/kernel` for `src/kernel/text.rs`, or `None` for a file in the root.
    pub fn folder(&self) -> Option<FilePath> {
        let (folder, _) = self.folder_and_name();
        (!folder.is_empty()).then(|| FilePath(folder.to_string()))
    }

    /// Whether this path is `other` with only the case of the file's own name changed: the folders
    /// are the same, and the names are equal but for case. A path is no change of case of itself.
    ///
    /// ```
    /// use sorcerer_ide::workspace::FilePath;
    ///
    /// let readme = FilePath::new("src/readme.md").unwrap();
    /// let is_one = |path: &str| FilePath::new(path).unwrap().is_a_change_of_case_of(&readme);
    /// assert!(is_one("src/README.md"));
    /// assert!(!is_one("SRC/readme.md"));
    /// assert!(!is_one("src/readme.txt"));
    /// assert!(!is_one("src/readme.md"));
    /// ```
    pub fn is_a_change_of_case_of(&self, other: &FilePath) -> bool {
        let (folder, name) = self.folder_and_name();
        let (other_folder, other_name) = other.folder_and_name();
        folder == other_folder
            && name != other_name
            && name.to_lowercase() == other_name.to_lowercase()
    }

    /// The folders and the file's own name: `src/kernel` and `text.rs`, or `""` and `README.md`
    /// for a file in the root.
    fn folder_and_name(&self) -> (&str, &str) {
        self.0.rsplit_once('/').unwrap_or(("", &self.0))
    }

    /// Whether the file is the editor's own: in the folder `.sorcerer-ide` at the root, in any case, as a disk may take
    /// `.Sorcerer-IDE` for the same folder. The person's notes are there. No agent is given such a file.
    pub fn is_the_editors_own(&self) -> bool {
        let first = self.0.split('/').next();
        first.is_some_and(|part| part.eq_ignore_ascii_case(".sorcerer-ide"))
    }

    /// Whether this path is the file's own spelling on the disk, so that one file on the disk is
    /// only ever one open file. A path with nothing at it is checked as it would lie. A link that
    /// leads outside the root, or into `.git` in any case, is refused as that path typed would
    /// be. A path beneath a file is refused as one the disk cannot hold. Any other spelling is
    /// refused with the file's own.
    ///
    /// ```
    /// use sorcerer_ide::workspace::{FilePath, Refusal, Spelling};
    ///
    /// let typed = FilePath::new("src/A.rs").unwrap();
    /// assert_eq!(
    ///     typed.check_spelling(Spelling::Under("src/a.rs".to_string())),
    ///     Err(Refusal::AnotherSpelling {
    ///         path: typed.clone(),
    ///         spelling: FilePath::new("src/a.rs").unwrap(),
    ///     })
    /// );
    /// assert_eq!(typed.check_spelling(Spelling::Under("src/A.rs".to_string())), Ok(()));
    /// ```
    pub fn check_spelling(&self, spelling: Spelling) -> Result<(), Refusal> {
        let own = match spelling {
            Spelling::Under(own) if own == self.0 => return Ok(()),
            Spelling::Under(own) => own,
            Spelling::Outside => return Err(self.outside_the_root()),
            Spelling::NotInAFolder { part } => {
                return Err(Refusal::Disk {
                    file: self.clone(),
                    message: format!("{part} is not a folder"),
                });
            }
        };
        match FilePath::new(&own) {
            Ok(spelling) => Err(Refusal::AnotherSpelling {
                path: self.clone(),
                spelling,
            }),
            Err(Refusal::PathIntoGit { .. }) => Err(Refusal::PathIntoGit {
                path: self.0.clone(),
            }),
            Err(_) => Err(self.outside_the_root()),
        }
    }

    fn outside_the_root(&self) -> Refusal {
        Refusal::PathOutsideTheRoot {
            path: self.0.clone(),
        }
    }
}

/// How the disk names the file at a path: its own spelling, with every link followed and each
/// name as the disk holds it. On a disk that ignores case, `src/A.rs` is spelled `src/a.rs` when
/// the file was made as `a.rs`; a link `src/b.rs` to `a.rs` is spelled `src/a.rs` too. A file not
/// made yet is spelled by where it would lie: with `linked` a link to `src`, `linked/new.rs` is
/// spelled `src/new.rs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spelling {
    /// The file's own path from the root, with `/` between its parts. It is `""` for the root
    /// itself.
    Under(String),
    /// The path leads, through a link, to something outside the root.
    Outside,
    /// No file can be at the path: `part`, the front of it that is there, is not a folder. With
    /// a file at `src/x`, the `part` of `src/x/new.rs` is `src/x`.
    NotInAFolder { part: String },
}

/// Whether one part of a path could name something other than a file or folder under the one
/// before it. On Windows a `\` also separates parts and a `:` names a drive (`C:`), so both are
/// refused everywhere, which keeps a path's meaning the same on every system.
fn leaves_the_root(part: &str) -> bool {
    matches!(part, "" | "." | "..") || part.contains(['\\', ':'])
}

/// Whether one part of a path is `.git`. Case is ignored: on the usual macOS and Windows disks
/// `.GIT` is the same folder as `.git`.
fn goes_into_git(part: &str) -> bool {
    part.eq_ignore_ascii_case(".git")
}

impl fmt::Display for FilePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
