#![cfg(target_os = "macos")]
//! What a theme is: the colors the window paints in, one palette for a light system and one for a
//! dark one. The themes that come with the window have a file each in `built_in_themes/`.

use gpui::{Hsla, WindowAppearance, black, rgb, white};
use sorcerer_ide_view::color::colors::Color;
use sorcerer_ide_view::frame::CursorShape;

/// A theme: its name, and its colors for a light system and for a dark one. A theme made for one of
/// them only gives the same palette twice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

impl Theme {
    /// The colors for the system's setting: the dark ones for either dark appearance, else the light.
    pub fn palette_for(&self, appearance: WindowAppearance) -> Palette {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => self.dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => self.light,
        }
    }
}

/// Every color the window needs at one moment. What paints takes a palette, and never asks which theme it
/// is of or whether the system is dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Behind everything.
    pub background: Hsla,
    /// The text of a block's header row.
    pub header: Hsla,
    /// Behind a block's header row, over the whole width of the window.
    pub header_band: Hsla,
    /// The same behind the header of the block that the cursor is in. It is stronger, to be found at a glance.
    pub header_band_here: Hsla,
    /// The text of the status row, and other text that is to stand back.
    pub status: Hsla,
    /// Behind what is selected. It differs from `cursor_block`, so that a block cursor at the end of a
    /// selection can be told from it.
    pub selection: Hsla,
    /// Behind each match of what is looked for, over the color behind code.
    pub found: Hsla,
    /// The same behind the match that the cursor is on. It is stronger, to be found at a glance.
    pub found_here: Hsla,
    /// The bar in the margin before a line that an agent wrote and no person has reviewed.
    pub to_review: Hsla,
    /// The cursor as a block. The text it covers is painted over it in its own color, so this is close
    /// to the background.
    pub cursor_block: Hsla,
    /// The cursor as a bar. It covers nothing, so it stands out.
    pub cursor_bar: Hsla,
    /// Behind the list of keys and the list to add from.
    pub key_list: Hsla,
    /// A key's name in the list of keys, and the chosen row of the list to add from.
    pub key_name: Hsla,
    pub code: CodeStyles,
}

impl Palette {
    pub fn cursor(&self, shape: CursorShape) -> Hsla {
        match shape {
            CursorShape::Block => self.cursor_block,
            // Only its edge is painted, which stands out as a bar does.
            CursorShape::Bar | CursorShape::Hollow => self.cursor_bar,
        }
    }

    /// How a stretch of code of `color` looks.
    pub fn style(&self, color: Color) -> CodeStyle {
        match color {
            Color::Plain => self.code.plain,
            Color::Keyword => self.code.keyword,
            Color::Control => self.code.control,
            Color::Myself => self.code.myself,
            Color::Text => self.code.text,
            Color::Escape => self.code.escape,
            Color::Comment => self.code.comment,
            Color::DocComment => self.code.doc_comment,
            Color::Type => self.code.type_name,
            Color::BuiltInType => self.code.built_in_type,
            Color::Variant => self.code.variant,
            Color::Module => self.code.module,
            Color::Definition => self.code.definition,
            Color::TypeDefinition => self.code.type_definition,
            Color::Function => self.code.function,
            Color::Macro => self.code.macro_name,
            Color::Parameter => self.code.parameter,
            Color::Number => self.code.number,
            Color::Constant => self.code.constant,
            Color::Property => self.code.property,
            Color::Label => self.code.label,
            Color::Operator => self.code.operator,
            Color::Punctuation => self.code.punctuation,
            Color::Attribute => self.code.attribute,
            Color::Heading => self.code.heading,
        }
    }

    /// The text of the header of what an agent works at: the color of a key's name, a fifth of the way to black in a light
    /// palette and to white in a dark one. So it is read on [`Palette::at_work_band`], also under the light, in every theme.
    pub fn at_work(&self) -> Hsla {
        let is_dark = self.header_band.l < 0.5;
        let farther_from_the_band = if is_dark { white() } else { black() };
        self.key_name.blend(farther_from_the_band.opacity(0.2))
    }

    /// Behind that header, over the whole width, with the cursor in its block or not: the band of any header with 15 %
    /// of a key's name over it.
    pub fn at_work_band(&self) -> Hsla {
        self.header_band.blend(self.key_name.opacity(0.15))
    }

    /// What the light that goes over that band adds to it where it is brightest.
    pub fn at_work_light(&self) -> Hsla {
        self.key_name.opacity(0.25)
    }
}

/// How each kind of code looks. There is a field for every [`Color`], so a theme that leaves one out does
/// not compile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeStyles {
    pub plain: CodeStyle,
    pub keyword: CodeStyle,
    pub control: CodeStyle,
    pub myself: CodeStyle,
    /// A string of the code, such as `"main"`.
    pub text: CodeStyle,
    pub escape: CodeStyle,
    pub comment: CodeStyle,
    pub doc_comment: CodeStyle,
    pub type_name: CodeStyle,
    pub built_in_type: CodeStyle,
    pub variant: CodeStyle,
    pub module: CodeStyle,
    pub definition: CodeStyle,
    pub type_definition: CodeStyle,
    pub function: CodeStyle,
    pub macro_name: CodeStyle,
    pub parameter: CodeStyle,
    pub number: CodeStyle,
    pub constant: CodeStyle,
    pub property: CodeStyle,
    pub label: CodeStyle,
    pub operator: CodeStyle,
    pub punctuation: CodeStyle,
    pub attribute: CodeStyle,
    pub heading: CodeStyle,
}

/// How one kind of code looks: the color of its letters, and the color behind them. Most themes have
/// nothing behind, and the window's background shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CodeStyle {
    pub letters: Hsla,
    pub behind: Option<Hsla>,
}

impl CodeStyle {
    /// Letters on the window's background: `CodeStyle::letters(0xcf222e)` is red letters.
    pub fn letters(letters: u32) -> CodeStyle {
        CodeStyle {
            letters: color_of(letters),
            behind: None,
        }
    }

    /// Letters on a color of their own: `CodeStyle::on(0xf1ddf1, 0x614c61)` is dark purple letters on
    /// light purple.
    pub fn on(behind: u32, letters: u32) -> CodeStyle {
        CodeStyle {
            letters: color_of(letters),
            behind: Some(color_of(behind)),
        }
    }
}

/// The color written `0xRRGGBB`.
pub fn color_of(hex: u32) -> Hsla {
    rgb(hex).into()
}
