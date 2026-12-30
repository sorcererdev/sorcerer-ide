//! Making a new file: the prompt for its path, what the core is asked, and the block that is shown for it.

use crate::actions::action::End;
use crate::actions::row::Ran;
use crate::frame::{Choice, Choices};
use crate::prompt::Prompt;
use crate::view::View;
use crate::view::given_indents::DoneWith;

/// Shown when the line ends with a folder, or is empty.
const NO_NAME: &str = "type the name of the file";

impl View {
    // --- What the keys do ---

    /// Opens the prompt for the path of a new file. It is open at once, so that whatever is typed next is in the line.
    ///
    /// Nothing stays selected, as the cursor goes to another file. An indent that nobody typed after goes out first, and
    /// then this runs again.
    pub(crate) fn ask_for_a_new_file(&mut self) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        self.collapse_selections(End::Head);
        let folder = self.folder_of_the_first_head();
        self.set_prompt(Some(Prompt::for_a_new_file(folder)));
        Ran::GoesOn
    }

    /// `src/a/` with the first head in a block of `src/a/b.rs`. Empty for a file in the root, and with no head.
    fn folder_of_the_first_head(&self) -> String {
        let head = self.first_head();
        let mut blocks = self.blocks().iter();
        let block = head.and_then(|head| blocks.find(|block| block.number == head.block));
        let folder = block.and_then(|block| block.file.rsplit_once('/'));
        folder.map_or(String::new(), |(folder, _)| format!("{folder}/"))
    }

    /// Whether the prompt is open for the path of a new file.
    pub(crate) fn is_naming_a_file(&self) -> bool {
        self.prompt().is_some_and(Prompt::is_for_a_new_file)
    }

    /// Has the file of the line made, which is then shown. The prompt stays open until the core has said that it is, so that
    /// a line is never lost.
    ///
    /// Where the line has no name nothing is asked, and that is said. What was typed behind was for a file that does not
    /// come, and is let go.
    pub(crate) fn make_the_file_that_is_named(&mut self) -> Ran {
        let Some(file) = self.prompt().and_then(path_in_the_line) else {
            self.exchange.let_go_of_the_keys_in_line();
            self.give_notice(NO_NAME.to_string());
            return Ran::GivesUp;
        };
        self.exchange.ask_to_create(file);
        Ran::Pauses
    }

    // --- What the core says ---

    /// The core has made `file`, or had it already. All of it is shown, below the block with the first head, or gone to
    /// where it is shown.
    pub(super) fn show_the_file_that_is_there(&mut self, file: String) {
        let place = self.place_for_a_new_block();
        self.exchange.ask_to_add(file, None, None, place);
    }

    /// What the window shows of the prompt while it is open: what it is for, and above that why there is no file.
    pub(super) fn choices_of_a_new_file(&self) -> Option<Choices> {
        let said = self.said_over_the_prompt().map(Choice::that_says);
        self.is_naming_a_file().then(|| Choices {
            label: "new file: ".to_string(),
            rows: said.into_iter().collect(),
        })
    }
}

/// The path that the line of `prompt` names: `my notes.md` of ` my notes.md `. `None` where it is empty or ends with a
/// folder, such as `src/`.
fn path_in_the_line(prompt: &Prompt) -> Option<String> {
    let path = prompt.line().trim();
    let has_a_name = !path.is_empty() && !path.ends_with('/');
    has_a_name.then(|| path.to_string())
}
