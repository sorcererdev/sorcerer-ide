//! The settings in force: what the active layers say of the cursor, of the selections and of what is
//! typed.

use crate::frame::CursorShape;
use crate::keys::mapping::{Covers, Layer, Moves, Rests, Settings, Typed};

/// A value for every setting of a layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InForce {
    pub cursor: CursorShape,
    pub rests: Rests,
    pub selection: Covers,
    pub moves: Moves,
    pub typed: Typed,
}

/// The settings that `active` gives, which are the active layers, the later first. Each setting is
/// that of the first of them to give it, or its first value when none does.
///
/// With `cursor = "bar"` in the later layer, and `cursor = "block"` and `rests = "on_a_character"`
/// in the lower one, the cursor is a bar and rests on a character.
pub fn settings_in_force(active: &[&Layer]) -> InForce {
    InForce {
        cursor: latest(active, |settings| settings.cursor),
        rests: latest(active, |settings| settings.rests),
        selection: latest(active, |settings| settings.selection),
        moves: latest(active, |settings| settings.moves),
        typed: latest(active, |settings| settings.typed),
    }
}

fn latest<T: Default>(active: &[&Layer], setting: impl Fn(&Settings) -> Option<T>) -> T {
    active
        .iter()
        .find_map(|layer| setting(&layer.settings))
        .unwrap_or_default()
}
