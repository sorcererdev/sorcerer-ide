//! Random runs over the tasks: a person gives, stops and forgets them while their programs start, connect, speak, call and
//! end, in any order. Each task ends once and as it should, there are never more than 4 at work, and the slots and the
//! tickets come out even.

mod support;

use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};
use sorcerer_ide::agents::{NotStarted, WhyFailed};
use sorcerer_ide::tasks::commands::forget_task::forget_task;
use sorcerer_ide::tasks::commands::stop_every_task::stop_every_task;
use sorcerer_ide::tasks::commands::stop_task::stop_task;
use sorcerer_ide::tasks::{State, TaskNumber, TasksRefusal, Why};
use sorcerer_ide::workspace::SessionNumber;
use std::sync::Arc;
use support::task_core::{TaskCore, answers, calls, says};

#[derive(Clone, Debug)]
enum Step {
    Give(Start),
    Stop(usize),
    Forget(usize),
    /// A session shows the ticket of the program.
    Connect(usize),
    Say(usize),
    Call(usize),
    CallAnother(usize),
    Answer(usize),
    End(usize),
}

#[derive(Clone, Copy, Debug)]
enum Start {
    Works,
    IsRefused,
    /// The person stops the task before its program has started.
    IsStoppedMeanwhile,
}

fn a_step() -> impl Strategy<Value = Step> {
    let which = || 0..8_usize;
    prop_oneof![
        6 => Just(Step::Give(Start::Works)),
        1 => Just(Step::Give(Start::IsRefused)),
        1 => Just(Step::Give(Start::IsStoppedMeanwhile)),
        2 => which().prop_map(Step::Stop),
        2 => which().prop_map(Step::Forget),
        4 => which().prop_map(Step::Connect),
        2 => which().prop_map(Step::Say),
        3 => which().prop_map(Step::Call),
        1 => which().prop_map(Step::CallAnother),
        3 => which().prop_map(Step::Answer),
        4 => which().prop_map(Step::End),
    ]
}

/// A task as it should be, beside the program that works on it.
struct Expected {
    number: TaskNumber,
    state: State,
    /// What it is once its program is gone, when it was told to stop.
    stopped: Option<State>,
    answered: bool,
    claimed: Option<SessionNumber>,
    forgotten: bool,
}

struct Run {
    core: TaskCore,
    /// One for each program that was started, in their order.
    expected: Vec<Expected>,
    /// How many tasks were given, the refused ones too.
    given: u64,
}

impl Run {
    fn started() -> Run {
        let core = TaskCore::new();
        core.programs.run_on_when_stopped();
        Run {
            core,
            expected: Vec::new(),
            given: 0,
        }
    }

    fn at_work(&self) -> usize {
        let all = self.expected.iter();
        all.filter(|task| !task.state.is_over()).count()
    }

    fn play(&mut self, step: &Step) {
        match step {
            Step::Give(start) => self.gives(*start),
            Step::Stop(which) => self.stops(*which),
            Step::Forget(which) => self.forgets(*which),
            Step::Connect(which) => self.connects(*which),
            Step::Say(which) => self.prints(*which, &says("hm"), |state| state),
            Step::Call(which) => {
                let tool = Some("nodes".to_string());
                self.prints(*which, &calls("mcp__sorcerer__nodes"), |_| State::Working {
                    tool,
                });
            }
            Step::CallAnother(which) => self.calls_another(*which),
            Step::Answer(which) => {
                if let Some((program, task)) = self.one(*which) {
                    task.answered |= !task.state.is_over();
                    self.core.programs.prints(program, answers("done"));
                }
            }
            Step::End(which) => self.ends(*which),
        }
    }

    /// One of the 8 newest programs, counted from the newest.
    fn one(&mut self, which: usize) -> Option<(usize, &mut Expected)> {
        let program = self.expected.len().checked_sub(which + 1)?;
        Some((program, &mut self.expected[program]))
    }

    fn gives(&mut self, start: Start) {
        if self.at_work() == 4 {
            assert_eq!(self.core.try_to_give("x"), Err(TasksRefusal::TooMany));
            return;
        }
        self.given += 1;
        let number = TaskNumber(self.given);
        match start {
            Start::Works => {}
            Start::IsRefused => {
                self.core.programs.refuse_the_next(NotStarted::Failed);
                let refused = self.core.try_to_give("x");
                assert_eq!(refused, Err(NotStarted::Failed.into()));
                return;
            }
            Start::IsStoppedMeanwhile => {
                let tasks = Arc::clone(&self.core.tasks);
                let stop = move || stop_task(&tasks, number).unwrap();
                self.core.programs.while_the_next_starts(stop);
            }
        }
        let is_stopped = matches!(start, Start::IsStoppedMeanwhile);
        let given = self.core.gives("x");
        assert_eq!(given.number, number);
        self.expected.push(Expected {
            number,
            state: given.state,
            stopped: is_stopped.then_some(State::Stopped),
            answered: false,
            claimed: None,
            forgotten: false,
        });
    }

