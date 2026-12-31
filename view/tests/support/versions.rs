//! The versions of a definition, made by hand, and what the panel shows of them.

use sorcerer_ide::protocol::messages::{Answer, WireHistory, WireVersion};
use sorcerer_ide_view::frame::Panel;
use sorcerer_ide_view::input::Input;
use sorcerer_ide_view::view::View;

use super::by_hand::answered;

/// 14:05:00 on 2026-12-29, in UTC.
pub const NOW: u64 = 1_798_553_100;

/// The core's word for the text that `fn one` had as its versions were read.
pub const SEEN: &str = "00000000000000000000000000000abc";

/// The version `v3` for the number 3, which put 3 lines in and took 1 out.
pub fn version(number: usize) -> WireVersion {
    WireVersion {
        id: format!("v{number}"),
        at: NOW,
        by: Some("Ann".to_string()),
        how: "saved".to_string(),
        changed: Some((number, 1)),
        was: None,
        guess: false,
        gone: false,
    }
}

/// `fn one` with these versions, the newest first.
pub fn history_of(versions: Vec<WireVersion>) -> WireHistory {
    WireHistory {
        file: "src/a.rs".to_string(),
        name: "one".to_string(),
        kind: "function".to_string(),
        seen: SEEN.to_string(),
        asked_at: NOW,
        now: None,
        versions,
        more: false,
        why: None,
    }
}

pub fn says(history: WireHistory) -> Input {
    answered(Answer::History(Box::new(history)))
}

pub fn panel(view: &View) -> Panel {
    view.frame().panel.expect("a panel is open")
}

pub fn has_the_panel(view: &View) -> bool {
    view.context("panel") == Some("history")
}
