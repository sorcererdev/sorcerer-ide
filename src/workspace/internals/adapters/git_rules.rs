//! Git's ignore rules for one path, for the disk files adapter.
//!
//! The walks of the disk files adapter say what Git ignores of the files that are there. This says it of a path where
//! maybe nothing is, by the same rules in the same order. `tests/workspace_git_rules.rs` holds the two against each other.

use std::fs::Metadata;
use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder, Glob};

use crate::platform::adapters::git_folder::git_folder;
use crate::workspace::internals::adapters::persons_ignore_file::persons_ignore_file;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::folder::ToGit;

/// Whether a rule fits a name in another case, as Git has it by default where the disk takes both for one name. There
/// the rule `.env` holds for `.ENV` too.
const ANY_CASE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// The rules of a repository, as they are now.
pub struct GitRules<'a> {
    root: &'a Path,
}

impl<'a> GitRules<'a> {
    /// The rules of the repository at `root`, the folder that holds `.git`.
    pub fn of_the_repository_at(root: &'a Path) -> GitRules<'a> {
        GitRules { root }
    }

    /// What the rules say of a plain file at `file`: ignored where a rule names it or a folder that it is in.
    ///
    /// For `src/deep/a.log` it asks for `src`, then `src/deep`, then the file, each by the rules of the folders above it.
    /// What is in an ignored folder is ignored, whatever a rule further in says. An `Err` says why it cannot be told: a
    /// file of rules cannot be read, or no repository is here.
    pub fn of_the_file(&self, file: &FilePath) -> Result<ToGit, String> {
        let mut rules = InForce::above(self.root)?;
        let mut path = self.root.to_path_buf();
        let mut names = file.as_str().split('/').peekable();
        while let Some(name) = names.next() {
            rules = rules.in_the_folder(&path)?;
            path.push(name);
            let is_a_folder = names.peek().is_some();
            if rules.ignore(&path, is_a_folder)? {
                return Ok(ToGit::Ignored);
            }
        }
        Ok(ToGit::Kept)
    }
}

/// The rules in force in one folder.
struct InForce {
    /// Those of the repository that the folder is in. `None` above the first.
    of_the_repository: Option<OfTheRepository>,
    /// Those of the person's global file.
    of_the_person: Gitignore,
}

struct OfTheRepository {
    /// The rules of each `.gitignore` from the repository's root to the folder, the outermost first.
    of_folders: Vec<Gitignore>,
    /// Those of `info/exclude` in the Git folder.
    exclude: Gitignore,
}

impl InForce {
    /// Before the first folder: none but the person's own. One such as `/built` holds in `root`.
    fn above(root: &Path) -> Result<InForce, String> {
        let of_the_person = match persons_ignore_file(root)? {
            Some(file) => rules_in(root, &file)?,
            None => Gitignore::empty(),
        };
        Ok(InForce {
            of_the_repository: None,
            of_the_person,
        })
    }

    /// These rules once `folder`, which is right below, is gone into. With a `.git` in it a repository begins there, and
    /// the rules of the one around it end.
    fn in_the_folder(self, folder: &Path) -> Result<InForce, String> {
        let begun = match git_folder(folder)? {
            Some(git_folder) => Some(OfTheRepository {
                of_folders: Vec::new(),
                exclude: rules_in(folder, &shared_git_folder(git_folder)?.join("info/exclude"))?,
            }),
            None => self.of_the_repository,
        };
        let of_the_folder = rules_in(folder, &folder.join(".gitignore"))?;
        let of_the_repository = begun.map(|mut repository| {
            repository.of_folders.push(of_the_folder);
            repository
        });
        Ok(InForce {
            of_the_repository,
            ..self
        })
    }

    /// Whether `path`, straight in the folder, is ignored by itself. The first rule that names it decides: that of the
    /// innermost `.gitignore`, then that of `info/exclude`, then the person's.
    fn ignore(&self, path: &Path, is_a_folder: bool) -> Result<bool, String> {
        let repository = self.of_the_repository.as_ref();
        let repository = repository.ok_or("there is no Git folder here")?;
        let innermost_first = repository.of_folders.iter().rev();
        let decides = innermost_first
            .chain([&repository.exclude, &self.of_the_person])
            .map(|rules| rules.matched(path, is_a_folder))
            .find(|named: &Match<&Glob>| !named.is_none());
        Ok(decides.is_some_and(|named| named.is_ignore()))
    }
}

/// The rules in the file at `path`, which hold from `folder` on. None where there is no such file. A line that is no rule is
/// passed over, as Git does.
fn rules_in(folder: &Path, path: &Path) -> Result<Gitignore, String> {
    if !what_is_at(path)?.is_some_and(|found| found.is_file()) {
        return Ok(Gitignore::empty());
    }
    let mut rules = GitignoreBuilder::new(folder);
    in_the_case_of_the_disk(&mut rules);
    refuse_what_was_not_read(rules.add(path))?;
    rules.build().map_err(|error| error.to_string())
}

/// Goes on where all of the file was read, though a line of it may be no rule.
fn refuse_what_was_not_read(error: Option<ignore::Error>) -> Result<(), String> {
    match error {
        Some(error) if error.is_io() => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn in_the_case_of_the_disk(rules: &mut GitignoreBuilder) {
    rules
        .case_insensitive(ANY_CASE)
        .expect("the case is set before the first rule");
}

/// The Git folder that all worktrees of the repository share, where `git_folder` is that of one. It is named in the file
/// `commondir`, which only the folder of a further worktree has.
fn shared_git_folder(git_folder: PathBuf) -> Result<PathBuf, String> {
    let names_it = git_folder.join("commondir");
    if what_is_at(&names_it)?.is_none() {
        return Ok(git_folder);
    }
    let named = std::fs::read_to_string(names_it).map_err(|error| error.to_string())?;
    Ok(git_folder.join(named.trim_end()))
}

fn what_is_at(path: &Path) -> Result<Option<Metadata>, String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match std::fs::metadata(path) {
        Ok(found) => Ok(Some(found)),
        Err(error) if matches!(error.kind(), NotFound | NotADirectory) => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}