    fn stops(&mut self, which: usize) {
        let Some((_, task)) = self.one(which) else {
            return;
        };
        let is_known = !task.forgotten;
        if is_known && !task.state.is_over() {
            task.state = State::Stopping;
            task.stopped.get_or_insert(State::Stopped);
        }
        let number = task.number;
        assert_eq!(stop_task(&self.core.tasks, number).is_ok(), is_known);
    }

    fn forgets(&mut self, which: usize) {
        let Some((_, task)) = self.one(which) else {
            return;
        };
        let task_number = task.number;
        let expected = if task.forgotten {
            Err(TasksRefusal::NoSuchTask { task: task_number })
        } else if task.state.is_over() {
            Ok(())
        } else {
            Err(TasksRefusal::StillWorking { task: task_number })
        };
        task.forgotten |= expected.is_ok();
        assert_eq!(forget_task(&self.core.tasks, task_number), expected);
    }

    /// The ticket is good while its program runs, for the first session that shows it.
    fn connects(&mut self, which: usize) {
        let Some((program, task)) = self.one(which) else {
            return;
        };
        let is_good = !task.state.is_over() && task.claimed.is_none();
        let session = self.core.connects(program);
        assert_eq!(session.is_some(), is_good);
        let task = &mut self.expected[program];
        task.claimed = task.claimed.or(session);
    }

    fn prints(&mut self, which: usize, line: &str, then: impl FnOnce(State) -> State) {
        if let Some((program, task)) = self.one(which) {
            task.state = match task.state.clone() {
                State::Starting => then(State::Working { tool: None }),
                State::Working { tool } => then(State::Working { tool }),
                stopping_or_over => stopping_or_over,
            };
            self.core.programs.prints(program, line);
        }
    }

    fn calls_another(&mut self, which: usize) {
        if let Some((program, task)) = self.one(which) {
            if !task.state.is_over() {
                let why = Why::OtherTool("Bash".to_string());
                task.state = State::Stopping;
                task.stopped.get_or_insert(State::Failed(why));
            }
            self.core.programs.prints(program, calls("Bash"));
        }
    }

    fn ends(&mut self, which: usize) {
        if let Some((program, _)) = self.one(which) {
            self.core.programs.ends(program);
            self.expect_the_end(program);
        }
    }

    fn expect_the_end(&mut self, program: usize) {
        let task = &mut self.expected[program];
        if task.state.is_over() {
            return;
        }
        let by_itself = match (task.answered, task.claimed) {
            (true, Some(_)) => State::Done,
            (_, None) => State::Failed(Why::NoTools),
            (false, Some(_)) => State::Failed(Why::TheProgram(WhyFailed::NoAnswer)),
        };
        task.state = task.stopped.clone().unwrap_or(by_itself);
    }

    /// What is shown is what is expected: all that run, and the others of the 20 newest that nobody forgot.
    fn check(&mut self) {
        let left = self.expected.iter().filter(|task| !task.forgotten);
        let oldest_kept = left.clone().rev().take(20).last().map(|task| task.number);
        let kept = |task: &&Expected| !task.state.is_over() || Some(task.number) >= oldest_kept;
        let expected: Vec<(TaskNumber, State)> = left
            .filter(kept)
            .map(|task| (task.number, task.state.clone()))
            .collect();
        for task in &mut self.expected {
            task.forgotten |= !expected.iter().any(|(number, _)| *number == task.number);
        }
        let now = self.core.now().into_iter();
        let shown: Vec<_> = now.map(|task| (task.number, task.state)).collect();
        assert_eq!(shown, expected);
    }

    /// Every program ends. Then no ticket is good, no task is at work, and none can be given.
    fn finish(mut self) {
        let sessions: Vec<_> = self.expected.iter().map(|task| task.claimed).collect();
        std::thread::scope(|scope| {
            scope.spawn(|| stop_every_task(&self.core.tasks));
            for program in 0..self.expected.len() {
                self.core.programs.ends(program);
            }
        });
        assert!(self.core.now().iter().all(|task| task.state.is_over()));
        for (program, session) in sessions.iter().enumerate() {
            assert_eq!(self.core.connects(program), None);
            let number = self.expected[program].number;
            let shown = self.core.now().into_iter().find(|it| it.number == number);
            assert!(shown.is_none_or(|task| task.session == *session));
        }
        self.expected.clear();
        assert_eq!(self.core.try_to_give("x"), Err(TasksRefusal::Closing));
    }
}

fn config() -> Config {
    Config {
        rng_seed: RngSeed::Fixed(20_261_230),
        failure_persistence: None,
        ..Config::default()
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn each_task_ends_once_and_the_slots_come_out_even(
        steps in prop::collection::vec(a_step(), 1..120),
    ) {
        let mut run = Run::started();
        for step in &steps {
            run.play(step);
            run.check();
        }
        run.finish();
    }
}
