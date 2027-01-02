//! The registry: one entry for each action, with a sentence that says what it does. The key list
//! prints these sentences.

use crate::actions::action::Action;

/// One action as the registry knows it.
///
/// For `count_digit` the name is `count_digit`, the arguments are `<digit>` and the sentence
/// says what a digit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The first word of the action's text form.
    pub name: &'static str,
    /// The arguments it takes, as they are shown: `<target>`, or empty for none.
    pub arguments: &'static str,
    /// A plain sentence ending in a full stop.
    pub sentence: &'static str,
}

const fn entry(name: &'static str, arguments: &'static str, sentence: &'static str) -> Entry {
    Entry {
        name,
        arguments,
        sentence,
    }
}

static REGISTRY: &[Entry] = &[
    entry("move", "<target>", "Moves each cursor to the target."),
    entry(
        "extend",
        "<target>",
        "Moves the head of each selection to the target and keeps the anchor.",
    ),
    entry(
        "select",
        "<object>",
        "Makes each selection the object at its head.",
    ),
    entry(
        "collapse",
        "<end>",
        "Makes each selection empty: at its start, its end or its head, or with `first_line` at the head when that is on a line above the anchor and else at the start of the anchor's line.",
    ),
    entry(
        "operator",
        "<name>",
        "Acts on the selections, or waits for a motion when all are empty, and the rest of its row with it.",
    ),
    entry("copy", "", "Puts the selected text on the clipboard."),
    entry(
        "delete",
        "",
        "Puts the selected text on the clipboard and takes it out, whole lines with their line ends.",
    ),
    entry(
        "change",
        "",
        "Puts the selected text on the clipboard and takes it out, but of whole lines leaves one to type on.",
    ),
    entry(
        "shift_right",
        "",
        "Indents the selected lines, or the cursor's, by a level, or by as many as the count says.",
    ),
    entry(
        "shift_left",
        "",
        "Takes a level of indentation from the selected lines, or as many as the count says.",
    ),
    entry(
        "paste",
        "<place>",
        "Puts the clipboard's text after or before the cursor, as often as the count says, or in place of what is selected, which `after` copies.",
    ),
    entry(
        "register",
        "<character>",
        "Names the clipboard, `+` or `\"`, for the next copy or paste, which uses it anyway.",
    ),
    entry(
        "count_digit",
        "<digit>",
        "Adds a digit to the count that is waiting.",
    ),
    entry(
        "set",
        "<context> <value>",
        "Sets a context that the mapping declared.",
    ),
    entry(
        "cancel",
        "",
        "Drops the keys so far, and the waiting count and operator.",
    ),
    entry("show_keys", "", "Opens or closes the list of keys."),
    entry("hide_keys", "", "Closes the list of keys."),
    entry("ask_action", "", "Opens the prompt for an action."),
    entry(
        "search",
        "",
        "Finds a text as it is typed, and marks all its matches.",
    ),
    entry(
        "search_lines",
        "",
        "Lists the lines with every word that is typed, to go to one.",
    ),
    entry(
        "hide_matches",
        "",
        "Takes away the marks of what was looked for.",
    ),
    entry(
        "insert_text",
        "<text>",
        "Puts text at the cursor, or in the prompt while it is open.",
    ),
    entry(
        "insert_clipboard",
        "",
        "Types the clipboard's text at the cursor, or its first line in the prompt while it is open.",
    ),
    entry(
        "delete_back",
        "",
        "Deletes the character before the cursor, or the line end before it, or in the indentation all back to the stop before.",
    ),
    entry(
        "indent",
        "",
        "Puts blanks at the cursor up to the next stop of the indentation, or a tab where that is of tabs.",
    ),
    entry(
        "break_line",
        "",
        "Ends the line at the cursor and begins a new one, indented as its place calls for.",
    ),
    entry(
        "open_line",
        "<side>",
        "Makes an empty line below or above the cursor's, indented as its place calls for, and goes to it.",
    ),
    entry(
        "undo",
        "",
        "Takes the newest change back, or as many as the count says.",
    ),
    entry(
        "redo",
        "",
        "Makes the change undone last again, or as many as the count says.",
    ),
    entry(
        "repeat",
        "",
        "Makes the last change again at the cursor, with its count or the one that waits.",
    ),
    entry(
        "save",
        "",
        "Writes every file with unsaved edits to the disk, and says what became of each.",
    ),
    entry(
        "save_notes",
        "",
        "Writes what is unsaved of the notes to the disk, and no code that they show.",
    ),
    entry(
        "prompt_accept",
        "",
        "Runs the line in the prompt, or takes the chosen row of the list.",
    ),
    entry(
        "prompt_cancel",
        "",
        "Closes the prompt, or goes back from the nodes of a file to the files.",
    ),
    entry(
        "prompt_delete_back",
        "",
        "Deletes the last character of the prompt, and with none left does as `prompt_cancel`.",
    ),
    entry(
        "add_to_document",
        "",
        "Opens the list of files to add a block from.",
    ),
    entry(
        "find_definition",
        "",
        "Finds a definition of the repository by a few letters, shows it below the cursor and goes to it.",
    ),
    entry(
        "find_file",
        "",
        "Finds a file of the repository by a few letters, shows it below the cursor and goes to it.",
    ),
    entry(
        "find_text",
        "",
        "Finds a text in all files of the repository, shows the place and goes to it.",
    ),
    entry(
        "new_file",
        "",
        "Asks for the path of a new file, makes it below the cursor and goes to it, or shows the one that is there.",
    ),
    entry(
        "remove_from_document",
        "",
        "Takes the block with the cursor out of the document, and leaves its file as it is.",
    ),
    entry(
        "remove_all_from_document",
        "",
        "Takes every block out of the document at once, and leaves the files as they are. One undo brings all back.",
    ),
    entry(
        "whole_file",
        "",
        "Shows the whole file in the place of the block with the cursor, and from a whole file goes back to the blocks of before.",
    ),
    entry(
        "delete_definition",
        "",
        "Asks whether to delete the function, or other definition, at the cursor from its file.",
    ),
    entry(
        "give_task",
        "",
        "Asks what an agent is to do with the selection, or the definition at the cursor, and has it work.",
    ),
    entry(
        "ask_question",
        "",
        "Asks an agent something about the selection, or the definition at the cursor. It changes nothing.",
    ),
    entry(
        "other_buffer",
        "",
        "Goes to the notes, and from the notes to the code. The rest of its row runs there.",
    ),
    entry(
        "both_panes",
        "",
        "Shows the code and the notes side by side, or only the one that has the keys.",
    ),
    entry(
        "to_the_code",
        "",
        "Goes to the code, while it is beside the notes.",
    ),
    entry(
        "to_the_notes",
        "",
        "Goes to the notes, while they are beside the code.",
    ),
    entry(
        "keep_here",
        "",
        "Accepts what agents changed on the lines with the cursor or the selection.",
    ),
    entry(
        "take_back_here",
        "",
        "Rejects what agents changed on the lines with the cursor or the selection: the old lines come back.",
    ),
    entry(
        "first_note",
        "",
        "Makes an empty block for a note in notes that have no block.",
    ),
    entry(
        "insert_note",
        "",
        "Makes an empty block in the notes for a note, below the one with the cursor.",
    ),
    entry(
        "insert_question",
        "",
        "Makes an empty block in the notes for a question to an agent, below the one with the cursor.",
    ),
    entry(
        "insert_task",
        "",
        "Makes an empty block in the notes for a task for an agent, below the one with the cursor.",
    ),
    entry(
        "give_block",
        "",
        "Gives the question or the task with the cursor to an agent. On one that is done it goes to its code.",
    ),
    entry(
        "fold",
        "",
        "Closes the block with the cursor to its header, or opens it again.",
    ),
    entry(
        "move_block",
        "<up or down>",
        "Moves the block with the cursor one place, with the exchange that it is in.",
    ),
    entry(
        "code_of_task",
        "<task>",
        "Goes to the first change to review that the agent of the task with this number made.",
    ),
    entry(
        "show_offered",
        "<block>",
        "Shows the code that an agent offers for the block of the notes with this number.",
    ),
    entry(
        "code_at",
        "<line> of <first>-<last> <file>",
        "Goes to a line of these lines of a file, such as 36 of 35-37 src/a.rs.",
    ),
    entry(
        "answer_yes",
        "",
        "Does what the question asks about. Any other key does not.",
    ),
    entry("choose_next", "", "Chooses the next row of the list."),
    entry("choose_previous", "", "Chooses the row of the list before."),
    entry("place_cursor", "", "Puts the cursor at the pointer."),
    entry(
        "drag_selection",
        "",
        "Extends the selection to the pointer.",
    ),
    entry(
        "scroll_with_wheel",
        "",
        "Moves the window by the rows the wheel turned.",
    ),
    entry(
        "review",
        "",
        "Opens the panel of what agents changed and no person has reviewed.",
    ),
    entry(
        "tree",
        "",
        "Opens the tree of the files and their definitions beside the text.",
    ),
    entry(
        "row",
        "<step>",
        "Goes a row down or up in the panel, to the first or the last one, or moves it by half a window.",
    ),
    entry(
        "history",
        "",
        "Opens the versions of the definition at the cursor, over the document.",
    ),
    entry(
        "open_row",
        "",
        "Shows or hides what is below the row: the lines of a change, or what is in a folder or a file.",
    ),
    entry(
        "accept",
        "",
        "Accepts the change. On a header it asks whether to accept all below it.",
    ),
    entry(
        "reject",
        "",
        "Puts back what was there before. It asks first for a new file, and on a header.",
    ),
    entry(
        "go_to_code",
        "",
        "Closes the panel and goes to the change in the document.",
    ),
    entry(
        "bring_back",
        "",
        "Closes the versions and puts the text of the one at the cursor back in the code, not saved.",
    ),
    entry(
        "read_again",
        "",
        "Shows what is to review now, or reads again what is open in the tree.",
    ),
    entry(
        "stop_task",
        "",
        "Stops the agent of the task at the cursor. What it changed stays, to review.",
    ),
    entry(
        "go_in",
        "",
        "Opens the folder or the file in the tree, or goes to the first row in one that is open.",
    ),
    entry(
        "go_out",
        "",
        "Closes the folder or the file in the tree, or goes to the one that the row is in.",
    ),
    entry(
        "take_row",
        "",
        "Shows the definition or the file of the row in the document, or opens or closes a folder.",
    ),
    entry(
        "toggle_row",
        "",
        "Opens or closes the folder or the file of the row, or puts its definition in the document or takes it out.",
    ),
    entry(
        "row_at_pointer",
        "",
        "Goes to the row of the tree that was clicked.",
    ),
    entry("close_panel", "", "Closes the panel."),
    entry(
        "choose_theme",
        "",
        "Opens the list of color themes, to choose the one that the window is shown in.",
    ),
    entry("quit", "", "Closes the window."),
];

/// Every action, in the order of the design: `registry()[0].name` is `move`.
pub fn registry() -> &'static [Entry] {
    REGISTRY
}

/// The sentence for an action: `sentence_of(&Action::Quit)` is `Closes the window.`
pub fn sentence_of(action: &Action) -> &'static str {
    let text = action.text();
    let name = text.split(' ').next().unwrap_or_default();
    REGISTRY
        .iter()
        .find(|entry| entry.name == name)
        .map(|entry| entry.sentence)
        .unwrap_or_else(|| {
            panic!("the registry has no entry named {name}; a test covers every action")
        })
}
