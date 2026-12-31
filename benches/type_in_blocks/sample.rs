//! The files that are typed in, and where.

use std::path::{Path, PathBuf};

use tempfile::TempDir;

use sorcerer_ide::workspace::FilePath;

use crate::rust_file;

#[path = "../../tests/support/git_folder.rs"]
mod git_folder;

use git_folder::begin_a_repository;

/// Version A of `fixed_clock.rs`, 1,046 bytes: a short file.
const VERSION_A: &str = include_str!("../../tests/fixtures/fixed_clock_a.rs.txt");

/// The end of its line 36, after `self.time`.
const END_OF_LINE_36: usize = 1037;

/// A file that is typed in, always at one place, so that each key goes after the one before it.
pub struct Sample {
    pub name: &'static str,
    pub text: String,
    /// The byte where the first key goes: the end of a line, where any number of letters leave a
    /// text that parses.
    pub at: usize,
}

impl Sample {
    pub fn short() -> Sample {
        Sample {
            name: "fixed_clock.rs",
            text: VERSION_A.to_string(),
            at: END_OF_LINE_36,
        }
    }

    /// The file of `src/` with the most lines, as it is in this repository now.
    pub fn longest_of_src() -> Sample {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let texts = rust_files_under(&src).into_iter().map(|path| {
            std::fs::read_to_string(path).expect("a file of src/ is readable UTF-8 text")
        });
        let longest = texts.max_by_key(|text| text.lines().count());
        Sample::typed_in_the_middle("longest of src/", longest.expect("src/ has a file"))
    }

    /// The kernel benchmark's file: 5,000 lines, or the one that `SORCERER_BENCH_FILE` names.
    pub fn of_5_000_lines() -> Sample {
        Sample::typed_in_the_middle("5,000 lines", rust_file::source())
    }

    fn typed_in_the_middle(name: &'static str, text: String) -> Sample {
        let at = end_of_a_line_open_to_letters(&text);
        Sample { name, text, at }
    }

    /// The file's name, size, lines and where it is typed in.
    pub fn description(&self) -> String {
        format!(
            "{}: {} bytes, {} lines, typed in at the end of line {}",
            self.name,
            self.text.len(),
            self.text.lines().count(),
            self.line(),
        )
    }

    /// Ten of the `functions` in its text, spread over them all, the one that has the place typed in among
    /// them. That place is in the function, or in the comment above it.
    pub fn ten_of<T>(&self, functions: Vec<T>, lines_of: impl Fn(&T) -> (usize, usize)) -> Vec<T> {
        let line = self.line();
        let typed_in = functions.iter().position(|one| lines_of(one).1 >= line);
        let typed_in = typed_in.expect("a function is at the place or below it");
        let apart = functions.len() / 10;
        let spread = functions.into_iter().skip(typed_in % apart).step_by(apart);
        spread.take(10).collect()
    }

    /// How many bytes after the start of the first of `lines` it is typed in, if that is on one of them.
    pub fn place_in(&self, lines: (usize, usize)) -> Option<usize> {
        let lines_above = self.text.split_inclusive('\n').take(lines.0 - 1);
        let start: usize = lines_above.map(str::len).sum();
        let is_inside = lines.0 <= self.line() && self.line() <= lines.1;
        is_inside.then(|| self.at - start)
    }

    /// The line that is typed in, from 1.
    fn line(&self) -> usize {
        self.text[..self.at].matches('\n').count() + 1
    }

    /// The path of the file in the repository made for it.
    pub fn path() -> FilePath {
        FilePath::new("typed.rs").expect("a plain name is a path")
    }

    /// A repository in a temporary folder that holds this file only.
    pub fn repository(&self) -> TempDir {
        let folder = TempDir::new().expect("a temporary folder");
        begin_a_repository(folder.path());
        let file = folder.path().join(Sample::path().as_str());
        std::fs::write(file, &self.text).expect("the file is written");
        folder
    }
}

fn rust_files_under(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).expect("a readable folder");
    let paths = entries.map(|entry| entry.expect("a readable entry").path());
    paths
        .flat_map(|path| match path.is_dir() {
            true => rust_files_under(&path),
            false => vec![path],
        })
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect()
}

/// The end of the first line, from the middle of `text` on, that is a comment or one word.
fn end_of_a_line_open_to_letters(text: &str) -> usize {
    let is_open = |line: &str| {
        let line = line.trim();
        let is_a_word = !line.is_empty() && line.chars().all(char::is_alphanumeric);
        line.starts_with("//") || is_a_word
    };
    let half = text.lines().count() / 2;
    let mut end = 0;
    for (number, line) in text.split_inclusive('\n').enumerate() {
        if number >= half && is_open(line) {
            return end + line.trim_end().len();
        }
        end += line.len();
    }
    panic!("no line of the second half is a comment or one word")
}
