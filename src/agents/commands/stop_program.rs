//! The `stop_program` command of the agents feature: has the program of an agent stop.

use crate::agents::internals::domain::program_said::StopHow;
use crate::agents::main::StartedProgram;

/// The `stop_program` command: `program` stops soon, and this returns before it has. Whoever hears it is told of its end.
/// To ask again is harmless, and so is to ask one that has ended.
pub fn stop_program(program: &StartedProgram, how: StopHow) {
    program.running.stop(how);
}
