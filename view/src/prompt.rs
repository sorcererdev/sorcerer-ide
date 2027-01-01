//! The prompt: one line in which a person types the action to run, what narrows the list to add from
//! or that of the document's lines, what finds a definition of the repository, the text to look for, what an agent is
//! to do, or the path of a new file.

use sorcerer_ide::protocol::messages::{WireNodeToAdd, WireWhat};

use crate::actions::action::Action;
use crate::choosing::{Accepted, Choosing};
use crate::code_of_a_task::{AboutWhat, CodeOfATask};
use crate::finding::{Finding, WhatWasFound};
use crate::frame::Choices;
use crate::keys::mapping::Mapping;
use crate::theme_list::{ThemeList, Themes};

/// The line typed so far, without the key that opened the prompt. It is empty to begin with, but for a new file's.
///
/// The line asks for an action, it is looked for in the document, or it narrows a list. A list is
/// open only while the line is, and the row that is chosen is always one that the line leaves. The list of the
/// document's lines follows from the line and the text of the document, and only the one to add from and that of what
/// the repository has are kept here.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    line: String,
    asks_for: AsksFor,
}

/// What a person types the line for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum AsksFor {
    #[default]
    AnAction,
    ABlockToAdd(Choosing),
    /// A definition, a file or a line of the repository, to go to it.
    APlaceInTheRepository(Finding),
    AText,
    /// A line of the document. Its list is no part of the prompt, as it follows from the text of the document.
    ALine,
    /// The color theme for the window to paint in.
    ATheme(ThemeList),
    /// An instruction for an agent, and what it is about.
    ATask(WantedOfAnAgent, AboutWhat),
    /// The path of a file to make.
    ANewFile,
}

/// What the agent of an instruction is to do. That of a question gets only the tools that read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WantedOfAnAgent {
    AChange,
    AnAnswer,
}

