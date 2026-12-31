//! Giving an agent a task: the prompt for the instruction, the code that it is about, and what the core answers.

use sorcerer_ide::protocol::messages::{
    Answer, Reply, Request, WireAsked, WireBlock, WireBlockChange, WireDefinition, WireRefusal,
    WireTask,
};

use crate::actions::action::{Action, AgentAction};
use crate::actions::row::Ran;
use crate::actions::run::cannot_run_text;
use crate::code_of_a_task::{AboutWhat, CodeOfATask};
use crate::copy::DocumentCopy;
use crate::frame::{Choice, Choices};
use crate::out_of_date::why_out_of_date;
use crate::prompt::{Prompt, WantedOfAnAgent};
use crate::view::View;
use crate::view::given_indents::DoneWith;
use crate::view::the_view::LastTyped;

/// How often the core is asked for one thing while it is still reading the file, or has another text of it.
const MOST_LOOKS: usize = 3;

const CODE_IS_GONE: &str = "the code of this task is gone";

/// Shown when the core answers with something else than the task, which it never does.
const NO_ANSWER_ABOUT_THE_TASK: &str = "the core did not say whether the task was given";

/// What the core is asked about the task whose instruction is in the prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AboutATask {
    /// Which definition its code is in, for the prompt to name it. Nothing waits for that: until it is known the prompt
    /// names the lines.
    WhichDefinition,
    /// To start an agent on it.
    Give,
}

/// A question about the task, and which look it is: 1 for the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AskedAboutATask {
    pub(crate) what: AboutATask,
    pub(crate) look: usize,
}

impl AboutATask {
    pub(crate) fn at_first(self) -> AskedAboutATask {
        AskedAboutATask {
            what: self,
            look: 1,
        }
    }
}

impl AskedAboutATask {
    /// The same once more after `refusal`. `None` where another look would not help: the core has said something of the
    /// task and not of its place, or it was asked often enough.
    fn once_more(self, refusal: &WireRefusal) -> Option<AskedAboutATask> {
        let is_of_the_task = matches!(
            refusal.reason.as_str(),
            "too_many_tasks"
                | "bad_instruction"
                | "bad_message"
                | "program_not_found"
                | "program_not_started"
                | "not_on_this_system"
                | "closing"
        );
        (!is_of_the_task && self.look < MOST_LOOKS).then_some(AskedAboutATask {
            look: self.look + 1,
            ..self
        })
    }
}

impl View {
    // --- The prompt ---

    /// Opens the prompt for the instruction, about what is selected or the definition at the cursor. It is open at once,
    /// so that whatever is typed next is part of the instruction.
    ///
    /// A count is for nothing here and is given up. An indent that nobody typed after goes out first, as the text that a
    /// task is about is the one that a person sees.
    pub(crate) fn ask_for_an_instruction(&mut self, wanted: WantedOfAnAgent) -> Ran {
        if self.take_out_the_indents(DoneWith::All) {
            return Ran::PausesAndRunsAgain;
        }
        self.drop_what_waits();
        let Some(about) = self.what_is_at_hand() else {
            self.give_notice(cannot_run_text(&match wanted {
                WantedOfAnAgent::AChange => Action::GiveTask,
                WantedOfAnAgent::AnAnswer => Action::Agent(AgentAction::AskQuestion),
            }));
            return Ran::GivesUp;
        };
        self.set_prompt(Some(Prompt::for_a_task(wanted, about)));
        Ran::GoesOn
    }

    /// The code at hand, or on the start page none. `None` where nobody can say: the document is not read yet, or no block
    /// has a cursor. Keys that were in line as their block went are about that code, and not about what is at the cursor now.
    fn what_is_at_hand(&self) -> Option<AboutWhat> {
        if self.lets_go_of_edits() && self.block_taken_out_here().is_none() {
            return Some(AboutWhat::CodeThatIsGone);
        }
        let code = self.code_at_hand().map(AboutWhat::ThisCode);
        code.or_else(|| self.shows_the_start_page().then_some(AboutWhat::NoCode))
    }

    /// What the first selection covers in the block that it begins in, or the place of the cursor.
    fn code_at_hand(&self) -> Option<CodeOfATask> {
        let covered = *self.covered().first()?;
        let selected = covered.in_its_first_block(&self.text()).len();
        let start = covered.start.byte;
        let block = self.block_number(covered.start.block)?;
        Some(CodeOfATask::of(block, start..start + selected))
    }

    pub(super) fn block_number(&self, number: u64) -> Option<&WireBlock> {
        self.blocks().iter().find(|block| block.number == number)
    }

    /// Whether the prompt is open for an instruction, and there is something in it to give.
    pub(crate) fn has_an_instruction(&self) -> bool {
        let prompt = self.prompt().filter(|prompt| prompt.is_for_a_task());
        prompt.is_some_and(|prompt| !prompt.line().trim().is_empty())
    }

