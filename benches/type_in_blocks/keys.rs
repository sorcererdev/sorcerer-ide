//! The rows with a budget: one key, over the socket and in the workspace's command alone.

use std::ops::Range;
use std::time::Duration;

use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, LastChange, TextEdit, TimeOfTheVersion};

use crate::harness::{Result, measure};
use crate::running_core::RunningCore;
use crate::sample::Sample;
use crate::typing_window::TypingWindow;

/// Keys timed in each row, after the warm-up.
const KEYS: usize = 2_000;

/// The budgets of one file's rows, for the 99th percentile.
struct Budgets {
    type_in_blocks: Duration,
    edit_text: Duration,
    edit_text_in_memory: Duration,
    look: Duration,
}

// Three times the worst p99 of three runs on the reference machine, rounded up to two significant
// figures, as the kernel's are (docs/measurements/2026-12-26-typed-edit.md).
const SHORT: Budgets = Budgets {
    type_in_blocks: Duration::from_micros(330),
    edit_text: Duration::from_micros(200),
    edit_text_in_memory: Duration::from_micros(39),
    look: Duration::from_micros(260),
};
const LONGEST: Budgets = Budgets {
    type_in_blocks: Duration::from_micros(840),
    edit_text: Duration::from_micros(1_300),
    edit_text_in_memory: Duration::from_micros(380),
    look: Duration::from_micros(450),
};

pub fn measure_all() -> Vec<Result> {
    let files = [
        (Sample::short(), SHORT),
        (Sample::longest_of_src(), LONGEST),
    ];
    files
        .iter()
        .flat_map(|(sample, budgets)| {
            println!("{}", sample.description());
            rows_of(sample, budgets)
        })
        .collect()
}

fn rows_of(sample: &Sample, budgets: &Budgets) -> Vec<Result> {
    vec![
        type_in_blocks_over_the_socket(sample, budgets.type_in_blocks),
        edit_text_on_the_disk(sample, budgets.edit_text),
        edit_text_in_memory(sample, budgets.edit_text_in_memory),
        a_look_at_the_disk(sample, budgets.look),
    ]
}

/// Times one key from the request written to the reply read. The next key is sent at once, so the core
/// is still telling of the one before, and settling the file.
fn type_in_blocks_over_the_socket(sample: &Sample, budget: Duration) -> Result {
    let core = RunningCore::serving(sample.repository());
    let mut window = TypingWindow::onto(&core, sample);
    let name = format!("type_in_blocks, {}", sample.name);
    measure(&name, budget, KEYS, || (), |()| window.type_a_key())
}

/// Times `edit_text` alone, in a workspace on the disk.
fn edit_text_on_the_disk(sample: &Sample, budget: Duration) -> Result {
    let folder = sample.repository();
    let (workspace, _) = Workspace::real(folder.path().to_path_buf());
    let mut typist = Typist::opening(&workspace, sample);
    let name = format!("edit_text, {}", sample.name);
    measure(&name, budget, KEYS, || (), |()| typist.type_a_key())
}

/// The same with the files in memory: what is left of the row above is the work of the system on the
/// disk's files.
fn edit_text_in_memory(sample: &Sample, budget: Duration) -> Result {
    let (workspace, disk) = Workspace::in_memory();
    disk.write(Sample::path().as_str(), &sample.text);
    let mut typist = Typist::opening(&workspace, sample);
    let name = format!("edit_text, files in memory, {}", sample.name);
    measure(&name, budget, KEYS, || (), |()| typist.type_a_key())
}

/// Times the query `file_text` of an open file: the look at the disk that every key makes too (find
/// the file's own path, read it, hash what was read), and a copy of the text, which a key does not make.
fn a_look_at_the_disk(sample: &Sample, budget: Duration) -> Result {
    let folder = sample.repository();
    let (workspace, _) = Workspace::real(folder.path().to_path_buf());
    Typist::opening(&workspace, sample).type_a_key();
    let name = format!("a look at the disk, {}", sample.name);
    let look = |()| file_text(&workspace, &Sample::path());
    measure(&name, budget, KEYS, || (), look)
}

/// Someone who types one letter after another with `edit_text`, naming the version that the one before
/// gave.
pub struct Typist<'a> {
    workspace: &'a Workspace,
    version: HexStart,
    last_change: LastChange,
    at: usize,
}

impl Typist<'_> {
    /// One about to type the first key. The file is read here and not opened: the first key does that.
    pub fn opening<'a>(workspace: &'a Workspace, sample: &Sample) -> Typist<'a> {
        let file = file_text(workspace, &Sample::path()).expect("the file is there");
        Typist {
            workspace,
            version: start_of(&file.version.to_string()),
            last_change: file.last_change,
            at: sample.at,
        }
    }

    pub fn type_a_key(&mut self) {
        self.edit(self.at..self.at, "x");
        self.at += 1;
    }

    /// Types another letter over the last one, which leaves the text as long as it was. `count` goes up
    /// by one from call to call.
    pub fn type_over_the_last(&mut self, count: usize) {
        let letter = char::from(b'a' + (count % 26) as u8);
        self.edit(self.at - 1..self.at, &letter.to_string());
    }

    fn edit(&mut self, range: Range<usize>, text: &str) {
        let request = EditTextRequest {
            edits: vec![TextEdit {
                file: Sample::path(),
                version: self.version.clone(),
                time: TimeOfTheVersion::Holding(self.last_change),
                range,
                text: text.to_string(),
            }],
            author: Author::Person,
        };
        let edited = edit_text(self.workspace, &request).expect("the key is typed");
        self.version = start_of(&edited.files[0].version.to_string());
        self.last_change = LastChange::Numbered(edited.files[0].number);
    }
}

pub fn start_of(digits: &str) -> HexStart {
    HexStart::parse(digits).expect("a version is 32 hex digits")
}
