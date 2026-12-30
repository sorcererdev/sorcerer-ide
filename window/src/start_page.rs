#![cfg(target_os = "macos")]
//! How the start page of an empty document is painted: in which colors, and how far from the left.

use gpui::{Hsla, Pixels, px};
use sorcerer_ide_view::start_page::{StartPage, StartPart};

use crate::shaped_rows::MARGIN;
use crate::theme::Palette;

/// The color of `part`. A bright star has that of a key's name, and a faint one stands back as the status row does.
pub(crate) fn color_of(part: StartPart, palette: &Palette) -> Hsla {
    match part {
        StartPart::BrightStar | StartPart::Key => palette.key_name,
        StartPart::FaintStar => palette.status,
        StartPart::Drawing => palette.header,
        StartPart::Greeting | StartPart::Name => palette.code.plain.letters,
    }
}

/// Where every line of `page` starts, counted from where the text does, so that its widest line is in the middle of a
/// window that is `width` wide. `letter` is the width of one character.
///
/// The 42 letters of 7.8 pixels start 236 pixels from the left edge of a window of 800, which is 228 behind the margin.
/// In a window too narrow for them they start where the text does.
pub(crate) fn left_of_the_page(page: &StartPage, letter: Pixels, width: Pixels) -> Pixels {
    let beside_the_page = width - letter * page.width as f32;
    (beside_the_page / 2. - MARGIN).max(px(0.))
}