    /// What the window shows of the prompt of a task: what it is about, and above that why it was not given, or that there
    /// is no core. `None` while no such prompt is open.
    pub(super) fn choices_of_a_task(&self) -> Option<Choices> {
        let prompt = self.prompt()?;
        let label = match prompt.asked()? {
            WantedOfAnAgent::AChange if prompt.is_about_no_code() => "task: ".to_string(),
            WantedOfAnAgent::AChange => format!("task for {}: ", self.code_text(prompt)),
            WantedOfAnAgent::AnAnswer => "question: ".to_string(),
        };
        let said = self.said_over_the_prompt().map(Choice::that_says);
        Some(Choices {
            label,
            rows: said.into_iter().collect(),
        })
    }

    /// What the status row would say but for the prompt, whose line is on it: why the last thing was not done, that there
    /// is no core, or that what was typed last is in doubt. `None` where there is none of that.
    pub(super) fn said_over_the_prompt(&self) -> Option<String> {
        let has_something_to_say =
            self.notice.is_some() || self.core_is_gone() || self.last_typed == LastTyped::IsInDoubt;
        has_something_to_say.then(|| self.status().into_owned())
    }

    fn code_text(&self, prompt: &Prompt) -> String {
        let code = prompt.code_of_the_task();
        let text = code.and_then(|code| Some(code.text(self.block_number(code.block)?)));
        text.unwrap_or_else(|| "code that is gone".to_string())
    }

    // --- Where the code is ---

    /// Others have made `changes`, which the text has now.
    pub(super) fn follow_the_code_of_the_task(&mut self, changes: &[WireBlockChange]) {
        self.change_the_code_of_the_task(|code, blocks| {
            let of_it = changes.iter().filter(|change| change.block == code.block);
            let edits: Vec<_> = of_it.flat_map(|change| change.edits.clone()).collect();
            let block = blocks.iter().find(|block| block.number == code.block)?;
            code.after(&edits, &block.text)
        });
    }

    /// The blocks are others than those of `before`.
    pub(super) fn carry_the_code_of_the_task(&mut self, before: &DocumentCopy) {
        let before = before.blocks();
        if self.opening.awaits_the_document() {
            self.change_the_code_of_the_task(|code, now| code.carried_to_another_core(before, now));
        } else {
            self.change_the_code_of_the_task(|code, now| code.carried(before, now));
        }
    }

    fn change_the_code_of_the_task(
        &mut self,
        changed: impl FnOnce(CodeOfATask, &[WireBlock]) -> Option<CodeOfATask>,
    ) {
        if self.prompt().is_some_and(Prompt::is_for_a_task) {
            let prompt = self.take_prompt();
            let changed =
                prompt.map(|prompt| prompt.with_the_code(|code| changed(code, self.blocks())));
            self.set_prompt(changed);
        }
    }

    // --- What the core is asked ---

    /// Has the core start an agent on the line of the prompt. The prompt stays open until the core has said that it did,
    /// so that no instruction is ever lost. What is pressed meanwhile is for the code.
    pub(crate) fn give_the_task(&mut self) -> Ran {
        match self.request_about_the_task(AboutATask::Give) {
            Ok(request) => {
                let asked = AboutATask::Give.at_first();
                self.exchange.ask_about_a_task(asked, request);
                Ran::Pauses
            }
            Err(why) => {
                self.exchange.let_go_of_the_keys_in_line();
                self.give_notice(why);
                Ran::GivesUp
            }
        }
    }

    /// The request for `what`, about the code where it is now, or why there is none.
    fn request_about_the_task(&self, what: AboutATask) -> Result<Request, String> {
        if let (AboutATask::Give, Some(request)) = (what, self.request_at_no_code()) {
            return Ok(request);
        }
        let prompt = self.prompt();
        let code = prompt.and_then(Prompt::code_of_the_task);
        let its_block = code.and_then(|code| self.block_number(code.block));
        let (Some(prompt), Some(code), Some(block)) = (prompt, code, its_block) else {
            return Err(CODE_IS_GONE.to_string());
        };
        if let Some(why) = why_out_of_date(block) {
            return Err(why.refusal_text(&block.file));
        }
        let document = self.document.copy().name().to_string();
        let version = block.version.clone();
        let (last_change, finding) = (block.last_change, block.finding);
        Ok(match what {
            AboutATask::WhichDefinition => Request::DefinitionAt {
                document,
                block: block.number,
                version,
                last_change,
                finding,
                byte: code.bytes.start,
            },
            AboutATask::Give => {
                let block = block.number;
                let range = (code.bytes.start, code.bytes.end);
                let instruction = prompt.line().to_string();
                match prompt.asked() {
                    Some(WantedOfAnAgent::AnAnswer) => Request::AskQuestion {
                        document,
                        block,
                        version,
                        last_change,
                        finding,
                        range,
                        instruction,
                    },
                    Some(WantedOfAnAgent::AChange) | None => Request::GiveTask {
                        document,
                        block,
                        version,
                        last_change,
                        finding,
                        range,
                        instruction,
                    },
                }
            }
        })
    }

