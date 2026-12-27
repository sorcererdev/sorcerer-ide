//! The built-in mapping measured against Neovim. `neovim/cases.toml` says which keys are played on
//! which text; `neovim/expected.json` is what a Neovim did with them, as `neovim/record.lua` wrote
//! it down. No Neovim is needed here: each case is played in a view and compared with the file.

mod support;

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::register::RegisterKind;
use sorcerer_ide_view::view::View;
use support::{Desk, head};
use toml::de::{DeTable, DeValue};

const CASES: &str = include_str!("neovim/cases.toml");
const EXPECTED: &str = include_str!("neovim/expected.json");

/// The rows of text for a case that names none.
const ROWS: usize = 20;

/// Fewer cases than this would be no measure of the mapping: a part of a file has been lost.
const FEWEST_CASES: usize = 120;

const KEYS_OF_A_CASE: [&str; 8] = [
    "name", "text", "file", "start", "keys", "rows", "differs", "gives",
];

#[test]
fn the_built_in_keys_do_what_neovim_does() {
    let cases = cases();
    let expected = expected();
    let names: Vec<&String> = cases.keys().collect();
    let recorded: Vec<&String> = expected.keys().collect();
    assert_eq!(names, recorded, "run neovim/record.lua again");
    assert!(cases.len() >= FEWEST_CASES, "only {} cases", cases.len());

    let faults: Vec<String> = cases
        .iter()
        .filter_map(|(name, case)| case.fault(name, &expected[name]))
        .collect();

    assert!(
        faults.is_empty(),
        "{} of {} cases:\n{}",
        faults.len(),
        cases.len(),
        faults.join("\n")
    );
}

/// One case of `cases.toml`, which says what each of these is.
struct Case {
    text: String,
    start: (usize, usize),
    keys: String,
    rows: usize,
    differs: Option<Difference>,
}

/// Why a case is meant to differ from Neovim, and what the view gives, as an [`Outcome`] is written.
struct Difference {
    reason: String,
    gives: String,
}

/// How things are once the keys are played: the cursor's line, from 1, and its byte in that line,
/// Neovim's letter for the mode, and the register's text with Neovim's letter for its kind.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    line: usize,
    column: usize,
    mode: String,
    register: String,
    kind: String,
    /// The document's text without its last line end: Neovim's lines have none after the last.
    text: String,
}

impl Case {
    fn of(table: &DeTable) -> Case {
        refuse_unknown_keys(table);
        let text_of = |key: &str| Some(table.get(key)?.get_ref().as_str()?.to_string());
        let start = table
            .get("start")
            .map_or((1, 0), |start| pair_of_numbers(start.get_ref()));
        Case {
            text: text_of("text").unwrap_or_else(|| fixture(&text_of("file").unwrap())),
            start,
            keys: text_of("keys").unwrap(),
            rows: table
                .get("rows")
                .map_or(ROWS, |rows| number_of(rows.get_ref())),
            differs: text_of("differs").map(|reason| Difference {
                reason,
                gives: text_of("gives").expect("`differs` comes with `gives`"),
            }),
        }
    }

    /// What is wrong with the case called `name`, if anything: the view did not do as `expected`,
    /// or the case is marked as one that differs, and it agrees or gives something else than it says.
    fn fault(&self, name: &str, expected: &Outcome) -> Option<String> {
        let got = self.played();
        let agrees = got == *expected;
        let text = match &self.differs {
            None if agrees => return None,
            None => format!("\n    expected {expected}\n    got      {got}"),
            Some(difference) if agrees => {
                format!(" agrees, but is marked: {}", difference.reason)
            }
            Some(difference) if got.to_string() == difference.gives => return None,
            Some(difference) => format!(
                " is marked, and gives something new:\n    marked {}\n    got    {got}",
                difference.gives
            ),
        };
        Some(format!("{name} ({}):{text}", self.keys))
    }