impl Prompt {
    /// The prompt whose line narrows `choosing`. Nothing is typed yet.
    pub(crate) fn choosing(choosing: Choosing) -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::ABlockToAdd(choosing),
        }
    }

    /// The prompt whose line finds a definition, a file or a line of the repository. Nothing is typed yet.
    pub(crate) fn to_find(what: WireWhat) -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::APlaceInTheRepository(Finding::of(what)),
        }
    }

    /// The prompt whose line is looked for. Nothing is typed yet.
    pub(crate) fn searching() -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::AText,
        }
    }

    /// The prompt whose line narrows the list of the document's lines. Nothing is typed yet.
    pub(crate) fn listing_lines() -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::ALine,
        }
    }

    /// The prompt whose line narrows the list of `themes`. Nothing is typed yet.
    pub(crate) fn listing_themes(themes: &Themes) -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::ATheme(ThemeList::of(themes)),
        }
    }

    /// The prompt whose line is an instruction for an agent, `about` some code or none. Nothing is typed yet.
    pub(crate) fn for_a_task(asked: WantedOfAnAgent, about: AboutWhat) -> Prompt {
        Prompt {
            line: String::new(),
            asks_for: AsksFor::ATask(asked, about),
        }
    }

    /// The prompt whose line is the path of a new file. It begins with the `folder` that the person is likely to mean.
    pub(crate) fn for_a_new_file(folder: String) -> Prompt {
        Prompt {
            line: folder,
            asks_for: AsksFor::ANewFile,
        }
    }

    pub fn line(&self) -> &str {
        &self.line
    }

    /// What the line is shown after: `:`, or `/` for a text to look for. That of a list is with its rows.
    pub(crate) fn mark(&self) -> &'static str {
        match self.asks_for {
            AsksFor::AnAction => ":",
            AsksFor::AText => "/",
            AsksFor::ABlockToAdd(_)
            | AsksFor::APlaceInTheRepository(_)
            | AsksFor::ALine
            | AsksFor::ATheme(_)
            | AsksFor::ATask(..)
            | AsksFor::ANewFile => "",
        }
    }

    /// The list to add from that the line narrows, or `None` where it asks for something else.
    pub(crate) fn list(&self) -> Option<&Choosing> {
        match &self.asks_for {
            AsksFor::ABlockToAdd(list) => Some(list),
            _ => None,
        }
    }

    /// The line where it is looked for, and `None` where it asks for something else.
    pub(crate) fn text_to_find(&self) -> Option<&str> {
        (self.asks_for == AsksFor::AText).then_some(&self.line)
    }

    /// The line where it narrows the list of the document's lines, and `None` where it asks for something else.
    pub(crate) fn words_of_a_line(&self) -> Option<&str> {
        (self.asks_for == AsksFor::ALine).then_some(&self.line)
    }

    /// Whether the line narrows a list, whichever.
    pub(crate) fn has_a_list(&self) -> bool {
        match self.asks_for {
            AsksFor::ABlockToAdd(_)
            | AsksFor::APlaceInTheRepository(_)
            | AsksFor::ALine
            | AsksFor::ATheme(_) => true,
            AsksFor::AnAction | AsksFor::AText | AsksFor::ATask(..) | AsksFor::ANewFile => false,
        }
    }

    /// The list of what the repository has that the line finds, or `None` where it asks for something else.
    pub(crate) fn finding(&self) -> Option<&Finding> {
        match &self.asks_for {
            AsksFor::APlaceInTheRepository(finding) => Some(finding),
            _ => None,
        }
    }

    /// Whether the core is to be asked for the rows of that list: they are of another line, or may be others by now.
    pub(crate) fn has_rows_due(&self) -> bool {
        self.finding()
            .is_some_and(|finding| finding.is_due_for(&self.line))
    }

    /// Whether the rows of that list are of another line than the one as it is, or none have come.
    pub(crate) fn has_rows_of_another_line(&self) -> bool {
        self.finding()
            .is_some_and(|finding| !finding.is_of(&self.line))
    }

    /// Whether the line is an instruction for an agent.
    pub(crate) fn is_for_a_task(&self) -> bool {
        self.asked().is_some()
    }

    /// Whether its agent is to change something or to answer. `None` where the line is no instruction.
    pub(crate) fn asked(&self) -> Option<WantedOfAnAgent> {
        match self.asks_for {
            AsksFor::ATask(asked, _) => Some(asked),
            _ => None,
        }
    }

    /// Whether the line is the path of a new file.
    pub(crate) fn is_for_a_new_file(&self) -> bool {
        self.asks_for == AsksFor::ANewFile
    }

    /// The code that a task is given for. `None` when it is gone, and where the line asks for something else.
    pub(crate) fn code_of_the_task(&self) -> Option<&CodeOfATask> {
        match &self.asks_for {
            AsksFor::ATask(_, AboutWhat::ThisCode(code)) => Some(code),
            _ => None,
        }
    }

    /// Whether the line is an instruction that was begun where no code was shown.
    pub(crate) fn is_about_no_code(&self) -> bool {
        matches!(self.asks_for, AsksFor::ATask(_, AboutWhat::NoCode))
    }

    /// The prompt with the code of its task as `changed` has it. One for anything else is as it was, and code that is
    /// gone stays so.
    pub(crate) fn with_the_code(
        self,
        changed: impl FnOnce(CodeOfATask) -> Option<CodeOfATask>,
    ) -> Prompt {
        let asks_for = match self.asks_for {
            AsksFor::ATask(asked, AboutWhat::ThisCode(code)) => {
                let code = changed(code).map_or(AboutWhat::CodeThatIsGone, AboutWhat::ThisCode);
                AsksFor::ATask(asked, code)
            }
            other => other,
        };
        Prompt { asks_for, ..self }
    }

    /// The prompt with `text` added at the end of its line: `mo` with `v` is `mov`.
    pub fn with(self, text: &str) -> Prompt {
        let line = format!("{}{}", self.line, self.on_one_line(text));
        self.with_the_line(line)
    }

    /// `text` as the line takes it, which has no line end: `one` of `one\ntwo`. An instruction for an agent is all that was
    /// written, so there it is `one two`.
    fn on_one_line(&self, text: &str) -> String {
        let mut lines = text.split(['\r', '\n']);
        match self.asks_for {
            AsksFor::ATask(..) if text.contains(['\r', '\n']) => {
                let lines = lines.map(str::trim).filter(|line| !line.is_empty());
                lines.collect::<Vec<_>>().join(" ")
            }
            _ => lines.next().unwrap_or_default().to_string(),
        }
    }

    /// The prompt without its last character: `mo` becomes `m`. With an empty line it is
    /// [`Prompt::back`], as there is nothing left to delete but the prompt itself.
    pub fn without_its_last_character(self) -> Option<Prompt> {
        match self.line.char_indices().next_back() {
            None => self.back(),
            Some((last, _)) => {
                let line = self.line[..last].to_string();
                Some(self.with_the_line(line))
            }
        }
    }

    /// The prompt as it was before a file was accepted in its list, with what was typed for the files. `None`
    /// for any other prompt: going back closes it.
    pub fn back(self) -> Option<Prompt> {
        let AsksFor::ABlockToAdd(list) = self.asks_for else {
            return None;
        };
        let (files, line) = list.back()?;
        Some(Prompt {
            line,
            asks_for: AsksFor::ABlockToAdd(files),
        })
    }

    /// The first row that can be is chosen in the list, as the rows are others now.
    fn with_the_line(self, line: String) -> Prompt {
        let with_one_to_add = self.asks_for.with_the_list(|list| list.narrowed_by(&line));
        Prompt {
            asks_for: with_one_to_add.with_the_themes(|themes| themes.narrowed_by(&line)),
            line,
        }
    }

    /// With the next row of its list chosen. One that has no list is as it was.
    pub(crate) fn with_the_next_chosen(self) -> Prompt {
        let with_one_to_add = self.asks_for.with_the_list(Choosing::next);
        Prompt {
            asks_for: with_one_to_add
                .with_the_finding(Finding::next)
                .with_the_themes(ThemeList::next),
            line: self.line,
        }
    }

    /// With the row before chosen.
    pub(crate) fn with_the_previous_chosen(self) -> Prompt {
        let with_one_to_add = self.asks_for.with_the_list(Choosing::previous);
        Prompt {
            asks_for: with_one_to_add
                .with_the_finding(Finding::previous)
                .with_the_themes(ThemeList::previous),
            line: self.line,
        }
    }

    /// With the rows that the core has `found` in its list of what the repository has.
    pub(crate) fn with_what_was_found(self, found: WhatWasFound) -> Prompt {
        Prompt {
            asks_for: self
                .asks_for
                .with_the_finding(|finding| finding.with_rows(found)),
            line: self.line,
        }
    }

    /// With the rows of that list in doubt: the core is asked for them once more.
    pub(crate) fn with_the_rows_in_doubt(self) -> Prompt {
        Prompt {
            asks_for: self.asks_for.with_the_finding(Finding::with_rows_in_doubt),
            line: self.line,
        }
    }

    /// With the `files` that the core has given in its list.
    pub(crate) fn with_files(self, files: Vec<String>) -> Prompt {
        Prompt {
            asks_for: self
                .asks_for
                .with_the_list(|list| list.with_files(&self.line, files)),
            line: self.line,
        }
    }

    /// With the `nodes` of `file` for the rows of its list, and an empty line to narrow them.
    pub(crate) fn with_nodes(self, file: String, nodes: Vec<WireNodeToAdd>) -> Prompt {
        Prompt {
            asks_for: self
                .asks_for
                .with_the_list(|list| list.with_nodes(self.line, file, nodes)),
            line: String::new(),
        }
    }

    /// What the chosen row of its list stands for. `None` where the line asks for something else.
    pub(crate) fn accepted(&self) -> Option<Accepted> {
        match &self.asks_for {
            AsksFor::ABlockToAdd(list) => Some(list.accepted()),
            AsksFor::ATheme(themes) => {
                let chosen = themes.chosen().map(str::to_string);
                Some(chosen.map_or(Accepted::Nothing, Accepted::ATheme))
            }
            _ => None,
        }
    }

    /// What the window shows of its list. `None` where the line asks for something else.
    pub(crate) fn choices(&self) -> Option<Choices> {
        match &self.asks_for {
            AsksFor::ABlockToAdd(list) => Some(list.choices()),
            AsksFor::ATheme(themes) => Some(themes.choices()),
            _ => None,
        }
    }

    /// The theme that is chosen in the list of those. `None` where the line leaves none, or asks for something else.
    pub(crate) fn chosen_theme(&self) -> Option<&str> {
        match &self.asks_for {
            AsksFor::ATheme(themes) => themes.chosen(),
            _ => None,
        }
    }

    /// The action the line asks for. It is the text of an action, such as `move line`, or a short
    /// name of `mapping`: `q` is `quit` with `names.q = "quit"`. A line of nothing but spaces asks
    /// for none.
    ///
    /// The error is a sentence for the person who typed it: `no action named w`.
    pub fn action(&self, mapping: &Mapping) -> Result<Option<Action>, String> {
        // Spaces at the end are kept: in `move to_character  ` the second is the character.
        let line = self.line.trim_start();
        if line.is_empty() {
            return Ok(None);
        }
        let text = mapping.short_name(line.trim_end()).unwrap_or(line);
        Action::of_text(text).map(Some)
    }
}

impl AsksFor {
    /// The same with its list to add from as `changed` has it. What has no such list is as it was.
    fn with_the_list(self, changed: impl FnOnce(Choosing) -> Choosing) -> AsksFor {
        match self {
            AsksFor::ABlockToAdd(list) => AsksFor::ABlockToAdd(changed(list)),
            other => other,
        }
    }

    /// The same with its list of what the repository has as `changed` has it.
    fn with_the_finding(self, changed: impl FnOnce(Finding) -> Finding) -> AsksFor {
        match self {
            AsksFor::APlaceInTheRepository(finding) => {
                AsksFor::APlaceInTheRepository(changed(finding))
            }
            other => other,
        }
    }

    /// The same with its list of themes as `changed` has it.
    fn with_the_themes(self, changed: impl FnOnce(ThemeList) -> ThemeList) -> AsksFor {
        match self {
            AsksFor::ATheme(themes) => AsksFor::ATheme(changed(themes)),
            other => other,
        }
    }
}
