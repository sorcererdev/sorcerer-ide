//! The parent process adapter: the parent program port of the tool server feature, for the process that runs a bridge.

#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;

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

/// Whether `noted` is still the parent, and is a program that talks to this process. That one may have died before it was
/// noted. Its end of our input is closed then.
#[cfg(unix)]
fn is_still_the_one(noted: Pid) -> bool {
    getppid() == Some(noted)
        && !noted.is_init()
        && our_input_comes_from_a_program()
        && somebody_holds_our_input()
}

/// Whether standard input is a pipe or a socket, as an agent's program gives its bridge. A terminal, a file and
/// `/dev/null` say nothing of who started this process, which was then a person or a script.
#[cfg(unix)]
fn our_input_comes_from_a_program() -> bool {
    let input = std::io::stdin().as_fd().try_clone_to_owned();
    let about = input.and_then(|input| std::fs::File::from(input).metadata());
    about.is_ok_and(|about| about.file_type().is_fifo() || about.file_type().is_socket())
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
