//! What is in the record on the disk after what a person, agents and other programs do. The files are in memory and the
//! record is a real one, in a temporary folder, read by Leyline itself.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use sorcerer_ide::history::IsKept;
use sorcerer_ide::history::commands::note_the_held_files::note_the_held_files;
use sorcerer_ide::history::commands::record_the_next::{Recorded, record_the_next};
use sorcerer_ide::history::queries::is_it_kept::is_it_kept;
use sorcerer_ide::workspace::commands::hold_file::hold_file;
use support::history_core::{HistoryCore, PERSON, file};
use support::kept_record::{KeptRecord, id_of};
use tempfile::TempDir;

const A: &str = "src/a.txt";
const B: &str = "src/b.txt";

/// The folder of the histories and that of a repository, beside each other.
struct Folders {
    dir: TempDir,
}

impl Folders {
    fn new() -> Folders {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join("repository")).unwrap();
        Folders { dir }
    }

    fn histories(&self) -> PathBuf {
        self.dir.path().join("histories")
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("repository")
    }

    /// A core that begins with these files on the disk.
    fn core_with(&self, files: &[(&str, &str)]) -> HistoryCore {
        HistoryCore::over_a_record(files, &self.histories(), &self.root())
    }

    fn record(&self) -> KeptRecord {
        KeptRecord::of(&self.histories(), &self.root())
    }

    /// The one file with the record in it.
    fn file_of_the_record(&self) -> PathBuf {
        let id = id_of(&self.histories(), &self.root()).unwrap();
        self.histories().join(id.to_hex()).join("record.db")
    }
}

/// The person writes `text` in the file and saves it, and it is recorded.
fn saved(core: &HistoryCore, path: &str, text: &str) {
    core.writes(PERSON, path, text);
    core.saves(path);
    core.has_the_line_kept();
}

#[test]
fn what_was_kept_is_given_back_byte_for_byte() {
    let texts = [
        (
            "src/a.rs",
            "\u{feff}fn a() {}\r\n\r\nfn b() {\n\tü\n}\n\n\n",
        ),
        ("src/b.rs", "fn broken( {"),
        ("a.txt", "no line end"),
        ("empty.md", ""),
    ];
    let folders = Folders::new();
    let core = folders.core_with(&texts.map(|(path, _)| (path, "before")));

    for (path, text) in texts {
        saved(&core, path, text);
    }

    for (path, text) in texts {
        assert_eq!(folders.record().newest(path), text.as_bytes(), "{path}");
    }
}

#[test]
fn a_rename_keeps_the_versions() {
    let folders = Folders::new();
    let core = folders.core_with(&[(A, "one")]);
    saved(&core, A, "two");

    core.renames(core.agent(), A, B);
    saved(&core, B, "three");

    let expected = [
        r#"src/a.txt: nobody first seen "one""#,
        r#"src/a.txt: Ann saved "two""#,
        r#"src/b.txt: claude-code for Ann changed "two""#,
        r#"src/b.txt: Ann saved "three""#,
    ];
    assert_eq!(folders.record().versions(B), expected);
}

/// The history of the editor cannot know of it, and says of the new file that none was there before. The record has the old
/// text yet, and says itself that it went, and that nobody knows by whom.
#[test]
fn a_file_deleted_while_nobody_held_it_went_by_nobody() {
    let folders = Folders::new();
    let first = folders.core_with(&[(A, "one")]);
    saved(&first, A, "two");
    drop(first);

    let next = folders.core_with(&[]);
    next.makes(next.agent(), A, "of the agent");
    next.has_the_line_kept();

    let expected = [
        r#"src/a.txt: nobody first seen "one""#,
        r#"src/a.txt: Ann saved "two""#,
        "src/a.txt: nobody on the disk none",
        r#"src/a.txt: claude-code for Ann changed "of the agent""#,
    ];
    assert_eq!(folders.record().versions(A), expected);
}

/// The one text that was never saved is nowhere. The old one stays the newest of the file, though the file is gone: nobody
/// told of that, and the record finds it only with the next change of the file.
#[test]
fn a_file_deleted_while_nobody_held_it_and_made_and_dropped_there_is_in_the_record_as_it_was() {
    let folders = Folders::new();
    let first = folders.core_with(&[(A, "one")]);
    saved(&first, A, "two");
    drop(first);

    let next = folders.core_with(&[]);
    next.makes(PERSON, A, "never saved");
    next.discards(A);
    next.has_the_line_kept();

    assert_eq!(folders.record().versions(A).len(), 2);
    assert_eq!(folders.record().newest(A), b"two");
    assert!(!is_in_a_file_of(&folders.histories(), "never saved"));
}

