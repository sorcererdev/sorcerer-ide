//! The definitions of a text under the names that the store has them by, and which of them is which in the text that the
//! store has last.

use std::ops::Range;

/// One definition of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedPart {
    /// As in `DefinitionNamed`. The second of one name has `#2` behind it.
    pub name: String,
    /// What it is in plain words, such as `function`. It is empty where nobody knows.
    pub kind: String,
    pub bytes: Range<usize>,
}

/// A text with its definitions, each after the one that it is in. The first is always the file itself, and is the only one
/// for a text that does not parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextInParts {
    pub text: String,
    pub parts: Vec<NamedPart>,
}

/// Which definition of the store a definition of the text now is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InTheStore {
    /// It has this name there.
    Named(String),
    /// It is new, or has a new name, since the store had the file last.
    NotYet,
    /// Several have its name there, and which one it is cannot be told.
    OneOfSeveral,
}

impl TextInParts {
    /// The smallest definition that holds `byte`. In the blanks that a line begins with it is that of the first character
    /// after them, as a person on that line sees it. With no other it is the file.
    pub fn around(&self, byte: usize) -> &NamedPart {
        let seen = self.character_meant(byte);
        let mut holding = self.parts.iter().filter(|part| part.bytes.contains(&seen));
        holding.next_back().unwrap_or(&self.parts[0])
    }

    /// Where the character begins that a cursor at `byte` is meant for: the first one behind the indentation, and behind the
    /// end of a line its last one.
    fn character_meant(&self, byte: usize) -> usize {
        let back = |byte: usize| (0..=byte).rev().find(|at| self.text.is_char_boundary(*at));
        let byte = back(byte.min(self.text.len())).unwrap_or(0);
        let line = self.text[..byte].rfind('\n').map_or(0, |end| end + 1);
        let is_blank = |one: char| one == ' ' || one == '\t';
        if self.text[line..byte].chars().all(is_blank) {
            let blanks = self.text[byte..].find(|one| !is_blank(one));
            return byte + blanks.unwrap_or(0);
        }
        let is_at_its_end = matches!(self.text[byte..].chars().next(), None | Some('\r' | '\n'));
        if is_at_its_end {
            back(byte - 1).unwrap_or(0)
        } else {
            byte
        }
    }

    fn text_of(&self, part: &NamedPart) -> &str {
        &self.text[part.bytes.clone()]
    }

    /// Which definition `part` of this text is in `stored`, the text of the same file that the store has last.
    ///
    /// A name with a number is that of its place among those of one name. With the first `fn now` of two taken out and not
    /// saved, the one that is left is called `now` here and `now#2` there. So where one name is there more than once in either
    /// text, those with the same text are the same one, and the one that is left over on each side is too. Otherwise it is
    /// not guessed.
    pub fn found_in(&self, part: &NamedPart, stored: &TextInParts) -> InTheStore {
        if self.text == stored.text {
            return InTheStore::Named(part.name.clone());
        }
        let here = self.of_one_name(&part.name);
        let there = stored.of_one_name(&part.name);
        match (here.as_slice(), there.as_slice()) {
            // The store has the definitions of a text that does not parse from when it last did.
            ([only], []) if stored.parts.len() == 1 => InTheStore::Named(only.name.clone()),
            (_, []) => InTheStore::NotYet,
            ([_], [only]) => InTheStore::Named(only.name.clone()),
            _ => self.found_by_its_text(part, &here, stored, &there),
        }
    }

    fn found_by_its_text(
        &self,
        part: &NamedPart,
        here: &[&NamedPart],
        stored: &TextInParts,
        there: &[&NamedPart],
    ) -> InTheStore {
        let text = self.text_of(part);
        let same_here = here.iter().filter(|one| self.text_of(one) == text);
        let same_there = there.iter().filter(|one| stored.text_of(one) == text);
        let (same_here, same_there): (Vec<_>, Vec<_>) = (same_here.collect(), same_there.collect());
        if same_there.is_empty() {
            return self.the_one_left_over(here, stored, there);
        }
        let place = same_here.iter().position(|one| one.bytes == part.bytes);
        match place {
            Some(place) if same_here.len() == same_there.len() => {
                InTheStore::Named(same_there[place].name.clone())
            }
            _ => InTheStore::OneOfSeveral,
        }
    }

    /// For the one with a text that `stored` does not have: the one there whose text is not here, if each is the only one.
    fn the_one_left_over(
        &self,
        here: &[&NamedPart],
        stored: &TextInParts,
        there: &[&NamedPart],
    ) -> InTheStore {
        let is_here = |text: &str| here.iter().any(|one| self.text_of(one) == text);
        let is_there = |text: &str| there.iter().any(|one| stored.text_of(one) == text);
        let new = here.iter().filter(|one| !is_there(self.text_of(one)));
        let mut old = there.iter().filter(|one| !is_here(stored.text_of(one)));
        match (new.count(), old.next(), old.next()) {
            (1, Some(only), None) => InTheStore::Named(only.name.clone()),
            (_, None, _) => InTheStore::NotYet,
            _ => InTheStore::OneOfSeveral,
        }
    }

    /// Those that have this name, whatever the numbers in it.
    fn of_one_name(&self, name: &str) -> Vec<&NamedPart> {
        let name = without_numbers(name);
        let parts = self.parts.iter();
        parts
            .filter(|part| without_numbers(&part.name) == name)
            .collect()
    }
}

/// `impl A#2.now#3` is `impl A.now`.
fn without_numbers(name: &str) -> String {
    let mut pieces = name.split('#');
    let first = pieces.next().unwrap_or_default().to_string();
    pieces.fold(first, |so_far, piece| {
        let behind = piece.trim_start_matches(|digit: char| digit.is_ascii_digit());
        if behind.len() == piece.len() {
            so_far + "#" + piece
        } else {
            so_far + behind
        }
    })
}
