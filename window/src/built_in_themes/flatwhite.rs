#![cfg(target_os = "macos")]
//! Flatwhite: warm and quiet, with a color behind the few things to find at a glance. Those are strings,
//! numbers, constants, control flow, headings, and functions and types where they are defined. All other
//! code has colored letters.
//!
//! The light background and the colors behind code are those of flatwhite-syntax by Dmitry Biletskyy
//! (<https://github.com/biletskyy/flatwhite-syntax>, MIT). The letters are stronger than in that theme and
//! tell more kinds of code apart, and the dark palette is made here, as that theme is light only.

use crate::theme::{CodeStyle, CodeStyles, Palette, Theme, color_of};

pub fn theme() -> Theme {
    Theme {
        name: "flatwhite",
        light: light(),
        dark: dark(),
    }
}

fn light() -> Palette {
    Palette {
        background: color_of(0xf7f3ee),
        // Darker than the status, so that it is read on both bands.
        header: color_of(0x625744),
        header_band: color_of(0xece5da),
        header_band_here: color_of(0xdccfb8),
        status: color_of(0x85765f),
        selection: color_of(0xdcd3c6),
        found: color_of(0xfbe9a8),
        found_here: color_of(0xffd76e),
        to_review: color_of(0xb5761c),
        cursor_block: color_of(0xd2caff),
        cursor_bar: color_of(0x6a4dff),
        key_list: color_of(0xf1ece4),
        key_name: color_of(0x6243f5),
        code: code_in(&Hues {
            plain: 0x4f4a43,
            quiet: 0x85765f,
            olive: 0x6a6a3a,
            sand: 0x7a5a2b,
            gold: 0x8f5a00,
            coral: 0xa8452f,
            pink: 0xa8386f,
            purple: 0x8a3f9e,
            blue: 0x3a5fa8,
            teal: 0x1d7668,
            on_purple: CodeStyle::on(0xf1ddf1, 0x74307f),
            on_green: CodeStyle::on(0xe2e9c1, 0x4c5a14),
            on_blue: CodeStyle::on(0xdde4f2, 0x2c4d8f),
            on_orange: CodeStyle::on(0xf7e0c3, 0x7a4a00),
            on_teal: CodeStyle::on(0xd3ebe3, 0x10574b),
        }),
    }
}

fn dark() -> Palette {
    Palette {
        background: color_of(0x221f1b),
        // Lighter than the status, so that it is read on both bands.
        header: color_of(0xb8a78e),
        header_band: color_of(0x2e2a24),
        header_band_here: color_of(0x453c2e),
        status: color_of(0x9c8d78),
        selection: color_of(0x4a4237),
        found: color_of(0x3f3a10),
        found_here: color_of(0x524000),
        to_review: color_of(0xc98a2b),
        cursor_block: color_of(0x51449a),
        cursor_bar: color_of(0xa797ff),
        key_list: color_of(0x2c2823),
        key_name: color_of(0xa797ff),
        code: code_in(&Hues {
            plain: 0xd6cdc0,
            quiet: 0x9c8d78,
            olive: 0xb3b58c,
            sand: 0xdcc49a,
            gold: 0xeebb6d,
            coral: 0xe8a08c,
            pink: 0xf09cc6,
            purple: 0xd3a4e6,
            blue: 0x9db8f5,
            teal: 0x7fd1bd,
            on_purple: CodeStyle::on(0x4a304c, 0xf0cdf2),
            on_green: CodeStyle::on(0x383f1f, 0xd5e39a),
            on_blue: CodeStyle::on(0x2d3957, 0xc3d3fb),
            on_orange: CodeStyle::on(0x4b371c, 0xf5d093),
            on_teal: CodeStyle::on(0x1f423b, 0xa9e8d9),
        }),
    }
}

/// The colors that a palette of flatwhite, or of a theme like it, shows code in: letters alone, written
/// `0xRRGGBB`, and letters with a color behind them.
pub(crate) struct Hues {
    pub(crate) plain: u32,
    pub(crate) quiet: u32,
    pub(crate) olive: u32,
    pub(crate) sand: u32,
    pub(crate) gold: u32,
    pub(crate) coral: u32,
    pub(crate) pink: u32,
    pub(crate) purple: u32,
    pub(crate) blue: u32,
    pub(crate) teal: u32,
    pub(crate) on_purple: CodeStyle,
    pub(crate) on_green: CodeStyle,
    pub(crate) on_blue: CodeStyle,
    pub(crate) on_orange: CodeStyle,
    pub(crate) on_teal: CodeStyle,
}

/// Which code has which color, the same in light and in dark, and in each theme that shows code as flatwhite does.
pub(crate) fn code_in(hues: &Hues) -> CodeStyles {
    CodeStyles {
        plain: CodeStyle::letters(hues.plain),
        keyword: CodeStyle::letters(hues.purple),
        control: hues.on_purple,
        myself: CodeStyle::letters(hues.pink),
        text: hues.on_green,
        escape: hues.on_orange,
        comment: CodeStyle::letters(hues.quiet),
        doc_comment: CodeStyle::letters(hues.olive),
        type_name: CodeStyle::letters(hues.gold),
        built_in_type: CodeStyle::letters(hues.gold),
        variant: CodeStyle::letters(hues.teal),
        module: CodeStyle::letters(hues.sand),
        definition: hues.on_blue,
        type_definition: hues.on_orange,
        function: CodeStyle::letters(hues.blue),
        macro_name: CodeStyle::letters(hues.pink),
        parameter: CodeStyle::letters(hues.sand),
        number: hues.on_teal,
        constant: hues.on_teal,
        property: CodeStyle::letters(hues.coral),
        label: CodeStyle::letters(hues.pink),
        operator: CodeStyle::letters(hues.purple),
        punctuation: CodeStyle::letters(hues.quiet),
        attribute: CodeStyle::letters(hues.sand),
        heading: hues.on_purple,
    }
}
