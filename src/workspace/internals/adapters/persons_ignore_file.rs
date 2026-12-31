//! The person's own ignore file, for Git's rules: which file it is, as Git's configuration has it.

use std::path::{Path, PathBuf};

use gix::config::File;
use gix::config::path::interpolate;
use gix::open::Options;
use gix::path::env::{home_dir, var, xdg_config};

/// The ignore file that Git reads beside those of the repository at `root`, whether one is there or not. `None` where there
/// is no home to look in.
///
/// It is the one that the last `core.excludesFile` names, in the system's configuration, the person's, the repository's and
/// that of the working tree, with the files that they include. Without that setting it is `ignore` in `~/.config/git/`. An
/// `Err` says why the configuration cannot be read, or that no repository is here.
///
/// For example: with `excludesFile = "~/my rules"` it is `/home/ann/my rules`, and with `excludesFile = rules` it is `rules`
/// in `root`.
pub fn persons_ignore_file(root: &Path) -> Result<Option<PathBuf>, String> {
    let configuration = configuration_of(root)?;
    let Some(named) = configuration.path("core.excludesFile") else {
        return Ok(xdg_config("ignore", &mut var));
    };
    if named.is_empty() {
        // Git then reads no file, and not the one in the home either. The root is a folder, so it has no rules.
        return Ok(Some(root.to_path_buf()));
    }
    let home = home_dir();
    let read_with = interpolate::Context {
        home_dir: home.as_deref(),
        ..Default::default()
    };
    let named = named.interpolate(read_with);
    let named = named.map_err(|error| format!("core.excludesFile: {error}"))?;
    Ok(Some(root.join(named)))
}

/// Strictly: a file of the configuration that cannot be read may be the one that names the ignore file.
fn configuration_of(root: &Path) -> Result<File, String> {
    let strictly = Options::default().strict_config(true);
    let repository = gix::open_opts(root, strictly).map_err(|error| error.to_string())?;
    Ok(repository.config_snapshot().plumbing().clone())
}
