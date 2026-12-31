//! The disk files adapter: the files port of the workspace feature, as the running core uses it.

use ignore::{WalkBuilder, WalkState};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{DirEntry, File, FileType, Metadata, Permissions};
use std::io::{ErrorKind, Write};
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, ScopedJoinHandle};

use crate::workspace::internals::adapters::git_rules::GitRules;
use crate::workspace::internals::domain::disk_stamp::DiskStamp;
use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::domain::folder::{Entry, EntryIs, FolderPath, ToGit};
use crate::workspace::internals::ports::files::{Files, Found, Listed, Renamed, WrittenNew};

/// How many threads read the folders of the whole repository, for a list of its files.
const THREADS_THAT_LIST: usize = 4;

/// The files under the repository's root on the disk. `src/a.rs` is read from `root/src/a.rs`; a
/// `FilePath` cannot leave the root, so nothing outside it is read.
///
/// It holds no feature logic: a decision belongs in the domain, a command or a query.
#[derive(Debug)]
pub struct DiskFiles {
    /// The repository's root: the folder that holds `.git`.
    pub root: PathBuf,
}

impl Files for DiskFiles {
    /// The system's own path of the file (`canonicalize`), from the root's own path. On the
    /// usual macOS disk that gives each name as it was made, so `src/A.rs` is spelled `src/a.rs`.
    ///
    /// A file with nothing at it is spelled by the folders that are there: with `linked` a link to
    /// `src`, `linked/new.rs` is spelled `src/new.rs`. A link that leads nowhere has nothing
    /// at it, so `broken` and `broken/new.rs` are spelled as typed. Where the front that is there
    /// is a file, with parts left to go beneath it, nothing can be made there.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String> {
        let root = std::fs::canonicalize(&self.root).map_err(|error| error.to_string())?;
        let parts: Vec<&str> = file.as_str().split('/').collect();
        let (own, left) = longest_front_that_is_there(&root, &parts)?;
        if !left.is_empty() && !own.is_dir() {
            let part = parts[..parts.len() - left.len()].join("/");
            return Ok(Spelling::NotInAFolder { part });
        }
        Ok(spelling_under(&root, own, left))
    }

    /// Reading a folder fails with one error on Unix and another on Windows, where it reads like
    /// a file that may not be opened. So when a read fails, the path is asked whether it is a
    /// folder, and the error is not used to tell.
    fn read(&self, file: &FilePath) -> Result<Found, String> {
        let path = self.root.join(file.as_str());
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Found::File(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Found::Nothing),
            Err(_) if path.is_dir() => Ok(Found::Folder),
            Err(error) => Err(error.to_string()),
        }
    }

    /// `metadata` follows a link, as `read` does.
    fn stamp(&self, file: &FilePath) -> Result<Option<DiskStamp>, String> {
        match std::fs::metadata(self.root.join(file.as_str())) {
            Ok(found) if found.is_file() => stamp_of(&found).map(Some),
            Ok(_) => Ok(None),
            Err(error) if is_nothing_there(&error) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Writes a temporary file beside the target, with the target's permissions, forces it to
    /// the disk, and renames it over the target, so a crash leaves the old bytes or the new.
    ///
    /// The workspace has already refused a path that is not the file's own spelling, so the
    /// target is the real file, not a link. Should a link have been swapped in since, the write
    /// is refused rather than made through it, as the link could lead out of the root.
    fn write(&self, file: &FilePath, bytes: &[u8]) -> Result<(), String> {
        let target = self.root.join(file.as_str());
        let permissions = permissions_of(&target)?;
        let temporary = temporary_beside(&target);
        write_synced(&temporary, bytes, permissions)
            .and_then(|()| std::fs::rename(&temporary, &target))
            .map_err(|error| {
                // Best effort: a temporary file left behind is only litter.
                let _ = std::fs::remove_file(&temporary);
                error.to_string()
            })
    }

    /// Makes the missing folders, writes a temporary file beside the target and forces it to the
    /// disk, then puts it in its place in a way that fails when the place is taken (see
    /// `put_in_a_free_place`). The temporary file is taken away however that ends.
    fn write_new(&self, file: &FilePath, bytes: &[u8]) -> Result<WrittenNew, String> {
        let target = self.root.join(file.as_str());
        match make_the_folders_of(&target) {
            Ok(()) => {}
            Err(error) if is_something_else_there(&error) => return Ok(WrittenNew::NotInAFolder),
            Err(error) => return Err(error.to_string()),
        }
        let temporary = temporary_beside(&target);
        let written = write_synced(&temporary, bytes, None)
            .and_then(|()| put_in_a_free_place(&temporary, &target, bytes));
        // Best effort: a temporary file left behind is only litter, which the next write of the
        // file takes away first.
        let _ = std::fs::remove_file(&temporary);
        written.map_err(|error| error.to_string())
    }

    /// Makes the missing folders, then gives the file its new name in a way that fails when the
    /// name is taken, and takes the old one away (see `rename_to_a_free_place`).
    fn rename(&self, from: &FilePath, to: &FilePath) -> Result<Renamed, String> {
        let source = self.root.join(from.as_str());
        let target = self.root.join(to.as_str());
        match make_the_folders_of(&target) {
            Ok(()) => {}
            Err(error) if is_something_else_there(&error) => return Ok(Renamed::NotInAFolder),
            Err(error) => return Err(error.to_string()),
        }
        rename_to_a_free_place(&source, &target).map_err(|error| error.to_string())
    }

    /// `remove_file` takes a link away itself, not what it leads to.
    fn remove(&self, file: &FilePath) -> Result<(), String> {
        remove_if_there(&self.root.join(file.as_str())).map_err(|error| error.to_string())
    }

    /// The walk passes over what it cannot read, so the root is asked first.
    fn list(&self) -> Result<Vec<FilePath>, String> {
        std::fs::read_dir(&self.root).map_err(|error| error.to_string())?;
        let found = found_by(walk_of(&self.root, |_| true).threads(THREADS_THAT_LIST));
        Ok(self.plain_files_of(&found))
    }

    /// Git's rules are asked in one walk, which gives what is kept: files, links and folders. What such a folder has
    /// beside them is ignored, so no rule is written for that here.
    fn list_with_ignored(&self, most_in_a_folder: usize) -> Result<Listed, String> {
        std::fs::read_dir(&self.root).map_err(|error| error.to_string())?;
        let found = found_by(walk_of(&self.root, |_| true).threads(THREADS_THAT_LIST));
        let kept: HashSet<&Path> = found.iter().map(ignore::DirEntry::path).collect();
        let folders = found.iter().filter(|entry| is_a_folder(entry));
        let folders: Vec<&Path> = folders.map(ignore::DirEntry::path).collect();
        let ignored = ignored_files_of_each(&folders, &kept, most_in_a_folder);
        let ignored = ignored.iter();
        Ok(Listed {
            ignored: ignored
                .filter_map(|path| file_path_under(&self.root, path))
                .collect(),
            kept: self.plain_files_of(&found),
        })
    }

    /// `read_dir` gives all that is in the folder, and a walk with Git's rules what of it is kept. The walk goes from the
    /// root down to this folder alone, so it reads the rules of each folder on the way. It never comes to a folder in an
    /// ignored one, all of which is ignored then.
    fn folder(&self, folder: &FolderPath) -> Result<Option<Vec<Entry>>, String> {
        let names = folder.names();
        let path = names.fold(self.root.clone(), |path, name| path.join(name));
        let there: Vec<DirEntry> = match std::fs::read_dir(&path) {
            Ok(there) => there.filter_map(Result::ok).collect(),
            Err(error) if is_nothing_there(&error) || path.is_file() => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let kept = names_kept_in(&self.root, &path, folder.names().count());
        let entries = there.iter();
        Ok(Some(
            entries
                .filter_map(|found| entry_of(found, folder, &kept))
                .collect(),
        ))
    }

    /// A walk finds only what is there, so the rules are read here one folder after the other (see `GitRules`).
    fn by_the_rules_of_git(&self, file: &FilePath) -> Result<ToGit, String> {
        GitRules::of_the_repository_at(&self.root).of_the_file(file)
    }
}

impl DiskFiles {
    /// The plain files among `found`.
    fn plain_files_of(&self, found: &[ignore::DirEntry]) -> Vec<FilePath> {
        let files = found
            .iter()
            .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()));
        files
            .filter_map(|entry| file_path_under(&self.root, entry.path()))
            .collect()
    }
}

