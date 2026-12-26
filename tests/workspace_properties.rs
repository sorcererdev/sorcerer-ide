//! The promises of `take_back`, tried on random edits. The first two are the common case: a person
//! and an agent who type in different parts of a file. The third lets two authors type and take
//! back anywhere, and compares each answer with a model that gives every character a name.
//!
//! The cases are the same on every run, as in `kernel_properties.rs`: they come from the fixed seed
//! `SEED`, and `PROPTEST_CASES` runs more of them.

mod support;

use std::ops::Range;

use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::kernel::hex_start::HexStart;
use sorcerer_ide::workspace::commands::edit_text::{EditTextRequest, edit_text};
use sorcerer_ide::workspace::commands::take_back::{TakeBackRequest, TypedEdit, take_back};
use sorcerer_ide::workspace::main::Workspace;
use sorcerer_ide::workspace::queries::file_text::file_text;
use sorcerer_ide::workspace::{Author, ChangeNumber, FilePath, Refusal, SessionNumber, TextEdit};

/// The seed every property's random numbers come from.
const SEED: u64 = 20_261_226;

const PATH: &str = "notes.txt";
const PERSON: Author = Author::Person;
const AGENT: Author = Author::Session(SessionNumber::FIRST);

/// What is typed. Few and short, so that equal texts are common, and one is two bytes long.
const TYPED: [&str; 6] = ["", "", "a", "b", "é", "ab"];

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(SEED),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    /// Section 5.3: taking back all of a person's edits leaves just what the agent's edits alone
    /// give, whatever the order they were typed in.
    #[test]
    fn taking_back_all_a_persons_edits_leaves_the_agents(typing in typing()) {
        let desk = Desk::over(&twenty_lines());
        let persons = desk.type_all(&typing);

        let taken_back = desk.take_back(&persons);

        prop_assert!(taken_back.is_ok(), "{:?}", taken_back);
        prop_assert_eq!(desk.text(), with_the_agents_edits(&typing));
    }

    /// Section 5.3: redo is taking back the taking back. It gives the text from before the undo,
    /// with what the agent typed since the undo in it, and a second undo takes that back again.
    #[test]
    fn taking_back_the_reversals_makes_the_edits_again(
        typing in typing(),
        later in vec(edit_in_lines(0..5), 0..3),
    ) {
        let desk = Desk::over(&twenty_lines());
        let persons = desk.type_all(&typing);
        let typed_text = desk.text();
        let reversals = desk.take_back(&persons).expect("an undo");
        let later: Vec<(Author, LineEdit)> = later.into_iter().map(|edit| (AGENT, edit)).collect();
        desk.type_all(&later);

        let made_again = desk.take_back(&reversals);

        prop_assert!(made_again.is_ok(), "{:?}", made_again);
        prop_assert_eq!(desk.text(), with_edits(&typed_text, &later));

        desk.take_back(&made_again.unwrap()).expect("a second undo");
        let agents_alone = with_edits(&with_the_agents_edits(&typing), &later);
        prop_assert_eq!(desk.text(), agents_alone);
    }

    /// Section 5.3: an edit is taken back only when the very characters it is about are in place,
    /// and then exactly they go and come back.
    #[test]
    fn take_back_agrees_with_a_model_that_names_every_character(steps in vec(step(), 1..24)) {
        let desk = Desk::over("ab é ba");
        let mut model = Model::over("ab é ba");
        for step in steps {
            match step {
                Step::Type { author, start, taken_out, text } => {
                    let range = characters_from(&model.text(), start, taken_out);
                    desk.type_as(author, bytes_of(&model.text(), &range), text);
                    model = model.typed(range, text);
                }
                Step::TakeBack { edits } if !model.made.is_empty() => {
                    let edits: Vec<usize> =
                        edits.iter().map(|edit| edit.index(model.made.len())).collect();
                    let numbers: Vec<u64> = edits.iter().map(|edit| *edit as u64 + 1).collect();
                    match (desk.take_back(&numbers), model.all_taken_back(&edits)) {
                        (Ok(_), Some(after)) => model = after,
                        (Err(Refusal::ChangedSince { .. }), None) => {}
                        (Err(Refusal::ChangedSince { .. }), Some(after))
                            if after.has_a_reversal_that_looks_like_a_copy() => {}
                        (answer, _) => prop_assert!(false, "{:?} of {:?}", answer, model),
                    }
                }
                Step::TakeBack { .. } => {}
            }
            prop_assert_eq!(desk.text(), model.text());
        }
    }
}

// The random inputs.

/// An edit inside one line of a text: `taken_out` characters from `start` on become `text`.
#[derive(Clone, Debug)]
struct LineEdit {
    line: usize,
    start: Index,
    taken_out: usize,
    text: &'static str,
}

