//! The `files_asked` query of the workspace feature: the files that a request with several parts
//! names, each as it is now, for the commands that do all of a request or none of it.

use crate::workspace::internals::domain::author::Event;
use crate::workspace::internals::domain::file_path::FilePath;
use crate::workspace::internals::domain::open_file::OpenFile;
use crate::workspace::internals::domain::open_files::OpenFiles;
use crate::workspace::internals::domain::refusal::Refusal;
use crate::workspace::main::Workspace;
use crate::workspace::queries::file_now::look_at_the_disk_for_a_key;

/// The parts of a request that are about one file, in the order they were sent.
pub(in crate::workspace) struct AskedOfAFile<'a, T> {
    pub path: &'a FilePath,
    pub parts: Vec<&'a T>,
}

/// A file as it is now, and what is asked of it.
pub(in crate::workspace) struct FileAsked<'a, T> {
    pub file: OpenFile,
    pub asked: AskedOfAFile<'a, T>,
}

/// What the looks at all the files found, and what they took in.
pub(in crate::workspace) struct AllLooked<'a, T> {
    /// Every file as it is now, or why the first that cannot be had cannot.
    pub now: Result<Vec<FileAsked<'a, T>>, Refusal>,
    /// The open files with what the looks took in, which a command keeps even when it then refuses.
    pub open: OpenFiles,
    /// What was taken in from the disk, in order: the changes of files, and the files found gone.
    pub taken_in: Vec<Event>,
}

/// The `files_asked` query: the files that the `parts` of a request name, each once and as it is now,
/// in the order they are first named. `file_of` gives the file that a part is about.
///
/// It looks at the files one after the other, up to the first that cannot be had, and reads none that is
/// as the last look left it (see `look_at_the_disk_for_a_key`): the two commands that use it are a typed
/// key and an undo.
///
/// For typed edits of `src/a.rs`, `src/b.rs` and `src/a.rs` again, it gives `src/a.rs` with
/// its two edits, and then `src/b.rs` with one.
pub(in crate::workspace) fn files_asked<'a, T>(
    workspace: &Workspace,
    open: &OpenFiles,
    parts: &'a [T],
    file_of: impl Fn(&'a T) -> &'a FilePath,
) -> AllLooked<'a, T> {
    let mut open = open.clone();
    let mut taken_in = Vec::new();
    let now = parts_of_each_file(parts, file_of)
        .into_iter()
        .map(|asked| {
            let looked = look_at_the_disk_for_a_key(workspace, &open, asked.path);
            taken_in.extend(looked.events_taken_in());
            open = looked.open;
            looked.now.map(|now| FileAsked {
                file: now.file,
                asked,
            })
        })
        .collect();
    AllLooked {
        now,
        open,
        taken_in,
    }
}

/// The parts by file, in the order the files are first named.
fn parts_of_each_file<'a, T>(
    parts: &'a [T],
    file_of: impl Fn(&'a T) -> &'a FilePath,
) -> Vec<AskedOfAFile<'a, T>> {
    let mut each: Vec<AskedOfAFile<'a, T>> = Vec::new();
    for part in parts {
        let path = file_of(part);
        match each.iter_mut().find(|of_a_file| of_a_file.path == path) {
            Some(of_a_file) => of_a_file.parts.push(part),
            None => each.push(AskedOfAFile {
                path,
                parts: vec![part],
            }),
        }
    }
    each
}
