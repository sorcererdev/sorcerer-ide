//! The event of a change, built as a test expects it.

use sorcerer_ide::kernel::edit::Change;
use sorcerer_ide::kernel::kept::Kept;
use sorcerer_ide::kernel::text::Text;
use sorcerer_ide::workspace::{Author, ChangeNumber, Event, FilePath};

/// The `FileChanged` of the change `author` made to `path`, whose text was `old`, by the edits of
/// `change`. `number` counts the file's changes from 1, the first after it was opened.
///
/// With `old` version A and `change` one exact edit that puts `(` in at byte 1,037, it is the event
/// from A to B with that edit and the text of B.
pub fn file_changed(path: &str, old: &str, change: Change, number: u64, author: Author) -> Event {
    let old = Text::new(old);
    let text = Kept::of_change(&old, &change).unwrap().text;
    Event::FileChanged {
        file: FilePath::new(path).unwrap(),
        old: old.version(),
        new: text.version(),
        author,
        number: change_number(number),
        takes_back: None,
        before: old,
        edits: change.edits,
        text,
    }
}

/// `event`, a `FileChanged`, as the one of a change that took back the edit `number` of the same file.
pub fn taking_back(number: u64, mut event: Event) -> Event {
    let Event::FileChanged { takes_back, .. } = &mut event else {
        panic!("not a change: {event:?}");
    };
    *takes_back = Some(change_number(number));
    event
}

fn change_number(number: u64) -> ChangeNumber {
    (1..number).fold(ChangeNumber::FIRST, |latest, _| latest.next())
}
