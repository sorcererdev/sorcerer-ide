//! Words that somebody said, as the text of a block: an agent's answer, or what a person asked in the code.
//!
//! The notes make a block of them, and the window shows them while they are still written. Both go by this, so that no row
//! moves when the block comes.

/// `words` as a text: no control character but the tab, no blanks at the ends of its lines, no blank lines around it, and a
/// line end at the end. Words that are all blanks are an empty text.
///
/// ```
/// use sorcerer_ide::kernel::words::text_of_words;
/// assert_eq!(text_of_words("\n One. \r\nTwo"), "One.\nTwo\n");
/// assert_eq!(text_of_words(" \n"), "");
/// ```
pub fn text_of_words(words: &str) -> String {
    let lines: Vec<String> = words.trim().lines().map(without_control).collect();
    let text = lines.join("\n");
    match text.trim_matches('\n') {
        "" => String::new(),
        text => format!("{text}\n"),
    }
}

fn without_control(line: &str) -> String {
    let letters = line
        .chars()
        .filter(|letter| *letter == '\t' || !letter.is_control());
    letters.collect::<String>().trim_end().to_string()
}