    /// The request to give the instruction of a prompt that was opened on the start page. `None` for any other prompt.
    fn request_at_no_code(&self) -> Option<Request> {
        let prompt = self.prompt().filter(|prompt| prompt.is_about_no_code())?;
        Some(Request::GiveAtNoCode {
            asked: match prompt.asked()? {
                WantedOfAnAgent::AChange => WireAsked::AChange,
                WantedOfAnAgent::AnAnswer => WireAsked::AnAnswer,
            },
            instruction: prompt.line().to_string(),
        })
    }

    /// While the core is still to be asked, the code may move, or go, and the prompt may close. The core is asked about
    /// the code as it is by then. It is asked anew for the definition once the text has changed that it named.
    pub(super) fn ask_about_the_task_as_it_is_now(&mut self) {
        match self.exchange.question_about_a_task() {
            Some(asked) => self.ask_if_there_is_code(asked),
            None if self.is_to_ask_for_the_definition() => {
                self.ask_if_there_is_code(AboutATask::WhichDefinition.at_first());
            }
            None => {}
        }
    }

    /// Whether the core has not named the definition of the code there is now, and nothing else is to be done first.
    fn is_to_ask_for_the_definition(&self) -> bool {
        let code = self.prompt().and_then(Prompt::code_of_the_task);
        let is_free = self.settled() && !self.core_is_gone() && !self.exchange.has_a_line();
        is_free && code.is_some_and(CodeOfATask::is_to_be_asked_about)
    }

    /// Asks for `asked`. Where there is no code to ask about, a task is not given, which is said, and a definition is not
    /// looked for.
    fn ask_if_there_is_code(&mut self, asked: AskedAboutATask) {
        match (self.request_about_the_task(asked.what), asked.what) {
            (Ok(request), _) => self.exchange.ask_about_a_task(asked, request),
            (Err(_), AboutATask::WhichDefinition) => self.exchange.ask_nothing_about_a_task(),
            (Err(why), AboutATask::Give) => self.not_given_saying(why),
        }
    }

    /// Takes the answer to `asked`. A refusal may be of a text that is not there any more, so the document is read before
    /// the next look, but where the core only has not read the file yet.
    pub(super) fn take_the_answer_about_the_task(
        &mut self,
        asked: AskedAboutATask,
        sent: &Request,
        reply: &Reply,
    ) {
        match (asked.what, reply) {
            (AboutATask::WhichDefinition, _) if !self.would_ask_the_same(sent) => {}
            (_, Reply::Refused(refusal)) => self.take_a_refusal_about_the_task(asked, refusal),
            (AboutATask::WhichDefinition, Reply::Ok(Answer::Definition { found })) => {
                self.name_the_definition(found.as_ref());
            }
            (AboutATask::WhichDefinition, Reply::Ok(_)) => self.name_the_definition(None),
            (AboutATask::Give, Reply::Ok(Answer::TaskGiven { task })) => self.has_given(sent, task),
            (AboutATask::Give, Reply::Ok(_)) => {
                self.not_given_saying(NO_ANSWER_ABOUT_THE_TASK.to_string());
            }
        }
    }

    /// Whether `sent`, which asked for a definition, is what the core would be asked now. Otherwise the code has changed
    /// since, or it is that of another prompt, and the answer would name something else.
    fn would_ask_the_same(&self, sent: &Request) -> bool {
        let now = self.request_about_the_task(AboutATask::WhichDefinition);
        now.is_ok_and(|now| now == *sent)
    }

    /// The core has started an agent on `sent`, as `task`. The end of a question is said in the status row, as nothing in the
    /// code shows it.
    fn has_given(&mut self, sent: &Request, task: &WireTask) {
        let is_a_question = matches!(
            sent,
            Request::AskQuestion { .. }
                | Request::GiveAtNoCode {
                    asked: WireAsked::AnAnswer,
                    ..
                }
        );
        if is_a_question {
            self.tasks.await_the_answer_to(task.number);
        }
        self.set_prompt(None);
    }

    /// Looks again, unless a person has asked for something else meanwhile: then the core is asked anew after that.
    fn take_a_refusal_about_the_task(&mut self, asked: AskedAboutATask, refusal: &WireRefusal) {
        match asked.once_more(refusal) {
            Some(AskedAboutATask {
                what: AboutATask::WhichDefinition,
                ..
            }) if self.exchange.wants_something() => {}
            Some(once_more) => {
                if refusal.reason != "not_read_yet" {
                    self.exchange.read_again();
                }
                self.ask_if_there_is_code(once_more);
            }
            None if asked.what == AboutATask::Give => self.not_given_saying(refusal.text.clone()),
            None => self.name_the_definition(None),
        }
    }

    /// Has the prompt name `found`, the definition that the code is in, or none.
    fn name_the_definition(&mut self, found: Option<&WireDefinition>) {
        self.change_the_code_of_the_task(|code, blocks| {
            let block = blocks.iter().find(|block| block.number == code.block)?;
            Some(code.in_the_definition(found, block))
        });
    }

    /// The task is not given: says `why`, with the line still there. The keys in line were pressed for the code, once the
    /// prompt had closed, and are let go: they would go into the line.
    fn not_given_saying(&mut self, why: String) {
        self.exchange.let_go_of_the_keys_in_line();
        self.end_the_row_saying(why);
    }
}
