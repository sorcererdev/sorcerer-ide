//! The parent process adapter: the parent program port of the tool server feature, for the process that runs a bridge.

#[cfg(unix)]
use rustix::event::{PollFd, PollFlags, Timespec, poll};
#[cfg(unix)]
use rustix::process::{Pid, Signal, getppid, kill_process};

use crate::tool_server::internals::ports::parent_program::ParentProgram;

/// The process that started this one, by the number it had when this was made. On Windows, where no core serves, it is
/// nobody.
pub struct ParentProcess {
    #[cfg(unix)]
    noted: Option<Pid>,
}

impl ParentProcess {
    /// Notes who the parent is. It is to be called as this process starts, while that one still runs.
    pub fn noted_now() -> ParentProcess {
        ParentProcess {
            #[cfg(unix)]
            noted: getppid(),
        }
    }
}

impl ParentProgram for ParentProcess {
    /// Sends the end signal. A process whose parent died gets another one, which must never be signaled: the first
    /// process of the system, or one that looks after the person's whole session.
    fn end(&self) {
        #[cfg(unix)]
        if let Some(parent) = self.noted.filter(|parent| is_still_the_one(*parent)) {
            // One that has just ended has no use for it.
            let _ = kill_process(parent, Signal::TERM);
        }
    }
}

/// Whether `noted` is still the parent, and is the program that started this process. That one may have died before it was
/// noted. Its end of our input is closed then.
#[cfg(unix)]
fn is_still_the_one(noted: Pid) -> bool {
    getppid() == Some(noted) && !noted.is_init() && somebody_holds_our_input()
}

/// Whether the other end of standard input is open, seen without reading from it and without waiting.
#[cfg(unix)]
fn somebody_holds_our_input() -> bool {
    let input = std::io::stdin();
    let mut asked = [PollFd::new(&input, PollFlags::IN)];
    match poll(&mut asked, Some(&Timespec::default())) {
        Ok(_) => !asked[0].revents().contains(PollFlags::HUP),
        Err(_) => false,
    }
}
