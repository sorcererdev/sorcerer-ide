#![cfg(target_os = "macos")]
//! The colours the window paints in: one theme for a light system and one for a dark one.

use gpui::{Hsla, WindowAppearance, rgb};
use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_view::frame::CursorShape;

/// The colours of the window, chosen by the system's light or dark setting.
///
/// With the system dark, a keyword such as `use` on line 3 of `fixed_clock.rs` is painted
/// `#ff7b72` on a background of `#0d1117`; with it light, `#cf222e` on `#ffffff`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    /// The theme for the system's setting: dark for either dark appearance, light otherwise.
    pub fn of_appearance(appearance: WindowAppearance) -> Theme {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Theme::Light,
        }
    }

    /// The colour behind the text.
    pub fn background(self) -> Hsla {
        self.pick(0xffffff, 0x0d1117)
    }

    /// The colour of a block's header row.
    pub fn header(self) -> Hsla {
        self.pick(0x57606a, 0x8b949e)
    }

    /// The colour of the status row's text.
    pub fn status(self) -> Hsla {
        self.pick(0x57606a, 0x8b949e)
    }

    /// The colour of the cursor. The text a block covers is painted over it in its own colour, so
    /// a block is close to the background. A bar covers nothing, so it stands out.
    pub fn cursor(self, shape: CursorShape) -> Hsla {
        match shape {
            CursorShape::Block => self.pick(0xb6d4fe, 0x2b5a94),
            CursorShape::Bar => self.pick(0x0550ae, 0x79c0ff),
        }
    }

    /// The colour behind what is selected: a grey, so that a block cursor at the end of a selection
    /// can be told from it.
    pub fn selection(self) -> Hsla {
        self.pick(0xe1e4e8, 0x30363d)
    }

    /// The colour behind the list of keys.
    pub fn key_list(self) -> Hsla {
        self.pick(0xf3f4f6, 0x161b22)
    }

    /// The colour of a key's name in the list of keys.
    pub fn key_name(self) -> Hsla {
        self.pick(0x0550ae, 0x79c0ff)
    }

    /// The colour a stretch of code of `colour` is painted in.
    pub fn colour(self, colour: Colour) -> Hsla {
        match colour {
            Colour::Plain => self.pick(0x24292f, 0xe6edf3),
            Colour::Keyword => self.pick(0xcf222e, 0xff7b72),
            Colour::Text => self.pick(0x0a3069, 0xa5d6ff),
            Colour::Comment => self.pick(0x6e7781, 0x8b949e),
            Colour::Type => self.pick(0x953800, 0xffa657),
            Colour::Function => self.pick(0x8250df, 0xd2a8ff),
            Colour::Number | Colour::Constant => self.pick(0x0550ae, 0x79c0ff),
            Colour::Property => self.pick(0x0550ae, 0x79c0ff),
            Colour::Operator => self.pick(0x24292f, 0xe6edf3),
            Colour::Punctuation => self.pick(0x57606a, 0x8b949e),
            Colour::Attribute => self.pick(0x116329, 0x7ee787),
            Colour::Heading => self.pick(0x0550ae, 0x79c0ff),
        }
    }

    /// `light` in the light theme, `dark` in the dark one, each written `0xRRGGBB`.
    fn pick(self, light: u32, dark: u32) -> Hsla {
        match self {
            Theme::Light => rgb(light).into(),
            Theme::Dark => rgb(dark).into(),
        }
    }
}
