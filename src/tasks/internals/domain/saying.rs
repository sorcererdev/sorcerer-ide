//! What an agent is writing, as it comes in pieces, and what is kept of it.

/// The most that is kept of what an agent said last, in bytes.
const LONGEST_WORDS: usize = 8 * 1024;

/// A saying that is still written. It is beside the words of its task, which are those of the saying before until this one
/// has a letter.
#[derive(Debug, Default)]
pub struct Saying(String);

impl Saying {
    /// A new one begins, and nothing of it is there yet.
    pub fn begin(&mut self) {
        self.0.clear();
    }

    /// It goes on with `piece`. Once a letter is there that is not kept, no later one is either, so nothing more is held.
    pub fn go_on_with(&mut self, piece: &str) {
        if self.0.trim().len() <= LONGEST_WORDS {
            self.0.push_str(piece);
        }
    }

    /// What is kept of it so far: the same as of the whole saying, once all of it is there.
    pub fn kept(&self) -> &str {
        kept_of(&self.0)
    }
}

/// What is kept of `words`: the first 8 KiB, without the blanks around them. Empty where there is nothing but blanks.
pub fn kept_of(words: &str) -> &str {
    first_bytes(words.trim(), LONGEST_WORDS).trim_end()
}

/// The first `most` bytes of `text`, or a few fewer where a letter would be cut.
fn first_bytes(text: &str, most: usize) -> &str {
    let ends = (0..=most.min(text.len())).rev();
    let whole = ends
        .into_iter()
        .find(|end| text.is_char_boundary(*end))
        .unwrap_or(0);
    &text[..whole]
}
