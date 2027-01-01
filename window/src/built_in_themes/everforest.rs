#![cfg(target_os = "macos")]
//! Everforest: soft greens on cream or on a dark gray green, with the code shown as flatwhite shows it.
//!
//! The backgrounds and most of the dark letters are those of everforest by Sainnhe Park
//! (<https://github.com/sainnhe/everforest>, MIT). The light letters are darker than in that theme, to be read, and the
//! colors behind code are made here.

use crate::built_in_themes::flatwhite::{Hues, code_in};
use crate::theme::{CodeStyle, Palette, Theme, color_of};

pub fn theme() -> Theme {
    Theme {
        name: "everforest",
        light: light(),
        dark: dark(),
    }
}

fn light() -> Palette {
    Palette {
        background: color_of(0xfdf6e3),
        header: color_of(0x4f5b62),
        header_band: color_of(0xf0ead2),
        header_band_here: color_of(0xdcd8b6),
        status: color_of(0x66736a),
        selection: color_of(0xe0dcc7),
        found: color_of(0xf8e6a0),
        found_here: color_of(0xf5d56b),
        to_review: color_of(0xb07a00),
        cursor_block: color_of(0xc3dfc4),
        cursor_bar: color_of(0x4f7a2c),
        key_list: color_of(0xf4f0d9),
        key_name: color_of(0x3f6b22),
        code: code_in(&Hues {
            plain: 0x4c5a61,
            quiet: 0x66736a,
            olive: 0x5f6d3a,
            sand: 0x7b5f2c,
            gold: 0x8a6000,
            coral: 0xb8432f,
            pink: 0xa83f78,
            purple: 0x8f4699,
            blue: 0x2b6a92,
            teal: 0x23735a,
            on_purple: CodeStyle::on(0xf3dcea, 0x80397a),
            on_green: CodeStyle::on(0xe6edc0, 0x4d5f0c),
            on_blue: CodeStyle::on(0xdcebf0, 0x245a7c),
            on_orange: CodeStyle::on(0xfae3c4, 0x86480c),
            on_teal: CodeStyle::on(0xd5ecdc, 0x17604a),
        }),
    }
}

fn dark() -> Palette {
    Palette {
        background: color_of(0x2d353b),
        header: color_of(0xc9d1bb),
        header_band: color_of(0x384147),
        header_band_here: color_of(0x4a555b),
        status: color_of(0x9da9a0),
        selection: color_of(0x475559),
        found: color_of(0x4a4a2c),
        found_here: color_of(0x5d5426),
        to_review: color_of(0xdbbc7f),
        cursor_block: color_of(0x3f5a48),
        cursor_bar: color_of(0xa7c080),
        key_list: color_of(0x343f44),
        key_name: color_of(0xa7c080),
        code: code_in(&Hues {
            plain: 0xd3c6aa,
            quiet: 0x9da9a0,
            olive: 0xb0bd90,
            sand: 0xd9c4a0,
            gold: 0xdbbc7f,
            coral: 0xec9a87,
            pink: 0xe8a3b8,
            purple: 0xdbaacb,
            blue: 0x8fc4bf,
            teal: 0x8fcb9c,
            on_purple: CodeStyle::on(0x523f50, 0xecc5df),
            on_green: CodeStyle::on(0x425047, 0xc6dc9f),
            on_blue: CodeStyle::on(0x3a515d, 0xa9dbd6),
            on_orange: CodeStyle::on(0x56483a, 0xf0c896),
            on_teal: CodeStyle::on(0x35544e, 0xa5e0b8),
        }),
    }
}
