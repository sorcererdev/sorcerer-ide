//! Where the core is found from: the repository that holds the folder the view was started in,
//! as the command line finds it.

use std::path::{Component, Path, PathBuf};

use sorcerer_ide::workspace::main::repository_root;

/// The repository the view belongs to: its root, absolute and canonical, and the root folder's
/// name, which the window's title shows. For the root `/work/sorcerer-ide` the repository is
/// `sorcerer-ide`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub root: PathBuf,
    pub repository: String,
}

/// The repository that holds the folder `here`: the nearest of it and the folders above it that
/// holds `.git`. `None` when there is none, or when `here` cannot be read. The core that serves
/// it is the one whose socket the root names.
pub fn find_core(here: &Path) -> Option<Standing> {
    let root = repository_root(&std::fs::canonicalize(here).ok()?)?;
    let repository = root.file_name()?.to_string_lossy().into_owned();
    Some(Standing { root, repository })
}

/// A file as typed in the folder `here`, as a path from the root with `/` between its parts, as
/// the core takes it. Nothing is read from the disk, so a link in the path is not followed. A path
/// that climbs above the root keeps its leading `..` parts, so the core refuses it.
///
/// Standing in `/work/sorcerer-ide/src/platform`, `adapters/fixed_clock.rs` is
/// `src/platform/adapters/fixed_clock.rs`, and `../../../x` is `../x`.
pub fn path_from_the_root(standing: &Standing, here: &Path, typed: &str) -> String {
    let path = resolved_parts(&here.join(typed));
    let root = resolved_parts(&standing.root);
    let shared = root.iter().zip(&path).take_while(|(a, b)| a == b).count();
    let climbs = std::iter::repeat_n("..".to_string(), root.len() - shared);
    climbs
        .chain(path[shared..].iter().cloned())
        .collect::<Vec<_>>()
        .join("/")
}

/// The named parts of an absolute path, with `.` dropped and each `..` removing the part before
/// it.
fn resolved_parts(path: &Path) -> Vec<String> {
    path.components().fold(Vec::new(), |mut parts, component| {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            _ => {}
        }
        parts
    })
}
