#![cfg(target_os = "macos")]
//! How the start page of an empty document is painted: in which colors, and how far from the left.

use gpui::{Hsla, Pixels, px};
use sorcerer_ide_view::star::Star;
use sorcerer_ide_view::start_page::{StartPage, StartPart};

use crate::shaped_rows::MARGIN;
use crate::theme::Palette;

/// The color of `part`. A bright star has that of a key's name, and a faint one stands back as the status row does.
pub(crate) fn color_of(part: StartPart, palette: &Palette) -> Hsla {
    match part {
        StartPart::BrightStar => color_of_a_star(Star::Bright, palette),
        StartPart::FaintStar => color_of_a_star(Star::Faint, palette),
        StartPart::Key | StartPart::Purpose => palette.key_name,
        StartPart::PurposeAside => palette.status,
        StartPart::Drawing => palette.header,
        StartPart::Greeting | StartPart::Name => palette.code.plain.letters,
    }
}

/// The color of every star, on the start page and anywhere else.
pub(crate) fn color_of_a_star(star: Star, palette: &Palette) -> Hsla {
    match star {
        Star::Bright => palette.key_name,
        Star::Faint => palette.status,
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
