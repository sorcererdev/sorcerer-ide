#![cfg(target_os = "macos")]
//! Catppuccin: pastels on a cool white or on a deep blue, with the code shown as flatwhite shows it.
//!
//! The light palette is after Latte and the dark one after Mocha, two flavors of catppuccin
//! (<https://github.com/catppuccin/catppuccin>, MIT). The backgrounds and most of the dark letters are theirs. The light
//! letters are darker than in Latte, to be read, and the colors behind code are made here.

use crate::built_in_themes::flatwhite::{Hues, code_in};
use crate::theme::{CodeStyle, Palette, Theme, color_of};

pub fn theme() -> Theme {
    Theme {
        name: "catppuccin",
        light: light(),
        dark: dark(),
    }
}

fn light() -> Palette {
    Palette {
        background: color_of(0xeff1f5),
        header: color_of(0x4c4f69),
        header_band: color_of(0xe3e6ee),
        header_band_here: color_of(0xccd0da),
        status: color_of(0x696c82),
        selection: color_of(0xd4d8e3),
        found: color_of(0xf7e6a8),
        found_here: color_of(0xf5d174),
        to_review: color_of(0xb36a00),
        cursor_block: color_of(0xcfc6f7),
        cursor_bar: color_of(0x8839ef),
        key_list: color_of(0xe6e9ef),
        key_name: color_of(0x6a2fd0),
        code: code_in(&Hues {
            plain: 0x4c4f69,
            quiet: 0x696c82,
            olive: 0x556b3a,
            sand: 0x7d5a3c,
            gold: 0x8a5a00,
            coral: 0xc03a1c,
            pink: 0xb03a8c,
            purple: 0x7c36d6,
            blue: 0x1c58d8,
            teal: 0x10707a,
            on_purple: CodeStyle::on(0xe8dafa, 0x6a2bc0),
            on_green: CodeStyle::on(0xd8ecd5, 0x2b6a1e),
            on_blue: CodeStyle::on(0xd9e3fb, 0x1a4bb8),
            on_orange: CodeStyle::on(0xfbe3cf, 0x96420a),
            on_teal: CodeStyle::on(0xd0ebec, 0x0c5f68),
        }),
    }
}

fn dark() -> Palette {
    Palette {
        background: color_of(0x1e1e2e),
        header: color_of(0xbac2de),
        header_band: color_of(0x2a2b3d),
        header_band_here: color_of(0x45475a),
        status: color_of(0x9399b2),
        selection: color_of(0x45475a),
        found: color_of(0x45402f),
        found_here: color_of(0x52482a),
        to_review: color_of(0xf9e2af),
        cursor_block: color_of(0x4a4270),
        cursor_bar: color_of(0xcba6f7),
        key_list: color_of(0x181825),
        key_name: color_of(0xcba6f7),
        code: code_in(&Hues {
            plain: 0xcdd6f4,
            quiet: 0x9399b2,
            olive: 0xb3c9a5,
            sand: 0xf2cdcd,
            gold: 0xf9e2af,
            coral: 0xeba0ac,
            pink: 0xf5c2e7,
            purple: 0xcba6f7,
            blue: 0x89b4fa,
            teal: 0x94e2d5,
            on_purple: CodeStyle::on(0x47395f, 0xdcc4fb),
            on_green: CodeStyle::on(0x34483f, 0xb5ebb0),
            on_blue: CodeStyle::on(0x2f4167, 0xaecbfd),
            on_orange: CodeStyle::on(0x51403a, 0xfcc59e),
            on_teal: CodeStyle::on(0x2c4a52, 0xa6ece0),
        }),
    }
}
