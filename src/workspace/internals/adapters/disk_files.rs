//! The disk files adapter: the files port of the workspace feature, as the running core uses it.

use std::fs::{File, Permissions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::workspace::internals::domain::file_path::{FilePath, Spelling};
use crate::workspace::internals::ports::files::Files;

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
    /// usual macOS disk that gives each name as it was made, so `src/A.rs` is spelt `src/a.rs`.
    ///
    /// A file with nothing at it is spelt by the folders that are there: with `linked` a link to
    /// `src`, `linked/new.rs` is spelt `src/new.rs`. A link that leads nowhere has nothing
    /// at it, so `broken` and `broken/new.rs` are spelt as typed.
    fn spelling(&self, file: &FilePath) -> Result<Spelling, String> {
        let root = std::fs::canonicalize(&self.root).map_err(|error| error.to_string())?;
        let parts: Vec<&str> = file.as_str().split('/').collect();
        let own = own_path_of_what_is_there(&root, &parts)?;
        Ok(match own.strip_prefix(&root) {
            Ok(under) => Spelling::Under(with_slashes(under)),
            Err(_) => Spelling::Outside,
        })
    }

    fn read(&self, file: &FilePath) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(self.root.join(file.as_str())) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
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
}

/// The system's own path of the parts of a path under `root`, where some of the last parts may
/// have nothing at them: the longest front that is there is made its own path (`canonicalize`),
/// and the parts left are put back on the end as typed. With `linked` a link to `src`, and
/// `src` holding no `deep`, the parts `["linked", "deep", "new.rs"]` give
/// `root/src/deep/new.rs`.
///
/// A front that is there but is not a folder, with parts left to go beneath it, is an `Err`:
/// nothing can be made inside a file.
fn own_path_of_what_is_there(root: &Path, parts: &[&str]) -> Result<PathBuf, String> {
    let (own, left) = longest_front_that_is_there(root, parts)?;
    if !left.is_empty() && !own.is_dir() {
        let front = &parts[..parts.len() - left.len()];
        return Err(format!("{} is not a folder", front.join("/")));
    }
    Ok(left.iter().fold(own, |path, part| path.join(part)))
}

/// The own path of the longest front of `parts` that is there, with the parts left after it.
/// The root, the empty front, is always there.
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

/// Writes `bytes` to a new file at `temporary`, with `permissions` when given, and waits until
/// the disk holds them: a rename of a file not yet on the disk can leave an empty file after a
/// power cut.
fn write_synced(
    temporary: &Path,
    bytes: &[u8],
    permissions: Option<Permissions>,
) -> std::io::Result<()> {
    let mut written = File::create(temporary)?;
    written.write_all(bytes)?;
    if let Some(permissions) = permissions {
        written.set_permissions(permissions)?;
    }
    written.sync_all()
}

/// The path of the file written first, next to `target`, then renamed over it: `src/a.rs` is
/// written as `src/.a.rs.sorcerer-ide.tmp`. The same folder keeps the rename on one disk, where
/// it replaces the file in one step.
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
