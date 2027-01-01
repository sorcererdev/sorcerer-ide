#![cfg(target_os = "macos")]
//! Zenburn: muted colors of low contrast on a warm gray, with the code shown as flatwhite shows it.
//!
//! The dark palette is after zenburn by Jani Nurminen (<https://github.com/jnurmine/Zenburn>): its gray, its plain
//! letters and the sand of its keywords are here. The light palette is made here, as that theme is dark only.

use crate::built_in_themes::flatwhite::{Hues, code_in};
use crate::theme::{CodeStyle, Palette, Theme, color_of};

pub fn theme() -> Theme {
    Theme {
        name: "zenburn",
        light: light(),
        dark: dark(),
    }
}

fn light() -> Palette {
    Palette {
        background: color_of(0xf0efe6),
        header: color_of(0x4f5548),
        header_band: color_of(0xe3e2d5),
        header_band_here: color_of(0xcfcfb9),
        status: color_of(0x646c5f),
        selection: color_of(0xd6d5c5),
        found: color_of(0xf2e6a2),
        found_here: color_of(0xecd06c),
        to_review: color_of(0xa8711a),
        cursor_block: color_of(0xc5d6cf),
        cursor_bar: color_of(0x3a7070),
        key_list: color_of(0xe8e7db),
        key_name: color_of(0x2c6262),
        code: code_in(&Hues {
            plain: 0x464a42,
            quiet: 0x646c5f,
            olive: 0x556b47,
            sand: 0x74603a,
            gold: 0x805f0a,
            coral: 0xa04a42,
            pink: 0x9a3f6c,
            purple: 0x80477c,
            blue: 0x35608a,
            teal: 0x256c68,
            on_purple: CodeStyle::on(0xead9e4, 0x6f3767),
            on_green: CodeStyle::on(0xdbe5cc, 0x3f5a30),
            on_blue: CodeStyle::on(0xd5e1ea, 0x294f78),
            on_orange: CodeStyle::on(0xf0dfc4, 0x774613),
            on_teal: CodeStyle::on(0xcfe5e1, 0x185853),
        }),
    }
}

fn dark() -> Palette {
    Palette {
        background: color_of(0x3f3f3f),
        header: color_of(0xe0e0c6),
        header_band: color_of(0x4a4a48),
        header_band_here: color_of(0x5f5f56),
        status: color_of(0xa9b8a4),
        selection: color_of(0x585f5c),
        found: color_of(0x5b5632),
        found_here: color_of(0x6b6028),
        to_review: color_of(0xdfaf8f),
        cursor_block: color_of(0x4b6262),
        cursor_bar: color_of(0xf0dfaf),
        key_list: color_of(0x484846),
        key_name: color_of(0xf0dfaf),
        code: code_in(&Hues {
            plain: 0xdcdccc,
            quiet: 0xa9b8a4,
            olive: 0xb5cfae,
            sand: 0xdfcfaf,
            gold: 0xf0d79a,
            coral: 0xe6b5a3,
            pink: 0xeeb2cf,
            purple: 0xe3b9dd,
            blue: 0xa9cdea,
            teal: 0x93e0e3,
            on_purple: CodeStyle::on(0x5e4a5c, 0xf3cdea),
            on_green: CodeStyle::on(0x4d5b47, 0xcfe6bb),
            on_blue: CodeStyle::on(0x465a6b, 0xc6e0f5),
            on_orange: CodeStyle::on(0x65523f, 0xfad3a5),
            on_teal: CodeStyle::on(0x41605f, 0xb4eeec),
        }),
    }
}