/// Another program wrote the file while no core ran. The next one finds that when it notes what it holds, and what the
/// person then writes is theirs alone.
#[test]
fn what_was_written_while_no_core_ran_is_nobodys() {
    let folders = Folders::new();
    let first = folders.core_with(&[(A, "one")]);
    saved(&first, A, "two");
    drop(first);

    let next = folders.core_with(&[(A, "from elsewhere")]);
    hold_file(&next.workspace, &file(A)).unwrap();
    note_the_held_files(&next.history);
    saved(&next, A, "three");

    let expected = [
        r#"src/a.txt: nobody first seen "one""#,
        r#"src/a.txt: Ann saved "two""#,
        r#"src/a.txt: nobody on the disk "from elsewhere""#,
        r#"src/a.txt: Ann saved "three""#,
    ];
    assert_eq!(folders.record().versions(A), expected);
}

/// The agent's secret was never in a file that is kept, so it is nowhere in the record. What the file has under its new
/// name is there, by nobody.
#[test]
fn a_file_that_was_ignored_is_in_the_record_from_its_rename_on_and_by_nobody() {
    let folders = Folders::new();
    let core = folders.core_with(&[]);
    core.disk.ignore(".env");
    let agent = core.agent();
    core.makes(agent, ".env", "the first secret");
    core.writes(agent, ".env", "nothing secret");
    core.has_the_line_kept();
    assert_eq!(id_of(&folders.histories(), &folders.root()), None);

    core.renames(agent, ".env", A);
    core.has_the_line_kept();

    let expected = [r#"src/a.txt: nobody first seen "nothing secret""#];
    assert_eq!(folders.record().versions(A), expected);
    assert!(folders.record().versions(".env").is_empty());
    assert!(is_in_a_file_of(&folders.histories(), "nothing secret"));
    assert!(!is_in_a_file_of(&folders.histories(), "the first secret"));
}

#[test]
fn a_file_that_becomes_ignored_is_gone_from_then_on() {
    let folders = Folders::new();
    let core = folders.core_with(&[(A, "one")]);
    core.disk.ignore(".env");
    saved(&core, A, "two");

    core.renames(PERSON, A, ".env");
    saved(&core, ".env", "a secret");

    let expected = [
        r#"src/a.txt: nobody first seen "one""#,
        r#"src/a.txt: Ann saved "two""#,
        "src/a.txt: Ann saved none",
    ];
    assert_eq!(folders.record().versions(A), expected);
    assert!(folders.record().versions(".env").is_empty());
    assert!(!is_in_a_file_of(&folders.histories(), "a secret"));
}

#[test]
fn two_working_trees_share_one_record() {
    let folders = Folders::new();
    let tree = with_a_second_working_tree(&folders);
    let main = folders.core_with(&[(A, "one")]);
    let other = HistoryCore::over_a_record(&[(A, "one")], &folders.histories(), &tree);

    saved(&main, A, "in the first");
    saved(&other, A, "in the second");
    saved(&main, A, "in the first again");

    let histories = folders.histories();
    assert_eq!(id_of(&histories, &folders.root()), id_of(&histories, &tree));
    let of_the_other = KeptRecord::of(&histories, &tree);
    assert_eq!(of_the_other.newest(A), b"in the second");
    assert_eq!(folders.record().newest(A), b"in the first again");
}

/// The format is a number in the first bytes of the file, which SQLite leaves to whoever makes it.
#[test]
fn a_record_of_a_newer_format_is_left_alone_and_the_core_works_on() {
    const FORMAT: std::ops::Range<usize> = 60..64;
    let folders = Folders::new();
    let first = folders.core_with(&[(A, "one")]);
    saved(&first, A, "two");
    drop(first);
    let record = folders.file_of_the_record();
    let mut newer = fs::read(&record).unwrap();
    newer[FORMAT].copy_from_slice(&999_u32.to_be_bytes());
    fs::write(&record, &newer).unwrap();

    let next = folders.core_with(&[(A, "two")]);
    next.writes(PERSON, A, "three");
    next.saves(A);

    assert!(matches!(
        record_the_next(&next.history),
        Recorded::GivenUp { .. }
    ));
    let IsKept::NotKept { why } = is_it_kept(&next.history) else {
        panic!("it is kept");
    };
    assert!(
        why.starts_with("a newer version of the editor wrote it. It has the format 999, "),
        "{why}"
    );
    assert!(why.ends_with("record.db"), "{why}");
    assert_eq!(next.disk.read(A).unwrap(), "three");
    assert!(fs::read(&record).unwrap() == newer);
}

/// A window cuts off the end of a long reason, so the path is there.
#[test]
fn a_record_that_is_broken_says_that_first_and_where_it_is_last() {
    let folders = Folders::new();
    let first = folders.core_with(&[(A, "one")]);
    saved(&first, A, "two");
    drop(first);
    let record = folders.file_of_the_record();
    fs::write(&record, "this is no record").unwrap();

    let next = folders.core_with(&[(A, "two")]);
    next.writes(PERSON, A, "three");
    next.saves(A);
    record_the_next(&next.history);

    let IsKept::NotKept { why } = is_it_kept(&next.history) else {
        panic!("it is kept");
    };
    assert!(
        why.starts_with("it is broken or is no history. It was not touched: "),
        "{why}"
    );
    assert!(why.ends_with("record.db"), "{why}");
}

/// The system would let the core write on in a file that nobody can find any more. Windows lets nobody delete a file that
/// is open, so there this cannot come up.
#[cfg(unix)]
#[test]
fn a_record_that_is_deleted_while_the_core_runs_begins_anew() {
    let folders = Folders::new();
    let core = folders.core_with(&[(A, "one")]);
    saved(&core, A, "two");
    fs::remove_dir_all(folders.file_of_the_record().parent().unwrap()).unwrap();

    saved(&core, A, "three");

    let expected = [
        r#"src/a.txt: nobody first seen "two""#,
        r#"src/a.txt: Ann saved "three""#,
    ];
    assert_eq!(folders.record().versions(A), expected);
}

/// Without rights to write there each try fails, and the change is kept once they are given.
#[cfg(unix)]
#[test]
fn a_change_waits_while_the_folder_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;

    let folders = Folders::new();
    let histories = folders.histories();
    fs::create_dir(&histories).unwrap();
    fs::set_permissions(&histories, fs::Permissions::from_mode(0o500)).unwrap();
    let core = folders.core_with(&[(A, "one")]);
    core.writes(PERSON, A, "two");
    core.saves(A);
    assert!(matches!(record_the_next(&core.history), Recorded::Waits(_)));

    fs::set_permissions(&histories, fs::Permissions::from_mode(0o700)).unwrap();
    core.has_the_line_kept();

    let versions = folders.record().versions(A);
    assert_eq!(versions.last().unwrap(), r#"src/a.txt: Ann saved "two""#);
}

/// Makes a Git repository of the first folder, and beside it a second working tree of it, as `git worktree add` does.
fn with_a_second_working_tree(folders: &Folders) -> PathBuf {
    let git = folders.root().join(".git");
    let tree = folders.dir.path().join("tree");
    let of_the_tree = git.join("worktrees/tree");
    for folder in [&git.join("objects"), &git.join("refs"), &of_the_tree, &tree] {
        fs::create_dir_all(folder).unwrap();
    }
    let write = |file: PathBuf, text: &str| fs::write(file, text).unwrap();
    write(git.join("HEAD"), "ref: refs/heads/main\n");
    write(
        git.join("config"),
        "[core]\n\trepositoryformatversion = 0\n\tbare = false\n",
    );
    write(of_the_tree.join("HEAD"), "ref: refs/heads/tree\n");
    write(of_the_tree.join("commondir"), "../..\n");
    let names_the_tree = format!("{}\n", tree.join(".git").display());
    write(of_the_tree.join("gitdir"), &names_the_tree);
    let leads_to_git = format!("gitdir: {}\n", of_the_tree.display());
    write(tree.join(".git"), &leads_to_git);
    tree
}

/// Whether any file below `folder` has these very bytes in it.
fn is_in_a_file_of(folder: &Path, text: &str) -> bool {
    let mut entries = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    entries.any(|path| match path.is_dir() {
        true => is_in_a_file_of(&path, text),
        false => {
            let bytes = fs::read(&path).unwrap();
            bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        }
    })
}
