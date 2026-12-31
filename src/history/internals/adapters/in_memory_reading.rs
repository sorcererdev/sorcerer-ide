//! The kept changes in memory, read back as versions: the double of the kept versions port.

use std::sync::Arc;

use crate::history::internals::adapters::in_memory_versions::InMemoryVersions;
use crate::history::internals::adapters::leyline_names::LeylineNames;
use crate::history::internals::domain::change_to_keep::{By, How, ReadyChange, WasThere};
use crate::history::internals::domain::kept_version::{
    Before, CameToBe, DefinitionNamed, GoesOnFrom, KeptVersion, MadeBy, TextOfAVersion, VersionId,
};
use crate::history::internals::domain::not_kept::NotKept;
use crate::history::internals::ports::definition_names::DefinitionNames;
use crate::history::internals::ports::kept_versions::KeptVersions;
use crate::workspace::FilePath;

/// Finds the versions in the changes that the double of the store has, each time anew.
///
/// It is simpler than the real one: a definition is the same one for as long as it has its name in its file. One with
/// another name, or in another file, is new. What the real one makes of those is tested over a real record.
#[derive(Debug, Default)]
pub struct InMemoryReading {
    pub versions: Arc<InMemoryVersions>,
}

/// A version with its text, `None` for a definition that is gone.
struct Told {
    version: KeptVersion,
    text: Option<String>,
}

/// What a change says of its versions.
#[derive(Clone)]
struct Said {
    at: std::time::SystemTime,
    by: MadeBy,
    came: CameToBe,
}

impl KeptVersions for InMemoryReading {
    fn newest(&self, of: &DefinitionNamed, most: usize) -> Result<Vec<KeptVersion>, NotKept> {
        let told = self.told()?;
        let its_own = told.iter().rev().filter(|one| one.version.is == *of);
        let versions: Vec<_> = its_own.map(|one| one.version.clone()).collect();
        if versions.first().is_none_or(|newest| newest.is_gone) {
            return Ok(Vec::new());
        }
        Ok(versions.into_iter().take(most).collect())
    }

    fn version(&self, id: VersionId) -> Result<Option<KeptVersion>, NotKept> {
        let found = self.told()?.into_iter().find(|one| one.version.id == id);
        Ok(found.map(|one| one.version))
    }

    fn text_of(&self, id: VersionId) -> Result<TextOfAVersion, NotKept> {
        let found = self.told()?.into_iter().find(|one| one.version.id == id);
        Ok(found.map_or(TextOfAVersion::NotThere, |one| {
            one.text.map_or(TextOfAVersion::Gone, TextOfAVersion::Text)
        }))
    }
}

impl InMemoryReading {
    /// Every version of every definition, the oldest first.
    fn told(&self) -> Result<Vec<Told>, NotKept> {
        let kept = self.versions.readable()?;
        Ok(kept.iter().fold(Vec::new(), with_a_change))
    }
}

fn with_a_change(so_far: Vec<Told>, ready: &ReadyChange) -> Vec<Told> {
    let said = said_of(ready);
    let first_seen = Said {
        by: MadeBy::NotKnown,
        came: CameToBe::FirstSeen,
        ..said.clone()
    };
    ready.change.files.iter().fold(so_far, |so_far, one| {
        let is_known = so_far.iter().any(|told| told.version.is.file == one.file);
        let (so_far, said) = match &one.before {
            WasThere::Text(before) if !is_known => {
                let before = Some(before.to_string());
                let so_far = with_a_text(so_far, &one.file, before, &first_seen);
                (so_far, &said)
            }
            WasThere::NotKnown if !is_known => (so_far, &first_seen),
            _ => (so_far, &said),
        };
        let after = one.after.as_ref().map(ToString::to_string);
        with_a_text(so_far, &one.file, after, said)
    })
}

/// A version of each definition whose text is another than before, and the end of each that is gone.
fn with_a_text(
    mut so_far: Vec<Told>,
    file: &FilePath,
    text: Option<String>,
    said: &Said,
) -> Vec<Told> {
    let texts: Vec<(String, String)> = text.map_or_else(Vec::new, |text| {
        let cut = LeylineNames.in_parts(file, text);
        let of_a_part = |part: &crate::history::internals::domain::named_parts::NamedPart| {
            (part.name.clone(), cut.text[part.bytes.clone()].to_string())
        };
        cut.parts.iter().map(of_a_part).collect()
    });
    let had: Vec<String> = so_far
        .iter()
        .filter(|told| told.version.is.file == *file)
        .map(|told| told.version.is.name.clone())
        .collect();
    let is_gone = |name: &String| !texts.iter().any(|(there, _)| there == name);
    let gone: Vec<_> = had.iter().filter(|name| is_gone(name)).cloned().collect();
    let gone = gone.into_iter().map(|name| (name, None));
    let there = texts.into_iter().map(|(name, text)| (name, Some(text)));
    for (name, text) in there.chain(gone) {
        let is = DefinitionNamed {
            file: file.clone(),
            name,
        };
        let last = so_far.iter().rev().find(|told| told.version.is == is);
        let had = last.and_then(|last| last.text.clone());
        if had != text {
            let from = last.map(|last| GoesOnFrom {
                id: last.version.id,
                was: is.clone(),
                is_a_guess: false,
            });
            so_far.push(told(so_far.len(), is, text, from, said));
        }
    }
    so_far
}

/// The first version has the id 1, the next one 2, and so on.
fn told(
    before: usize,
    is: DefinitionNamed,
    text: Option<String>,
    from: Option<GoesOnFrom>,
    said: &Said,
) -> Told {
    let mut id = [0; 32];
    id[24..].copy_from_slice(&(before as u64 + 1).to_be_bytes());
    let version = KeptVersion {
        id: VersionId::new(id),
        is,
        is_gone: text.is_none(),
        at: said.at,
        by: said.by.clone(),
        came: said.came,
        before: from.map_or(Before::Nothing, Before::Version),
    };
    Told { version, text }
}

fn said_of(ready: &ReadyChange) -> Said {
    let person = ready.person.as_ref().map(|person| person.name.clone());
    let by = match (&ready.change.by, person) {
        (By::ThePerson, Some(name)) => MadeBy::Person { name },
        (By::Agent(agent), _) => MadeBy::Agent {
            program: agent.program.clone(),
        },
        (By::ThePerson | By::Nobody, _) => MadeBy::NotKnown,
    };
    let came = match ready.change.how {
        How::Saved => CameToBe::Saved,
        How::BuiltOn => CameToBe::BuiltOn,
        How::BroughtBack(_) => CameToBe::BroughtBack,
        How::ByAnAgent => CameToBe::ByAnAgent,
        How::OnTheDisk => CameToBe::FoundOnTheDisk,
    };
    Said {
        at: ready.change.at,
        by,
        came,
    }
}
