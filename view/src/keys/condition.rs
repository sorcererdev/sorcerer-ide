//! A condition: tests of the context, joined by `and`.

/// Whether a test asks for a value or for any other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
}

/// One test: `mode == visual` or `mode != normal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Test {
    pub context: String,
    pub comparison: Comparison,
    pub value: String,
}

/// Tests that must all hold. `mode == visual and prompt == closed` has two. No test at all (a
/// layer with no `when`) always holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Condition {
    tests: Vec<Test>,
}

impl Condition {
    /// Reads `mode == visual and prompt == closed`. The error is a sentence for the person who
    /// wrote it.
    pub fn of_text(text: &str) -> Result<Condition, String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            return Err("a condition needs at least one test".to_string());
        }
        words
            .split(|word| *word == "and")
            .map(test_of_words)
            .collect::<Result<Vec<_>, _>>()
            .map(|tests| Condition { tests })
    }

    /// The tests, in the order written.
    pub fn tests(&self) -> &[Test] {
        &self.tests
    }

    /// Whether every test holds. `value_of` gives the value a context has now, or `None` for a
    /// context it does not know: `mode == visual` fails for it and `mode != normal` holds.
    ///
    /// With `mode` at `visual` and `prompt` at `open`, `mode == visual and prompt == closed`
    /// does not hold.
    pub fn holds<'v>(&self, value_of: &dyn Fn(&str) -> Option<&'v str>) -> bool {
        self.tests.iter().all(|test| {
            let equal = value_of(&test.context) == Some(test.value.as_str());
            equal == (test.comparison == Comparison::Equal)
        })
    }
}

fn test_of_words(words: &[&str]) -> Result<Test, String> {
    match words {
        [context, "==", value] => Ok(test_of(context, Comparison::Equal, value)),
        [context, "!=", value] => Ok(test_of(context, Comparison::NotEqual, value)),
        _ => Err(format!(
            "a test is `name == value` or `name != value`, tests joined by `and`, but got `{}`",
            words.join(" ")
        )),
    }
}

fn test_of(context: &str, comparison: Comparison, value: &str) -> Test {
    Test {
        context: context.to_string(),
        comparison,
        value: value.to_string(),
    }
}
