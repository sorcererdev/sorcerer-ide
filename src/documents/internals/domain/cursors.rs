//! Which block the cursor of each window is in, as the windows tell.

use std::collections::BTreeMap;

use super::block::BlockNumber;
use super::document_name::DocumentName;
use super::refusal::DocumentsRefusal;

/// One window that shows a document, for as long as it is connected. One that connects again has another number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WindowNumber(u64);

/// Where the cursor of a window is, as far as the window has told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorOfAWindow {
    /// The window has told nothing yet: it has just connected, or it is one from before the windows told.
    NotToldYet,
    /// The window shows no text to have a cursor in.
    InNoBlock,
    In(BlockNumber),
}

/// The windows that show a document now, each with its cursor.
///
/// What is here is what a window told last, so it can be behind: the cursor may be in another block by now, and the word of
/// it on its way. It is kept in no store and told to nobody.
#[derive(Debug, Default)]
pub struct CursorsOfWindows {
    windows: BTreeMap<WindowNumber, WindowOnADocument>,
    /// How many windows were opened since the core started: the number that the next one gets.
    opened: u64,
}

#[derive(Debug)]
struct WindowOnADocument {
    document: DocumentName,
    cursor: CursorOfAWindow,
}

impl CursorsOfWindows {
    /// A window shows `document` from now on, and has not told where its cursor is. It has the number that this gives.
    pub fn open(&mut self, document: DocumentName) -> WindowNumber {
        let window = WindowNumber(self.opened);
        self.opened += 1;
        let cursor = CursorOfAWindow::NotToldYet;
        self.windows
            .insert(window, WindowOnADocument { document, cursor });
        window
    }

    /// `window` is gone, and holds nothing any more.
    pub fn close(&mut self, window: WindowNumber) {
        self.windows.remove(&window);
    }

    /// The cursor of `window`, which shows `document`, is at `cursor`. A window that shows another document, or none, is
    /// refused as `NotShownThere`.
    pub fn note(
        &mut self,
        window: WindowNumber,
        document: &DocumentName,
        cursor: CursorOfAWindow,
    ) -> Result<(), DocumentsRefusal> {
        let on = self.windows.get_mut(&window);
        let shows_it = on.filter(|on| on.document == *document);
        let on = shows_it.ok_or_else(|| DocumentsRefusal::NotShownThere {
            name: document.clone(),
        })?;
        on.cursor = cursor;
        Ok(())
    }

    /// Refuses that an agent takes `block` out of `document`: as `PersonIsIn` where the cursor of a window is in it, and as
    /// `CursorNotKnown` where a window that shows the document has not told where its cursor is. It is not guessed that the
    /// cursor is elsewhere, as the next key would go into other code.
    pub fn let_go_of(
        &self,
        document: &DocumentName,
        block: BlockNumber,
    ) -> Result<(), DocumentsRefusal> {
        let windows = self.windows.values().filter(|on| on.document == *document);
        let cursors: Vec<CursorOfAWindow> = windows.map(|on| on.cursor).collect();
        if cursors.contains(&CursorOfAWindow::In(block)) {
            return Err(DocumentsRefusal::PersonIsIn { block });
        }
        if cursors.contains(&CursorOfAWindow::NotToldYet) {
            return Err(DocumentsRefusal::CursorNotKnown { block });
        }
        Ok(())
    }
}