fn edit_in_lines(lines: Range<usize>) -> impl Strategy<Value = LineEdit> {
    (lines, any::<Index>(), 0..4_usize, select(&TYPED[..])).prop_map(
        |(line, start, taken_out, text)| LineEdit {
            line,
            start,
            taken_out,
            text,
        },
    )
}

/// Up to 12 edits by a person inside lines 10 to 20, with up to 4 by an agent inside lines 1 to 5
/// anywhere among them.
fn typing() -> impl Strategy<Value = Vec<(Author, LineEdit)>> {
    let persons = vec(edit_in_lines(9..20), 0..=12);
    let agents = vec((edit_in_lines(0..5), any::<Index>()), 0..=4);
    (persons, agents).prop_map(|(persons, agents)| {
        let mut all: Vec<(Author, LineEdit)> =
            persons.into_iter().map(|edit| (PERSON, edit)).collect();
        for (edit, place) in agents {
            all.insert(place.index(all.len() + 1), (AGENT, edit));
        }
        all
    })
}

#[derive(Clone, Debug)]
enum Step {
    Type {
        author: Author,
        start: Index,
        taken_out: usize,
        text: &'static str,
    },
    /// Take back edits made so far, reversals among them, perhaps one of them twice.
    TakeBack { edits: Vec<Index> },
}

fn step() -> impl Strategy<Value = Step> {
    let typing = (
        select(vec![PERSON, AGENT]),
        any::<Index>(),
        0..3_usize,
        select(&TYPED[..]),
    )
        .prop_map(|(author, start, taken_out, text)| Step::Type {
            author,
            start,
            taken_out,
            text,
        });
    let taking_back = vec(any::<Index>(), 1..4).prop_map(|edits| Step::TakeBack { edits });
    prop_oneof![typing, taking_back]
}

// The texts, as plain strings.

fn twenty_lines() -> String {
    (1..=20).map(|line| format!("line {line}\n")).collect()
}

/// `characters` from the one that `start` picks on, or fewer where the text ends.
fn characters_from(text: &str, start: Index, characters: usize) -> Range<usize> {
    let count = text.chars().count();
    let first = start.index(count + 1);
    first..(first + characters).min(count)
}

/// The bytes of a range of characters: the first two of `éa` are bytes 0 to 3.
fn bytes_of(text: &str, characters: &Range<usize>) -> Range<usize> {
    let byte = |character: usize| {
        text.char_indices()
            .nth(character)
            .map_or(text.len(), |(at, _)| at)
    };
    byte(characters.start)..byte(characters.end)
}

impl LineEdit {
    /// The bytes it takes out of `text`, all inside its line.
    fn range_in(&self, text: &str) -> Range<usize> {
        let line_start: usize = text
            .split_inclusive('\n')
            .take(self.line)
            .map(str::len)
            .sum();
        let line = text
            .lines()
            .nth(self.line)
            .expect("no edit takes a line out");
        let inside = bytes_of(line, &characters_from(line, self.start, self.taken_out));
        line_start + inside.start..line_start + inside.end
    }
}

fn with_edits(text: &str, edits: &[(Author, LineEdit)]) -> String {
    edits.iter().fold(text.to_string(), |mut text, (_, edit)| {
        text.replace_range(edit.range_in(&text), edit.text);
        text
    })
}

fn with_the_agents_edits(typing: &[(Author, LineEdit)]) -> String {
    let agents: Vec<(Author, LineEdit)> = typing
        .iter()
        .filter(|(author, _)| *author == AGENT)
        .cloned()
        .collect();
    with_edits(&twenty_lines(), &agents)
}

// The workspace, with one file.

struct Desk(Workspace);

impl Desk {
    fn over(text: &str) -> Desk {
        let (workspace, disk) = Workspace::in_memory();
        disk.write(PATH, text);
        Desk(workspace)
    }

    fn text(&self) -> String {
        file_text(&self.0, &file()).unwrap().text
    }

    /// Types `text` in place of `range` of the text now, and gives the edit's number.
    fn type_as(&self, author: Author, range: Range<usize>, text: &str) -> u64 {
        let version = file_text(&self.0, &file()).unwrap().version.to_string();
        let edits = vec![TextEdit {
            file: file(),
            version: HexStart::parse(&version).unwrap(),
            range,
            text: text.to_string(),
        }];
        let edited = edit_text(&self.0, &EditTextRequest { edits, author }).unwrap();
        edited.files[0].number.get()
    }

    /// Makes the edits one after the other, and gives the numbers of the person's.
    fn type_all(&self, edits: &[(Author, LineEdit)]) -> Vec<u64> {
        let numbered = edits.iter().map(|(author, edit)| {
            let range = edit.range_in(&self.text());
            (author, self.type_as(*author, range, edit.text))
        });
        numbered
            .filter(|(author, _)| **author == PERSON)
            .map(|(_, number)| number)
            .collect()
    }

