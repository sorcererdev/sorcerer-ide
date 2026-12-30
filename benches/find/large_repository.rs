//! A repository of many files, the same on every run.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::sample::Sample;

/// How many definitions each file has: a type, its `impl` with ten functions, and eight functions beside it.
pub const DEFINITIONS_IN_A_FILE: usize = 20;

/// How much text a long file has, all of its definitions and then comments.
pub const BYTES_OF_A_LONG_FILE: usize = 10_000;

/// Only the last file in path order has it, so a search for it goes through every other one.
pub const ONLY_IN_THE_LAST: &str = "the page is blank";

const FILES: usize = 10_000;

/// The files that a repository is made of.
#[derive(Clone, Copy)]
pub struct Files {
    pub count: usize,
    pub length: Length,
}

#[derive(Clone, Copy)]
pub enum Length {
    /// About 3,000 bytes.
    OfTheirDefinitions,
    TenThousandBytes,
}

/// What the names are put together from: `FixedClock`, `clock_reader`.
const WORDS: [&str; 32] = [
    "fixed", "clock", "reader", "writer", "open", "node", "tree", "text", "session", "agent",
    "review", "change", "block", "window", "frame", "color", "key", "layer", "mapping", "prompt",
    "socket", "message", "request", "answer", "store", "file", "folder", "path", "mark", "line",
    "cursor", "undo",
];

/// What a function does, such as `now` or `read`.
const DEEDS: [&str; 18] = [
    "now", "read", "write", "find", "add", "remove", "take", "give", "next", "last", "is_empty",
    "from", "with", "check", "tell", "watch", "settle", "keep",
];

/// 10,000, or what `SORCERER_BENCH_FILES` says.
pub fn files_asked_for() -> usize {
    let asked = std::env::var("SORCERER_BENCH_FILES").ok();
    asked.map_or(FILES, |files| files.parse().expect("a number of files"))
}

/// A repository of these files, and beside them the short one that keys are typed in.
pub fn repository_of(files: Files) -> TempDir {
    let folder = Sample::short().repository();
    for number in 0..files.count {
        write_file(folder.path(), files, number, "");
    }
    let last = (0..files.count).max_by_key(|number| path_of(*number));
    if let Some(last) = last {
        let more = format!("// {ONLY_IN_THE_LAST}\n");
        write_file(folder.path(), files, last, &more);
    }
    folder
}

/// Writes file `number` with `more` at its end. Its folders come first where they are not there.
pub fn write_file(repository: &Path, files: Files, number: usize, more: &str) {
    let path = repository.join(path_of(number));
    std::fs::create_dir_all(path.parent().expect("a file is in a folder")).expect("a folder");
    let text = text_of(number);
    let comments = match files.length {
        Length::OfTheirDefinitions => String::new(),
        Length::TenThousandBytes => comments_behind(text.len(), number),
    };
    std::fs::write(path, text + &comments + more).expect("the file is written");
}

/// `src/clock/reader/fixed_clock_37.rs`: 32 folders with 32 in each.
fn path_of(number: usize) -> PathBuf {
    let name = format!("{}_{}_{number}.rs", word(number / 7), word(number / 3));
    let folder = Path::new("src").join(word(number)).join(word(number / 32));
    folder.join(name)
}

fn text_of(number: usize) -> String {
    let name = capitalized(word(number / 5)) + &capitalized(word(number / 11));
    let mut text = format!("//! File {number}.\n\npub struct {name} {{\n    kept: usize,\n}}\n\n");
    write!(text, "impl {name} {{").expect("a text takes all");
    for method in 0..10 {
        text += &function(DEEDS[(number + method) % DEEDS.len()], "    ", "&self");
    }
    text += "}\n";
    for beside in 0..DEFINITIONS_IN_A_FILE - 12 {
        let deed = DEEDS[(number / 13 + beside) % DEEDS.len()];
        let name = format!(
            "{deed}_{}_{}",
            word(number + beside),
            word(number / 32 + beside)
        );
        text += &function(&name, "", "kept: usize");
    }
    text
}

/// Lines of ten words in a comment, no two lines the same, until a file has 10,000 bytes with the `bytes` before them.
fn comments_behind(bytes: usize, number: usize) -> String {
    let line = |line: usize| {
        let words = (0..10).map(|place| word((number + 1) * (line + 3) + place * (line + 7)));
        format!("// {}\n", words.collect::<Vec<_>>().join(" "))
    };
    let mut comments = String::new();
    let lines = (0..).map(line);
    comments.extend(lines.scan(bytes, |so_far, line| {
        *so_far += line.len();
        (*so_far <= BYTES_OF_A_LONG_FILE).then_some(line)
    }));
    comments
}

/// A function of five lines, with an empty one above it.
fn function(name: &str, indent: &str, takes: &str) -> String {
    format!(
        "\n{indent}/// Says how many `{name}` has.\n{indent}pub fn {name}({takes}) -> usize {{\n\
         {indent}    let counted = 1 + 2;\n{indent}    counted * 3\n{indent}}}\n"
    )
}

fn word(number: usize) -> &'static str {
    WORDS[number % WORDS.len()]
}

fn capitalized(word: &str) -> String {
    word[..1].to_uppercase() + &word[1..]
}
