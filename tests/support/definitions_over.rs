//! The list of the repository in memory over the workspace that a test has built already.

use std::sync::Arc;

use sorcerer_ide::definitions::commands::end_readings::end_readings;
use sorcerer_ide::definitions::main::Definitions;
use sorcerer_ide::workspace::main::Workspace;

/// The list of the core that has this workspace, for a `Protocol` over it. Nothing is read yet.
pub fn definitions_over(workspace: &Arc<Workspace>) -> Arc<Definitions> {
    Arc::new(Definitions::in_memory(Arc::clone(workspace)))
}

/// The same for a tool server of a test that has no thread to read it. The readings have ended, so a tool that asks for
/// one does not wait for ever.
pub fn definitions_nobody_reads(workspace: &Arc<Workspace>) -> Arc<Definitions> {
    let definitions = definitions_over(workspace);
    end_readings(&definitions);
    definitions
}