    /// Takes the edits with these numbers back, and gives the numbers of the reversals.
    fn take_back(&self, numbers: &[u64]) -> Result<Vec<u64>, Refusal> {
        let edits = numbers
            .iter()
            .map(|number| TypedEdit {
                file: file(),
                number: (1..*number).fold(ChangeNumber::FIRST, |latest, _| latest.next()),
            })
            .collect();
        let author = PERSON;
        let taken_back = take_back(&self.0, &TakeBackRequest { edits, author })?;
        let reversals = taken_back.made.iter();
        Ok(reversals.map(|made| made.by.number.get()).collect())
    }
}

fn file() -> FilePath {
    FilePath::new(PATH).unwrap()
}

// The model.

/// A character with a name of its own, which it keeps when it is taken out and brought back. Two
/// `a`s typed one after the other are two characters.
type Named = (usize, char);

/// A text whose every character has a name, and all the edits that led to it.
#[derive(Clone, Debug)]
struct Model {
    now: Vec<Named>,
    made: Vec<ModelEdit>,
    names: usize,
}

/// One edit: `put_in` characters stand at `at` in `after`, where `taken_out` stood before.
#[derive(Clone, Debug)]
struct ModelEdit {
    after: Vec<Named>,
    at: usize,
    put_in: usize,
    taken_out: Vec<Named>,
    /// The edit that this one took back.
    takes_back: Option<usize>,
    /// The text before the edit, without the names.
    before: String,
}

impl Model {
    fn over(text: &str) -> Model {
        let now: Vec<Named> = text.chars().enumerate().collect();
        Model {
            names: now.len(),
            now,
            made: Vec::new(),
        }
    }

    fn text(&self) -> String {
        plain(&self.now)
    }

    fn typed(&self, range: Range<usize>, text: &str) -> Model {
        let named: Vec<Named> = (self.names..).zip(text.chars()).collect();
        self.with(range, named, None)
    }

    fn with(&self, range: Range<usize>, put_in: Vec<Named>, takes_back: Option<usize>) -> Model {
        let mut after = self.clone();
        after.names += put_in.len();
        let at = range.start;
        let count = put_in.len();
        let taken_out = after.now.splice(range, put_in).collect();
        after.made.push(ModelEdit {
            after: after.now.clone(),
            at,
            put_in: count,
            taken_out,
            takes_back,
            before: self.text(),
        });
        after
    }

    /// Whether an edit was taken back in a text that read just as the one before that edit did,
    /// though the edit still stood: `ab` deleted from `aabab` while somebody types `ab` elsewhere.
    ///
    /// The kernel then takes the characters brought back for copies of those that read the same, and
    /// does not say that they are the old ones. An older edit about them can no longer be taken
    /// back: it is refused, which is safe.
    fn has_a_reversal_that_looks_like_a_copy(&self) -> bool {
        self.made.iter().any(|made| {
            made.takes_back
                .is_some_and(|edit| self.made[edit].before == made.before)
        })
    }

    /// The model with all of `edits` taken back, newest first, or `None` when one cannot be.
    fn all_taken_back(&self, edits: &[usize]) -> Option<Model> {
        let mut newest_first = edits.to_vec();
        newest_first.sort_by(|one, other| other.cmp(one));
        newest_first
            .into_iter()
            .try_fold(self.clone(), |model, edit| model.taken_back(edit))
    }

    fn taken_back(&self, number: usize) -> Option<Model> {
        if self.made.iter().any(|made| made.takes_back == Some(number)) {
            return None;
        }
        let edit = &self.made[number];
        let at = if plain(&edit.after) == self.text() {
            edit.at
        } else {
            edit.place_in(&self.now)?
        };
        Some(self.with(at..at + edit.put_in, edit.taken_out.clone(), Some(number)))
    }
}

impl ModelEdit {
    /// Where the characters it put in are in `now`, side by side. Where it took some out too, the
    /// ones beside the place must be there still, or the edge of the text where there is none.
    fn place_in(&self, now: &[Named]) -> Option<usize> {
        let framed_after = framed(&self.after);
        let framed_now = framed(now);
        // The place in a framed text is one further on, after the frame.
        let own = self.at + 1..self.at + 1 + self.put_in;
        let followed = if self.taken_out.is_empty() {
            own.clone()
        } else {
            own.start - 1..own.end + 1
        };
        if followed.is_empty() {
            return Some(0);
        }
        let start = framed_now
            .windows(followed.len())
            .position(|window| *window == framed_after[followed.clone()])?;
        Some(start + (own.start - followed.start) - 1)
    }
}

/// The text between two marks, which stand for its edges and never move.
fn framed(text: &[Named]) -> Vec<Named> {
    let mark = |name| [(name, '|')];
    [&mark(usize::MAX)[..], text, &mark(usize::MAX - 1)[..]].concat()
}

fn plain(text: &[Named]) -> String {
    text.iter().map(|(_, character)| character).collect()
}
