//! A core that serves agents for as long as a test needs it.

use sorcerer_ide::tool_server::commands::listen_for_sessions::listen_for_sessions;
use sorcerer_ide::tool_server::commands::serve_tools::serve_tools;
use sorcerer_ide::tool_server::commands::stop_serving::stop_serving;
use sorcerer_ide::tool_server::main::{SessionListening, ToolServer};

/// Runs `test` while a core serves `tool_server`'s sessions on another thread, then stops it and
/// checks that `serve_tools` returned `Ok(())`. `test` is given the listening, so it may stop the
/// core itself.
///
/// The core is stopped also when `test` panics, so a failed assertion fails the test rather than
/// leaving it waiting on the core for ever.
pub fn while_serving<T>(tool_server: &ToolServer, test: impl FnOnce(&SessionListening) -> T) -> T {
    let listening = listen_for_sessions(tool_server).unwrap();
    std::thread::scope(|scope| {
        let serving = scope.spawn(|| serve_tools(tool_server, &listening));
        let outcome = {
            let _stopped = StoppedAtTheEnd {
                tool_server,
                listening: &listening,
            };
            test(&listening)
        };
        assert_eq!(serving.join().unwrap(), Ok(()));
        outcome
    })
}

/// Stops the core when it is dropped.
struct StoppedAtTheEnd<'a> {
    tool_server: &'a ToolServer,
    listening: &'a SessionListening,
}

impl Drop for StoppedAtTheEnd<'_> {
    fn drop(&mut self) {
        stop_serving(self.tool_server, self.listening);
    }
}
