//! What an agent said, or a person asked in the code, as it is put into the notes.

/// What was said or asked, as the text of a block: no control character but the tab, no blanks at the ends of its lines, no
/// blank lines around it, and a line end at the end. Words that are all blanks are an empty text.
pub fn text_of_a_block(words: &str) -> String {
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
