#![cfg(target_os = "macos")]
//! What a theme is: the colours the window paints in, one palette for a light system and one for a
//! dark one. The themes that come with the window have a file each in `built_in_themes/`.

use gpui::{Hsla, WindowAppearance, rgb};
use sorcerer_ide_view::colour::colours::Colour;
use sorcerer_ide_view::frame::CursorShape;

/// A theme: its name, and its colours for a light system and for a dark one. A theme made for one of
/// them only gives the same palette twice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub light: Palette,
    pub dark: Palette,
}

impl Theme {
    /// The colours for the system's setting: the dark ones for either dark appearance, else the light.
    pub fn palette_for(&self, appearance: WindowAppearance) -> Palette {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => self.dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => self.light,
        }
    }
}

/// Every colour the window needs at one moment. What paints takes a palette, and never asks which theme it
/// is of or whether the system is dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Behind everything.
    pub background: Hsla,
    /// The text of a block's header row.
    pub header: Hsla,
    /// The text of the status row, and other text that is to stand back.
    pub status: Hsla,
    /// Behind what is selected. It differs from `cursor_block`, so that a block cursor at the end of a
    /// selection can be told from it.
    pub selection: Hsla,
    /// The cursor as a block. The text it covers is painted over it in its own colour, so this is close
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
            CursorShape::Bar => self.cursor_bar,
        }
    }

    /// How a stretch of code of `colour` looks.
    pub fn style(&self, colour: Colour) -> CodeStyle {
        match colour {
            Colour::Plain => self.code.plain,
            Colour::Keyword => self.code.keyword,
            Colour::Control => self.code.control,
            Colour::Myself => self.code.myself,
            Colour::Text => self.code.text,
            Colour::Escape => self.code.escape,
            Colour::Comment => self.code.comment,
            Colour::DocComment => self.code.doc_comment,
            Colour::Type => self.code.type_name,
            Colour::BuiltInType => self.code.built_in_type,
            Colour::Variant => self.code.variant,
            Colour::Module => self.code.module,
            Colour::Definition => self.code.definition,
            Colour::TypeDefinition => self.code.type_definition,
            Colour::Function => self.code.function,
            Colour::Macro => self.code.macro_name,
            Colour::Parameter => self.code.parameter,
            Colour::Number => self.code.number,
            Colour::Constant => self.code.constant,
            Colour::Property => self.code.property,
            Colour::Label => self.code.label,
            Colour::Operator => self.code.operator,
            Colour::Punctuation => self.code.punctuation,
            Colour::Attribute => self.code.attribute,
            Colour::Heading => self.code.heading,
        }
    }
}

/// How each kind of code looks. There is a field for every [`Colour`], so a theme that leaves one out does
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

/// How one kind of code looks: the colour of its letters, and the colour behind them. Most themes have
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
            letters: colour_of(letters),
            behind: None,
        }
    }

    /// Letters on a colour of their own: `CodeStyle::on(0xf1ddf1, 0x614c61)` is dark purple letters on
    /// light purple.
    pub fn on(behind: u32, letters: u32) -> CodeStyle {
        CodeStyle {
            letters: colour_of(letters),
            behind: Some(colour_of(behind)),
        }
    }
}

/// The colour written `0xRRGGBB`.
pub fn colour_of(hex: u32) -> Hsla {
    rgb(hex).into()
}
