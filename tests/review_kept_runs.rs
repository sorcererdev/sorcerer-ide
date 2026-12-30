//! Random runs over some cores, one after another, with saves, discards and accepts: an agent's line that no person read
//! or typed over is always to review, whatever text the next core finds.

mod support;

use std::collections::BTreeSet;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::review::main::TestStore;
use sorcerer_ide::workspace::Author;
use sorcerer_ide::workspace::commands::discard_edits::{DiscardEditsRequest, discard_edits};
use sorcerer_ide::workspace::commands::save_file::{SaveFileRequest, save_file};
use support::document_core::file;
use support::review_core::{FIRST, ReviewCore, second, turned_back};

const FILE: &str = "a.txt";

#[derive(Clone, Debug)]
enum Step {
    /// One of the authors puts a line of their own in place of the lines `at` and as many after it as `over` says.
    Puts {
        by: Author,
        at: usize,
        over: usize,
    },
    /// Another program does, when nothing is unsaved.
    TheDiskPuts {
        at: usize,
        over: usize,
    },
    /// A person accepts the row `which`.
    Accepts {
        which: usize,
    },
    Undo,
    Redo,
    Save,
    Discard,
    /// The core ends, and the next one finds the saved text, in which another program may have put a line.
    NextCore {
        put: Option<usize>,
    },
}

fn a_step() -> impl Strategy<Value = Step> {
    let author = prop_oneof![Just(FIRST), Just(second()), Just(Author::Person)];
    let puts = (author, 0..12_usize, 0..3_usize);
    prop_oneof![
        8 => puts.prop_map(|(by, at, over)| Step::Puts { by, at, over }),
        1 => (0..12_usize, 0..3_usize).prop_map(|(at, over)| Step::TheDiskPuts { at, over }),
        2 => (0..5_usize).prop_map(|which| Step::Accepts { which }),
        2 => Just(Step::Undo),
        1 => Just(Step::Redo),
        3 => Just(Step::Save),
        2 => Just(Step::Discard),
        2 => prop::option::of(0..12_usize).prop_map(|put| Step::NextCore { put }),
    ]
}

struct Run {
    store: TestStore,
    core: ReviewCore,
    /// How many lines were put in. Each has its number, so no two are alike.
    lines: usize,
    /// The lines of agents that a person accepted.
    read: BTreeSet<String>,
}

impl Run {
    fn started() -> Run {
        let store = TestStore::default();
        let text = "1\n2\n3\n4\n5\n6\n7\n8\n";
        Run {
            core: ReviewCore::started(&store, &[(FILE, text)]),
            store,
            lines: 0,
            read: BTreeSet::new(),
        }
    }

    fn play(&mut self, step: &Step) {
        match step {
            Step::Puts { by, at, over } => {
                let whose = if *by == Author::Person { "p" } else { "a" };
                let new = self.a_new_line(whose);
                let range = range_of(&self.core.text(FILE), *at, *over);
                self.core.types(*by, FILE, range, &new);
            }
            Step::TheDiskPuts { at, over } => self.the_disk_puts(*at, *over),
            Step::Accepts { which } => self.accepts(*which),
            Step::Undo => drop(self.core.core.try_to_undo()),
            Step::Redo => drop(self.core.core.try_to_redo()),
            Step::Save => self.save(),
            Step::Discard => self.discard(),
            Step::NextCore { put } => self.goes_on_in_the_next_core(*put),
        }
        self.core.follow();
    }

    fn the_disk_puts(&mut self, at: usize, over: usize) {
        if self.saved_text() == self.core.text(FILE) {
            let new = self.a_new_line("d");
            let text = with_a_line(&self.saved_text(), at, over, &new);
            self.core.core.disk.write(FILE, &text);
            self.core.looks_at_the_disk();
        }
    }

    fn save(&self) {
        let request = SaveFileRequest {
            file: Some(file(FILE)),
            author: Author::Person,
        };
        save_file(&self.core.core.workspace, &request).unwrap();
    }

    fn discard(&self) {
        let request = DiscardEditsRequest {
            file: file(FILE),
            author: Author::Person,
        };
        discard_edits(&self.core.core.workspace, &request).unwrap();
    }

    fn goes_on_in_the_next_core(&mut self, put: Option<usize>) {
        let new = self.a_new_line("d");
        let saved = self.saved_text();
        let text = put.map(|at| with_a_line(&saved, at, 0, &new));
        let text = text.unwrap_or(saved);
        self.core = ReviewCore::started(&self.store, &[(FILE, &text)]);
    }

    fn a_new_line(&mut self, whose: &str) -> String {
        self.lines += 1;
        format!("{whose}{}\n", self.lines)
    }

    fn saved_text(&self) -> String {
        self.core.core.disk.read(FILE).unwrap()
    }

    fn accepts(&mut self, which: usize) {
        let rows = self.core.rows();
        if let Some(row) = rows.get(which % rows.len().max(1)) {
            let lines = row.hunks.iter().flat_map(|hunk| &hunk.new);
            self.read.extend(lines.cloned());
            self.core.accept(&[row.as_seen()]);
        }
    }

    /// No line of an agent is in the reviewed text, but for those that a person accepted.
    fn check(&self) {
        let text = self.core.text(FILE);
        let hunks = self.core.hunks(FILE);
        let reviewed = turned_back(&text, &hunks);
        let is_unseen = |line: &&str| line.starts_with('a') && !self.read.contains(*line);
        let unseen: Vec<&str> = reviewed.split_inclusive('\n').filter(is_unseen).collect();
        assert!(unseen.is_empty(), "{unseen:?} in {text:?} with {hunks:?}");
    }
}

/// The bytes of the lines `at` and the next, `over` of them, as far as `text` has them.
fn range_of(text: &str, at: usize, over: usize) -> std::ops::Range<usize> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let at = at.min(lines.len());
    let end = (at + over).min(lines.len());
    lines[..at].concat().len()..lines[..end].concat().len()
}

fn with_a_line(text: &str, at: usize, over: usize, new: &str) -> String {
    let range = range_of(text, at, over);
    format!("{}{new}{}", &text[..range.start], &text[range.end..])
}

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_230),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_line_of_an_agent_goes_unshown_over_some_cores(
        steps in prop::collection::vec(a_step(), 1..30),
    ) {
        let mut run = Run::started();
        for step in &steps {
            run.play(step);
            run.check();
        }
    }
}
