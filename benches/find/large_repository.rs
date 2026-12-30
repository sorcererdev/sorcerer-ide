//! A repository of many files, the same on every run.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::sample::Sample;

/// How many definitions each file has: a type, its `impl` with ten functions, and eight functions beside it.
pub const DEFINITIONS_IN_A_FILE: usize = 20;

const FILES: usize = 10_000;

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

/// A repository of `files` files, and beside them the short one that keys are typed in.
pub fn repository_of(files: usize) -> TempDir {
    let folder = Sample::short().repository();
    for number in 0..files {
        write_file(folder.path(), number, "");
    }
    folder
}

/// Writes file `number` with `more` at its end. Its folders come first where they are not there.
pub fn write_file(repository: &Path, number: usize, more: &str) {
    let path = repository.join(path_of(number));
    std::fs::create_dir_all(path.parent().expect("a file is in a folder")).expect("a folder");
    std::fs::write(path, text_of(number) + more).expect("the file is written");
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