/// The walk over what is under `root` and part of the repository: hidden files too, without what
/// `.gitignore`, `.git/info/exclude` and the person's global ignore file name, and without
/// anything named `.git`. The rules are Git's alone, so `.ignore` files, which are for other
/// tools, are not read, nor is anything above the root. Every choice is made here, none left to
/// the crate. A folder for which `goes_to` is false is not gone into, and neither it nor a file for which it is false is given.
fn walk_of(root: &Path, goes_to: impl Fn(&Path) -> bool + Send + Sync + 'static) -> WalkBuilder {
    let mut walk = WalkBuilder::new(root);
    walk.hidden(false)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(true)
        // A `.git` that is a file counts too, as in a Git worktree. With this on, the rules of
        // one repository also end at another that lies inside it, as they do for Git.
        .require_git(true)
        .ignore_case_insensitive(false)
        .follow_links(false)
        // A rule of the global file such as `/built` is read from this folder, else from the one
        // the program was started in.
        .current_dir(root)
        // The builder keeps one filter only, the last that it is given.
        .filter_entry(move |entry| !is_git(entry.file_name()) && goes_to(entry.path()));
    walk
}

/// All that `walk` finds and can read, in no order. The walk of the crate that goes on several threads is used for one
/// thread too: the other one opens each folder before it asks whether to go into it, and so all those beside the way.
fn found_by(walk: &WalkBuilder) -> Vec<ignore::DirEntry> {
    let found = Mutex::new(Vec::new());
    walk.build_parallel().run(|| {
        Box::new(|entry| {
            let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
            found.extend(entry.ok());
            WalkState::Continue
        })
    });
    found.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `name` is `.git`, in any case.
fn is_git(name: &OsStr) -> bool {
    name.eq_ignore_ascii_case(".git")
}

/// Whether the walk has gone into `entry`. The root is a folder also where it is named through a link.
fn is_a_folder(entry: &ignore::DirEntry) -> bool {
    entry.depth() == 0 || entry.file_type().is_some_and(|kind| kind.is_dir())
}

/// What `ignored_files_of` gives for each of `folders`, which threads share as the walk's do.
fn ignored_files_of_each(folders: &[&Path], kept: &HashSet<&Path>, most: usize) -> Vec<PathBuf> {
    let of_a_share = |share: &[&Path]| -> Vec<PathBuf> {
        let share = share.iter();
        share
            .flat_map(|folder| ignored_files_of(folder, kept, most))
            .collect()
    };
    let folders_in_a_share = folders.len().div_ceil(THREADS_THAT_LIST).max(1);
    thread::scope(|scope| {
        let shares = folders.chunks(folders_in_a_share);
        let read: Vec<_> = shares
            .map(|share| scope.spawn(move || of_a_share(share)))
            .collect();
        let read = read.into_iter().map(ScopedJoinHandle::join);
        read.flat_map(|share| share.unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}

/// The plain files in `folder` that Git ignores, where `kept` has all that it does not. The files of an ignored folder in
/// it are among them, unless there is more than `most` in that. So are those straight in it, as with a rule `data/*`,
/// unless there are more than `most` of them. A folder that cannot be read is passed over.
fn ignored_files_of(folder: &Path, kept: &HashSet<&Path>, most: usize) -> Vec<PathBuf> {
    let mut straight_in_it = Vec::new();
    let mut in_its_folders = Vec::new();
    for (path, kind) in paths_in(folder) {
        if kept.contains(path.as_path()) {
            continue;
        }
        if kind.is_dir() {
            in_its_folders.extend(files_below(path, most).unwrap_or_default());
        } else if kind.is_file() && straight_in_it.len() <= most {
            // One more than `most` is enough to say that there are too many.
            straight_in_it.push(path);
        }
    }
    if straight_in_it.len() <= most {
        in_its_folders.extend(straight_in_it);
    }
    in_its_folders
}

/// The plain files in `folder` and in the folders below it, or `None` once more than `most` entries were looked at
/// in them all. Folders and links count too, so an ignored folder of 200,000 empty folders is given up as soon as one of
/// 200,000 files. No link is followed.
fn files_below(folder: PathBuf, most: usize) -> Option<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![folder];
    let mut looked_at = 0;
    while let Some(folder) = folders.pop() {
        for (path, kind) in paths_in(&folder) {
            looked_at += 1;
            if looked_at > most {
                return None;
            }
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                files.push(path);
            }
        }
    }
    Some(files)
}

/// What is in `folder`, but for `.git`. A link is one, whatever it leads to.
fn paths_in(folder: &Path) -> impl Iterator<Item = (PathBuf, FileType)> {
    let found = std::fs::read_dir(folder).into_iter().flatten();
    found
        .filter_map(Result::ok)
        .filter(|entry| !is_git(&entry.file_name()))
        .filter_map(|entry| Some((entry.path(), entry.file_type().ok()?)))
}

/// The names of what Git keeps in `folder`, which is `depth` folders below `root`.
fn names_kept_in(root: &Path, folder: &Path, depth: usize) -> HashSet<OsString> {
    let folder = folder.to_path_buf();
    let is_on_the_way = move |path: &Path| {
        folder.starts_with(path) || path.parent().is_some_and(|parent| parent == folder)
    };
    let in_the_folder = depth + 1;
    let mut walk = walk_of(root, is_on_the_way);
    let found = found_by(walk.max_depth(Some(in_the_folder)).threads(1));
    let found = found.iter().filter(|entry| entry.depth() == in_the_folder);
    found
        .map(|entry| entry.file_name().to_os_string())
        .collect()
}

/// `found` as the port gives it, or `None` for what it leaves out. `kept` has the names in `folder` that Git keeps.
fn entry_of(found: &DirEntry, folder: &FolderPath, kept: &HashSet<OsString>) -> Option<Entry> {
    let name = found.file_name();
    let to_git = if kept.contains(&name) {
        ToGit::Kept
    } else {
        ToGit::Ignored
    };
    let name = name.into_string().ok()?;
    folder.with(&name).ok()?;
    Some(Entry {
        name,
        is: what_it_is(found)?,
        to_git,
    })
}

fn what_it_is(found: &DirEntry) -> Option<EntryIs> {
    let kind = found.file_type().ok()?;
    if kind.is_symlink() {
        let leads_to = std::fs::read_link(found.path()).ok()?;
        let leads_to = leads_to.to_string_lossy().into_owned();
        Some(EntryIs::Link { leads_to })
    } else if kind.is_dir() {
        Some(EntryIs::Folder)
    } else {
        kind.is_file().then_some(EntryIs::File)
    }
}

/// The path of `found` from `root`, with `/` between its parts, or `None` when that is no
/// [`FilePath`]: a name that is not UTF-8, or one with a `\` or a `:` in it.
fn file_path_under(root: &Path, found: &Path) -> Option<FilePath> {
    let under = found.strip_prefix(root).ok()?;
    let parts = under.components().map(|part| part.as_os_str().to_str());
    let parts: Option<Vec<&str>> = parts.collect();
    FilePath::new(&parts?.join("/")).ok()
}

/// The spelling of `own`, the own path of what is there, with the parts `left` put back on the
/// end as typed. With `own` the path `root/src`, and `["deep", "new.rs"]` left, it is
/// `src/deep/new.rs`.
fn spelling_under(root: &Path, own: PathBuf, left: &[&str]) -> Spelling {
    let whole = left.iter().fold(own, |path, part| path.join(part));
    match whole.strip_prefix(root) {
        Ok(under) => Spelling::Under(with_slashes(under)),
        Err(_) => Spelling::Outside,
    }
}

/// The own path of the longest front of `parts` that is there, with the parts left after it.
/// The root, the empty front, is always there.
///
/// For `src/deep/new.rs` in a root whose `src` is a folder with no `deep` in it, that is
/// `root/src`, with `["deep", "new.rs"]` left. With all three there it is `root/src/deep/new.rs`,
/// with nothing left.
fn longest_front_that_is_there<'a>(
    root: &Path,
    parts: &'a [&'a str],
) -> Result<(PathBuf, &'a [&'a str]), String> {
    let Some((_, folders)) = parts.split_last() else {
        return Ok((root.to_path_buf(), parts));
    };
    match std::fs::canonicalize(root.join(parts.join("/"))) {
        Ok(own) => Ok((own, &[])),
        Err(error) if is_nothing_there(&error) => {
            let (own, left) = longest_front_that_is_there(root, folders)?;
            Ok((own, &parts[parts.len() - left.len() - 1..]))
        }
        Err(error) => Err(error.to_string()),
    }
}

