//! The person that Git knows: the committing person port, asked of Git's own configuration.

use std::path::{Path, PathBuf};

use sorcerer_leyline_record::person_of;

use crate::history::internals::domain::change_to_keep::PersonNamed;
use crate::history::internals::ports::committing_person::CommittingPerson;

/// Reads the name and the address as Git does for a commit in this folder: from its variables in the environment, the
/// repository's configuration, the user's and the system's.
#[derive(Debug)]
pub struct GitPerson {
    root: PathBuf,
}

impl GitPerson {
    pub fn of_the_repository_at(root: &Path) -> GitPerson {
        GitPerson {
            root: root.to_path_buf(),
        }
    }
}

impl CommittingPerson for GitPerson {
    fn who_commits(&self) -> Option<PersonNamed> {
        let person = person_of(&self.root)?;
        Some(PersonNamed {
            name: person.name,
            email: person.email,
        })
    }
}