    fn played(&self) -> Outcome {
        let mut desk = Desk::on_text(&self.text);
        desk.view.take(Input::Resize { rows: self.rows });
        let mut desk = desk.at(self.first_byte());
        desk.press(&self.keys);
        Outcome::of(&desk.view)
    }

    /// The byte of the text that the case starts at.
    fn first_byte(&self) -> usize {
        let (line, column) = self.start;
        let above = self.text.split_inclusive('\n').take(line - 1);
        above.map(str::len).sum::<usize>() + column
    }
}

impl Outcome {
    fn of(view: &View) -> Outcome {
        let text = &view.blocks()[0].text;
        let above = &text[..head(view)];
        let line_start = above.rfind('\n').map_or(0, |at| at + 1);
        // A register that was never set is one with no characters, as the script leaves it.
        let (register, kind) = view
            .register()
            .map_or((String::new(), RegisterKind::Characters), |register| {
                (register.text.clone(), register.kind)
            });
        Outcome {
            line: above.matches('\n').count() + 1,
            column: above.len() - line_start,
            mode: letter_of_the_mode(view.context("mode").unwrap()).to_string(),
            register,
            kind: letter_of_the_kind(kind).to_string(),
            text: text.strip_suffix('\n').unwrap_or(text).to_string(),
        }
    }

    fn recorded(value: &serde_json::Value) -> Outcome {
        let number = |key: &str| usize::try_from(value[key].as_u64().unwrap()).unwrap();
        let text = |key: &str| value[key].as_str().unwrap().to_string();
        Outcome {
            line: number("line"),
            column: number("column"),
            mode: text("mode"),
            register: text("register"),
            kind: text("kind"),
            text: text("text"),
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Outcome {
            line,
            column,
            mode,
            register,
            kind,
            text,
        } = self;
        write!(out, "{line}:{column} {mode} {register:?} {kind} {text:?}")
    }
}

/// Every case by its name.
fn cases() -> BTreeMap<String, Case> {
    let document = DeTable::parse(CASES).unwrap();
    let listed = document.get_ref()["case"].get_ref().as_array().unwrap();
    let cases: BTreeMap<String, Case> = listed
        .iter()
        .map(|case| case.get_ref().as_table().unwrap())
        .map(|case| {
            let name = case["name"].get_ref().as_str().unwrap();
            (name.to_string(), Case::of(case))
        })
        .collect();
    assert_eq!(cases.len(), listed.len(), "two cases have one name");
    cases
}

/// What Neovim did in each case, by the case's name.
fn expected() -> BTreeMap<String, Outcome> {
    let recorded: serde_json::Value = serde_json::from_str(EXPECTED).unwrap();
    recorded["cases"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, outcome)| (name.clone(), Outcome::recorded(outcome)))
        .collect()
}

/// A slip such as `strat` for `start` would play another case than the one meant.
fn refuse_unknown_keys(table: &DeTable) {
    for key in table.keys() {
        let key: &str = key.get_ref();
        assert!(KEYS_OF_A_CASE.contains(&key), "a case has no key `{key}`");
    }
}

/// The text of the file `name` in `tests/fixtures/`, at the repository's root.
fn fixture(name: &str) -> String {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
    std::fs::read_to_string(fixtures.join(name)).unwrap()
}

fn pair_of_numbers(value: &DeValue) -> (usize, usize) {
    match &value.as_array().unwrap()[..] {
        [first, second] => (number_of(first.get_ref()), number_of(second.get_ref())),
        _ => panic!("not two numbers: {value:?}"),
    }
}

fn number_of(value: &DeValue) -> usize {
    value.as_integer().unwrap().as_str().parse().unwrap()
}

fn letter_of_the_mode(mode: &str) -> &'static str {
    match mode {
        "normal" => "n",
        "visual" => "v",
        "visual_line" => "V",
        other => panic!("no such mode in Neovim: {other}"),
    }
}

fn letter_of_the_kind(kind: RegisterKind) -> &'static str {
    match kind {
        RegisterKind::Characters => "v",
        RegisterKind::Lines => "V",
    }
}
