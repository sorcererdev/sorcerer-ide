//! What an agent offered, as the JSON document store writes it. Any change of its shape needs the next format of that store.

use serde::{Deserialize, Serialize};

use crate::documents::internals::domain::brought::Why;
use crate::documents::internals::domain::offers::Offered;
use crate::kernel::hash::Hash;
use crate::workspace::{FilePath, NodeMark, Rank};

/// A place that was offered. For a whole file it is
/// `{"file":"src/a.rs","lines":[1,38],"by":"task 1  show the clock","why":"reads the time"}`, and for a node it has `node` too.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JsonOffered {
    file: String,
    lines: (usize, usize),
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node: Option<JsonMark>,
    by: String,
    why: String,
}

/// What the node is found again by.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JsonMark {
    kind: String,
    first_line: String,
    hash: String,
    rank_of_the_hash: usize,
    rank_of_the_label: usize,
}

impl JsonOffered {
    pub fn of(offered: &Offered) -> JsonOffered {
        JsonOffered {
            file: offered.file.to_string(),
            lines: offered.lines,
            node: offered.mark.as_ref().map(JsonMark::of),
            by: offered.by.clone(),
            why: offered.why.as_str().to_string(),
        }
    }

    /// The place that this says, or what is wrong with it.
    pub fn kept(self) -> Result<Offered, String> {
        let file = FilePath::new(&self.file)
            .map_err(|_| format!("`{}` is not a path in the repository", self.file))?;
        let (why, _) = Why::read(&self.why).map_err(|refusal| refusal.text())?;
        Ok(Offered {
            file,
            mark: self.node.map(JsonMark::kept).transpose()?,
            lines: self.lines,
            by: self.by,
            why,
        })
    }
}

impl JsonMark {
    fn of(mark: &NodeMark) -> JsonMark {
        JsonMark {
            kind: mark.kind.clone(),
            first_line: mark.first_line.clone(),
            hash: mark.hash.to_string(),
            rank_of_the_hash: mark.rank.of_the_hash,
            rank_of_the_label: mark.rank.of_the_label,
        }
    }

    fn kept(self) -> Result<NodeMark, String> {
        let hash = Hash::from_digits(&self.hash)
            .ok_or_else(|| format!("`{}` is not a hash", self.hash))?;
        Ok(NodeMark {
            kind: self.kind,
            first_line: self.first_line,
            hash,
            rank: Rank {
                of_the_hash: self.rank_of_the_hash,
                of_the_label: self.rank_of_the_label,
            },
        })
    }
}