/// Whether a failed `canonicalize` means nothing is at the path: it is not there, or a part
/// before the last is a file and so has nothing beneath it.
fn is_nothing_there(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// The stamp of the file that `found` describes.
///
/// The time is that of the last change to the file or to what the system keeps of it (`ctime`), which
/// no program can set. The time of the last write can be put back, as `touch -r` does, and would then
/// hide another text of the same length. The identity is the file's number on its disk.
#[cfg(unix)]
fn stamp_of(found: &Metadata) -> Result<DiskStamp, String> {
    use std::os::unix::fs::MetadataExt;

    let nanos = i128::from(found.ctime()) * 1_000_000_000 + i128::from(found.ctime_nsec());
    Ok(DiskStamp {
        length: found.len(),
        changed_at_nanos: u128::try_from(nanos).map_err(|error| error.to_string())?,
        identity: found.ino(),
    })
}

/// The stamp of the file that `found` describes.
///
/// On Windows the standard library gives no number of a file, so the identity is the time the file was
/// made, and the time of the change is that of the last write. A program that puts another text of the
/// same length in the file and then sets the time of the write back is not seen by a key.
#[cfg(not(unix))]
fn stamp_of(found: &Metadata) -> Result<DiskStamp, String> {
    let made_at = nanos_since_1970(found.created())?;
    Ok(DiskStamp {
        length: found.len(),
        changed_at_nanos: nanos_since_1970(found.modified())?,
        identity: u64::try_from(made_at).map_err(|error| error.to_string())?,
    })
}

/// A time that the disk gave, in nanoseconds since the start of 1970. An `Err` says why there is none.
#[cfg(not(unix))]
fn nanos_since_1970(time: std::io::Result<std::time::SystemTime>) -> Result<u128, String> {
    let time = time.map_err(|error| error.to_string())?;
    let since = time.duration_since(std::time::UNIX_EPOCH);
    since
        .map(|since| since.as_nanos())
        .map_err(|error| error.to_string())
}

/// The permissions of the file at `target`, to give the new file the same (a script stays
/// runnable), or `None` when there is no file there yet. A link at `target` is refused.
fn permissions_of(target: &Path) -> Result<Option<Permissions>, String> {
    match std::fs::symlink_metadata(target) {
        Ok(found) if found.file_type().is_symlink() => Err(format!(
            "{} is a link now; it is not written through",
            target.display()
        )),
        Ok(found) => Ok(Some(found.permissions())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Makes the folders `target` lies in, those that are missing: `src/deep` and `src/deep/er` for
/// `src/deep/er/new.rs` when only `src` is there.
fn make_the_folders_of(target: &Path) -> std::io::Result<()> {
    target.parent().map_or(Ok(()), std::fs::create_dir_all)
}

/// Whether the making of folders failed because something that is not a folder is in the way: a
/// file or a link that leads nowhere where a folder should be, or a file above it.
fn is_something_else_there(error: &std::io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::AlreadyExists | ErrorKind::NotADirectory
    )
}

/// Gives the file at `temporary`, which holds `bytes`, the name `target` too, unless something
/// has that name. A hard link does both in one step: `src/new.rs` is either the whole new file or
/// what was there before, never half of one.
///
/// When the disk refuses the link (see [`SecondName::Refused`], as a disk without hard links does)
/// the file is made in its place instead. If it cannot be made there either, that second error is
/// the one told.
fn put_in_a_free_place(
    temporary: &Path,
    target: &Path,
    bytes: &[u8],
) -> std::io::Result<WrittenNew> {
    match link_to_a_free_name(temporary, target) {
        SecondName::Given => Ok(WrittenNew::Written),
        SecondName::Taken => Ok(WrittenNew::PathTaken),
        SecondName::Refused(_) => write_in_a_free_place(target, bytes),
    }
}

/// How giving a file a second name ended.
enum SecondName {
    /// The file has both names.
    Given,
    /// Something has the new name, and was left as it was. A link that leads nowhere counts.
    Taken,
    /// The disk did not make the link, with its error. Some disks have no hard links (a USB stick
    /// in FAT, some network disks), and any failure but a taken name is read as that: the caller
    /// goes on without a link, and a disk that refuses for another reason refuses that too.
    Refused(std::io::Error),
}

/// Gives the file at `named` the name `free` too, by a hard link, which fails when anything has
/// that name: no other program can put a file there between a look and the link.
fn link_to_a_free_name(named: &Path, free: &Path) -> SecondName {
    match std::fs::hard_link(named, free) {
        Ok(()) => SecondName::Given,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => SecondName::Taken,
        Err(error) => SecondName::Refused(error),
    }
}

/// Makes the file at `target`, unless something is there, and writes `bytes` to it. A write that
/// fails, as on a full disk, takes the file away again; a crash can leave half of it.
fn write_in_a_free_place(target: &Path, bytes: &[u8]) -> std::io::Result<WrittenNew> {
    let made = match File::create_new(target) {
        Ok(made) => made,
        Err(error) if error.kind() == ErrorKind::AlreadyExists => return Ok(WrittenNew::PathTaken),
        Err(error) => return Err(error),
    };
    let written = write_and_sync(made, bytes);
    if written.is_err() {
        // Best effort: the write's own error is the one to tell.
        let _ = std::fs::remove_file(target);
    }
    written.map(|()| WrittenNew::Written)
}

/// Gives the file at `source` the name `target`, unless something has that name. A rename alone
/// would replace what is there, so the file gets its new name by a hard link, which never does, and
/// then loses its old one. A crash between the two leaves the file whole under both names.
///
/// A file that another program puts in place of `source` between the link and the removal is
/// removed as the old name: that moment is left open.
///
/// When the name is taken by the file itself, as `src/README.md` is by `src/readme.md` on a disk
/// that ignores case, there is nothing to replace, and the rename is made alone. A disk without
/// hard links, or any disk that refuses the link for a reason other than the name being taken,
/// takes the weaker way of `rename_over_an_empty_file`; a `source` that is gone does not, as there
/// is nothing to rename and the empty file would be left behind.
fn rename_to_a_free_place(source: &Path, target: &Path) -> std::io::Result<Renamed> {
    match link_to_a_free_name(source, target) {
        SecondName::Given => remove_the_old_name(source, target),
        SecondName::Taken => rename_in_another_case(source, target),
        SecondName::Refused(error) if error.kind() == ErrorKind::NotFound => Err(error),
        SecondName::Refused(_) => rename_over_an_empty_file(source, target),
    }
}

/// Takes the name `source` from the file that is at `target` too. If it is gone already, another
/// program took it, and the file is where it should be. If it cannot be removed, as when its
/// folder may not be written, the new name is taken away again, so that nothing has changed. A
/// file that another program puts at `target` between the look before that and the taking away
/// is lost.
fn remove_the_old_name(source: &Path, target: &Path) -> std::io::Result<Renamed> {
    let removed = remove_if_there(source);
    if removed.is_err() && holds_the_same(source, target) {
        // Best effort: the removal's own error is the one to tell.
        let _ = std::fs::remove_file(target);
    }
    removed.map(|()| Renamed::Renamed)
}

/// Whether the file at `source` is still there, with the bytes that are at `target`, so that
/// taking `target` away loses nothing. When it cannot be told, the answer is no.
fn holds_the_same(source: &Path, target: &Path) -> bool {
    let is_a_file = std::fs::symlink_metadata(source).is_ok_and(|found| found.is_file());
    let same_bytes = || Ok::<_, std::io::Error>(std::fs::read(source)? == std::fs::read(target)?);
    is_a_file && same_bytes().unwrap_or(false)
}

/// The rename for a disk that refused the link (a disk without hard links is one): takes the name
/// `target` with an empty file, which fails when anything has it, and renames `source` over that. A crash between the
/// two leaves the empty file, and `source` whole.
///
/// It is weaker than a link: a file that another program puts at `target` between the two steps is
/// replaced, or removed if it lands just as a failed rename is undone.
fn rename_over_an_empty_file(source: &Path, target: &Path) -> std::io::Result<Renamed> {
    match File::create_new(target) {
        // Closed before the rename: Windows may refuse to replace a file that is open.
        Ok(empty) => drop(empty),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return rename_in_another_case(source, target);
        }
        Err(error) => return Err(error),
    }
    let renamed = std::fs::rename(source, target);
    if renamed.is_err() && is_still_only_a_held_name(source, target) {
        // Best effort: the rename's own error is the one to tell.
        let _ = std::fs::remove_file(target);
    }
    renamed.map(|()| Renamed::Renamed)
}

/// Whether `target` is still the empty file that holds the name, with the file itself still at
/// `source`. If `source` is gone, another program may have moved it to `target`; if `target` has
/// bytes, it is somebody's file. When it cannot be told, the answer is no, as an empty file left
/// behind is only litter.
fn is_still_only_a_held_name(source: &Path, target: &Path) -> bool {
    std::fs::symlink_metadata(source).is_ok()
        && std::fs::symlink_metadata(target).is_ok_and(|found| found.is_file() && found.len() == 0)
}

/// Renames `source` to `target`, a name that is taken, when it is the file itself that has it.
fn rename_in_another_case(source: &Path, target: &Path) -> std::io::Result<Renamed> {
    if !is_the_file_itself(source, target)? {
        return Ok(Renamed::PathTaken);
    }
    std::fs::rename(source, target).map(|()| Renamed::Renamed)
}

/// Whether `target`, where something is, is `source` under another spelling. A link that leads to
/// `source` is a thing of its own, and so is a hard link, whose own path is another.
fn is_the_file_itself(source: &Path, target: &Path) -> std::io::Result<bool> {
    if std::fs::symlink_metadata(target)?.is_symlink() {
        return Ok(false);
    }
    Ok(std::fs::canonicalize(source)? == std::fs::canonicalize(target)?)
}

/// Writes `bytes` to `file`, waits until the disk holds them, and closes it.
fn write_and_sync(mut file: File, bytes: &[u8]) -> std::io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

/// Writes `bytes` to a new file at `temporary`, with `permissions` when given, and waits until
/// the disk holds them: a rename of a file not yet on the disk can leave an empty file after a
/// power cut.
///
/// A file a crash left at `temporary` is taken away, not written to: `write_new` may have given
/// it the name of a real file already, and writing to one name changes what the other holds.
fn write_synced(
    temporary: &Path,
    bytes: &[u8],
    permissions: Option<Permissions>,
) -> std::io::Result<()> {
    remove_if_there(temporary)?;
    let mut written = File::create_new(temporary)?;
    written.write_all(bytes)?;
    if let Some(permissions) = permissions {
        written.set_permissions(permissions)?;
    }
    written.sync_all()
}

fn remove_if_there(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

/// The path of the file written first, next to `target`, then renamed over it or linked to it:
/// `src/a.rs` is written as `src/.a.rs.sorcerer-ide.tmp`. The same folder keeps both on one disk,
/// where the file takes its place in one step.
fn temporary_beside(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    target.with_file_name(format!(".{name}.sorcerer-ide.tmp"))
}

/// The parts of a path from the root, with `/` between them: `src/a.rs` on every system.
fn with_slashes(under: &Path) -> String {
    let parts: Vec<String> = under
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}
