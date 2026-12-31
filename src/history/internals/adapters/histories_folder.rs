//! The folder in which the histories of all projects are.

use std::path::PathBuf;

use sorcerer_leyline_record::Records;

/// Names another folder than the person's own. Whatever starts the program for a trial sets it: a test, a benchmark, an
/// agent.
const ANOTHER_FOLDER: &str = "SORCERER_HISTORIES";

/// Where the histories are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoriesFolder {
    /// The folder that `SORCERER_HISTORIES` names, or the person's own where that is not set, as
    /// `~/Library/Application Support/leyline/records` on macOS.
    OfTheEnvironment,
    At(PathBuf),
}

impl HistoriesFolder {
    /// The error is a reason for a person to read. A variable that is set and names no folder is one: whoever set it did
    /// not want the person's own.
    pub fn records(&self) -> Result<Records, String> {
        match self {
            HistoriesFolder::At(folder) => Ok(Records::in_folder(folder.clone())),
            HistoriesFolder::OfTheEnvironment => records_of_the_environment(),
        }
    }
}

fn records_of_the_environment() -> Result<Records, String> {
    match std::env::var_os(ANOTHER_FOLDER).map(PathBuf::from) {
        Some(folder) if folder.is_absolute() => Ok(Records::in_folder(folder)),
        Some(_) => Err(format!(
            "{ANOTHER_FOLDER} is set and is not the full path of a folder"
        )),
        None => Records::of_the_user(&|name| std::env::var_os(name))
            .ok_or_else(|| "the environment names no home folder".to_string()),
    }
}
