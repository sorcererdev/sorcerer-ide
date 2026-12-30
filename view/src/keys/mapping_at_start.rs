//! The mapping the view starts with: the person's own, or the built-in one.

use crate::keys::built_in::{built_in, default_mapping};
use crate::keys::mapping::Mapping;
use crate::keys::read_mapping::read_mapping;
use crate::own_file_fault::fault_text;

/// The name of the person's file.
pub const KEYS_FILE: &str = "keys.toml";

/// The mapping that `own`, the text of the person's file, gives, and a notice when it has a fault.
/// It may name a built-in mapping as its parent.
///
/// A file with a fault is set aside whole, so that no half of it is in force: the mapping is the
/// built-in one, and the notice is such as `keys.toml, line 7: no action named moov`. With no file
/// it is the built-in one too, and there is no notice.
pub fn mapping_at_start(own: Option<&str>) -> (Mapping, Option<String>) {
    let Some(text) = own else {
        return (default_mapping(), None);
    };
    match read_mapping(text, &built_in) {
        Ok(mapping) => (mapping, None),
        Err(fault) => {
            let notice = fault_text(KEYS_FILE, fault.line, &fault.text);
            (default_mapping(), Some(notice))
        }
    }
}
