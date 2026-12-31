//! Git's ignore rules for one path, for the disk files adapter.
//!
//! The walks of the disk files adapter say what Git ignores of the files that are there. This says it of a path where
//! maybe nothing is, by the same rules in the same order. `tests/workspace_git_rules.rs` holds the two against each other.
//! They differ on purpose in a repository inside this one, whose files the walks show and this never gives as kept.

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
    ///
    /// A file in a repository inside this one is given as ignored too: Git takes such a folder as one thing and never the
    /// files in it. With a `.git` in `lib/clone`, that is `lib/clone/a.rs`.
    pub fn of_the_file(&self, file: &FilePath) -> Result<ToGit, String> {
        let mut rules = InForce::in_the_root(self.root)?;
        let mut path = self.root.to_path_buf();
        let mut names = file.as_str().split('/').peekable();
        while let Some(name) = names.next() {
            path.push(name);
            let is_a_folder = names.peek().is_some();
            if rules.ignore(&path, is_a_folder) {
                return Ok(ToGit::Ignored);
            }
            if is_a_folder {
                if is_a_repository_of_its_own(&path)? {
                    return Ok(ToGit::Ignored);
                }
                rules = rules.in_the_folder(&path)?;
            }
        }
        Ok(ToGit::Kept)
    }
}

/// The rules in force in one folder.
struct InForce {
    /// Those of each `.gitignore` from the repository's root to the folder, the outermost first.
    of_folders: Vec<Gitignore>,
    /// Those of `info/exclude` in the Git folder.
    exclude: Gitignore,
    /// Those of the person's global file.
    of_the_person: Gitignore,
}

impl InForce {
    /// Those in `root`, the folder that holds `.git`, also where that is a file, as in a further worktree. The person's own
    /// hold from there on too, such as `/built`.
    fn in_the_root(root: &Path) -> Result<InForce, String> {
        let git_folder = git_folder(root)?.ok_or("there is no Git folder here")?;
        let of_the_person = match persons_ignore_file(root)? {
            Some(file) => rules_in(root, &file)?,
            None => Gitignore::empty(),
        };
        let above_every_folder = InForce {
            of_folders: Vec::new(),
            exclude: rules_in(root, &shared_git_folder(git_folder)?.join("info/exclude"))?,
            of_the_person,
        };
        above_every_folder.in_the_folder(root)
    }

    /// These rules once `folder`, which is right below, is gone into.
    fn in_the_folder(mut self, folder: &Path) -> Result<InForce, String> {
        let of_the_folder = rules_in(folder, &folder.join(".gitignore"))?;
        self.of_folders.push(of_the_folder);
        Ok(self)
    }

    /// Whether `path`, straight in the folder, is ignored by itself. The first rule that names it decides: that of the
    /// innermost `.gitignore`, then that of `info/exclude`, then the person's.
    fn ignore(&self, path: &Path, is_a_folder: bool) -> bool {
        let innermost_first = self.of_folders.iter().rev();
        let decides = innermost_first
            .chain([&self.exclude, &self.of_the_person])
            .map(|rules| rules.matched(path, is_a_folder))
            .find(|named: &Match<&Glob>| !named.is_none());
        decides.is_some_and(|named| named.is_ignore())
    }
}

/// Whether `folder`, which is below the root, has a `.git`: a clone, a submodule or a further worktree. It may be a folder,
/// a file or a link, and it is not asked whether it leads anywhere.
fn is_a_repository_of_its_own(folder: &Path) -> Result<bool, String> {
    let found = std::fs::symlink_metadata(folder.join(".git"));
    Ok(if_it_is_there(found, folder)?.is_some())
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
    if_it_is_there(std::fs::metadata(path), path)
}

/// What the system said of `path`, `None` where nothing is there.
fn if_it_is_there(
    said: std::io::Result<Metadata>,
    path: &Path,
) -> Result<Option<Metadata>, String> {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    match said {
        Ok(found) => Ok(Some(found)),
        Err(error) if matches!(error.kind(), NotFound | NotADirectory) => Ok(None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}
