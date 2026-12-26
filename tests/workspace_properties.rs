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
use sorcerer_ide::workspace::{
    Author, ChangeNumber, FilePath, Refusal, SessionNumber, TextEdit, TimeOfTheVersion,
};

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

    /// Section 5.3: an edit is taken back when the very characters it is about are in place, and
    /// then exactly they go and come back. Otherwise it is refused, with who is in the way.
    #[test]
    fn take_back_agrees_with_a_model_that_names_every_character(steps in vec(step(), 1..24)) {
        let desk = Desk::over("ab é ba");
        let mut model = Model::over("ab é ba");
        for step in steps {
            match step {
                Step::Type { author, puts } => {
                    let text = model.text();
                    let puts = apart_in(&text, &puts);
                    let in_bytes: Vec<(Range<usize>, &str)> =
                        puts.iter().map(|(range, put)| (bytes_of(&text, range), *put)).collect();
                    desk.type_as(author, &in_bytes);
                    model = model.typed(&puts, author);
                }
                Step::TakeBack { edits } if !model.made.is_empty() => {
                    let edits: Vec<usize> =
                        edits.iter().map(|edit| edit.index(model.made.len())).collect();
                    let numbers: Vec<u64> = edits.iter().map(|edit| *edit as u64 + 1).collect();
                    match (desk.take_back(&numbers), model.all_taken_back(&edits)) {
                        (Ok(_), Ok(after)) => model = after,
                        (Err(Refusal::ChangedSince { author, .. }), Err(in_the_way)) => {
                            prop_assert_eq!(author, in_the_way);
                        }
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
    /// One edit, of one place or up to 3.
    Type { author: Author, puts: Vec<Put> },
    /// Take back edits made so far, reversals among them, perhaps one of them twice.
    TakeBack { edits: Vec<Index> },
}

/// `taken_out` characters from `start` on become `text`.
#[derive(Clone, Debug)]
struct Put {
    start: Index,
    taken_out: usize,
    text: &'static str,
}

fn step() -> impl Strategy<Value = Step> {
    let put =
        (any::<Index>(), 0..3_usize, select(&TYPED[..])).prop_map(|(start, taken_out, text)| Put {
            start,
            taken_out,
            text,
        });
    let typing = (select(vec![PERSON, AGENT]), vec(put, 1..4))
        .prop_map(|(author, puts)| Step::Type { author, puts });
    let taking_back = vec(any::<Index>(), 1..4).prop_map(|edits| Step::TakeBack { edits });
    prop_oneof![typing, taking_back]
}

/// The characters each of `puts` takes out of `text` and what it puts there, from the start of the
/// text to its end. One that starts where the one before it does, or inside it, is left out.
fn apart_in(text: &str, puts: &[Put]) -> Vec<(Range<usize>, &'static str)> {
    let mut all: Vec<(Range<usize>, &'static str)> = puts
        .iter()
        .map(|put| (characters_from(text, put.start, put.taken_out), put.text))
        .collect();
    all.sort_by_key(|(range, _)| range.start);
    all.into_iter()
        .fold(Vec::new(), |mut apart, (range, text)| {
            let clear = apart.last().is_none_or(|(last, _): &(Range<usize>, _)| {
                range.start > last.start && range.start >= last.end
            });
            if clear {
                apart.push((range, text));
            }
            apart
        })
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

    /// Types each text in place of its range of the text now, as one edit, and gives its number.
    fn type_as(&self, author: Author, texts: &[(Range<usize>, &str)]) -> u64 {
        let version = file_text(&self.0, &file()).unwrap().version.to_string();
        let edit = |(range, text): &(Range<usize>, &str)| TextEdit {
            file: file(),
            version: HexStart::parse(&version).unwrap(),
            range: range.clone(),
            time: TimeOfTheVersion::Latest,
            text: text.to_string(),
        };
        let edits = texts.iter().map(edit).collect();
        let edited = edit_text(&self.0, &EditTextRequest { edits, author }).unwrap();
        edited.files[0].number.get()
    }

    /// Makes the edits one after the other, and gives the numbers of the person's.
    fn type_all(&self, edits: &[(Author, LineEdit)]) -> Vec<u64> {
        let numbered = edits.iter().map(|(author, edit)| {
            let range = edit.range_in(&self.text());
            (author, self.type_as(*author, &[(range, edit.text)]))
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

/// One edit: the text it gave, and the places where it changed the text.
#[derive(Clone, Debug)]
struct ModelEdit {
    after: Vec<Named>,
    /// From the start of the text to its end. No two touch.
    places: Vec<ModelPlace>,
    /// The edit that this one took back.
    takes_back: Option<usize>,
    author: Author,
}

/// One place of an edit: `put_in` characters stand at `at` in the text after it, where `taken_out`
/// stood before.
#[derive(Clone, Debug)]
struct ModelPlace {
    at: usize,
    put_in: usize,
    taken_out: Vec<Named>,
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
        self.now.iter().map(|(_, character)| character).collect()
    }

    /// The model with one edit more, which puts each text in place of its range. The ranges go from
    /// the start of the text to its end.
    fn typed(&self, texts: &[(Range<usize>, &str)], author: Author) -> Model {
        let mut names = self.names..;
        let named = texts.iter().map(|(range, text)| {
            let characters = text
                .chars()
                .map(|character| (names.next().unwrap(), character));
            (range.clone(), characters.collect())
        });
        self.with(named.collect(), None, author)
    }

    /// The model with each range replaced by characters. The ranges go from the start to the end, and
    /// one where nothing goes out and nothing comes in is no place of the edit.
    fn with(
        &self,
        puts: Vec<(Range<usize>, Vec<Named>)>,
        takes_back: Option<usize>,
        author: Author,
    ) -> Model {
        let mut after = self.clone();
        after.names += puts.iter().map(|(_, put_in)| put_in.len()).sum::<usize>();
        after.now.clear();
        let mut places: Vec<ModelPlace> = Vec::new();
        let mut copied_to = 0;
        for (range, put_in) in puts {
            if range.is_empty() && put_in.is_empty() {
                continue;
            }
            after.now.extend(&self.now[copied_to..range.start]);
            let touches_the_last = range.start == copied_to && !places.is_empty();
            if !touches_the_last {
                places.push(ModelPlace {
                    at: after.now.len(),
                    put_in: 0,
                    taken_out: Vec::new(),
                });
            }
            let place = places.last_mut().expect("a place was just put there");
            place.put_in += put_in.len();
            place.taken_out.extend(&self.now[range.clone()]);
            after.now.extend(put_in);
            copied_to = range.end;
        }
        after.now.extend(&self.now[copied_to..]);
        after.made.push(ModelEdit {
            after: after.now.clone(),
            places,
            takes_back,
            author,
        });
        after
    }

    /// The model with all of `edits` taken back by the person, newest first, or who is in the way
    /// of the first that cannot be.
    fn all_taken_back(&self, edits: &[usize]) -> Result<Model, Author> {
        let mut newest_first = edits.to_vec();
        newest_first.sort_by(|one, other| other.cmp(one));
        newest_first
            .into_iter()
            .try_fold(self.clone(), |model, edit| model.taken_back(edit))
    }

    fn taken_back(&self, number: usize) -> Result<Model, Author> {
        let by = self
            .made
            .iter()
            .find(|made| made.takes_back == Some(number));
        if let Some(reversal) = by {
            return Err(reversal.author);
        }
        let edit = &self.made[number];
        let ranges: Option<Vec<Range<usize>>> = edit
            .places
            .iter()
            .map(|place| place.range_in(&edit.after, &self.now))
            .collect();
        let ranges = ranges.ok_or_else(|| self.in_the_way_of(number))?;
        let taken_out = edit.places.iter().map(|place| place.taken_out.clone());
        let mut puts: Vec<(Range<usize>, Vec<Named>)> = ranges.into_iter().zip(taken_out).collect();
        puts.sort_by_key(|(range, _)| range.start);
        Ok(self.with(puts, Some(number), PERSON))
    }

    /// Who made the latest change at which a place of the edit, touched now, went from untouched to
    /// touched.
    fn in_the_way_of(&self, number: usize) -> Author {
        let edit = &self.made[number];
        let since = &self.made[number..];
        let untouched_after = |place: &ModelPlace, made: &ModelEdit| {
            place.range_in(&edit.after, &made.after).is_some()
        };
        let latest_touches = edit
            .places
            .iter()
            .filter(|place| place.range_in(&edit.after, &self.now).is_none())
            .filter_map(|place| {
                since.windows(2).rposition(|made| {
                    untouched_after(place, &made[0]) && !untouched_after(place, &made[1])
                })
            });
        let latest = latest_touches
            .max()
            .expect("an untouched edit is taken back");
        since[latest + 1].author
    }
}

impl ModelPlace {
    /// Where the characters put in here are in `now`, side by side. `after` is the text the edit
    /// gave. Where some were taken out too, the ones beside the place must be there still, or the
    /// edge of the text where there is none.
    fn range_in(&self, after: &[Named], now: &[Named]) -> Option<Range<usize>> {
        let framed_after = framed(after);
        let framed_now = framed(now);
        // The place in a framed text is one further on, after the frame.
        let own = self.at + 1..self.at + 1 + self.put_in;
        let followed = if self.taken_out.is_empty() {
            own.clone()
        } else {
            own.start - 1..own.end + 1
        };
        let found = framed_now
            .windows(followed.len())
            .position(|window| *window == framed_after[followed.clone()])?;
        let start = found + (own.start - followed.start) - 1;
        Some(start..start + self.put_in)
    }
}

/// The text between two marks, which stand for its edges and never move.
fn framed(text: &[Named]) -> Vec<Named> {
    let mark = |name| [(name, '|')];
    [&mark(usize::MAX)[..], text, &mark(usize::MAX - 1)[..]].concat()
}
