#![cfg(target_os = "macos")]
//! The colors GitHub shows code in, with nothing behind any of it.

use crate::theme::{CodeStyle, CodeStyles, Palette, Theme, color_of};

pub fn theme() -> Theme {
    Theme {
        name: "github",
        light: light(),
        dark: dark(),
    }
}

fn light() -> Palette {
    Palette {
        background: color_of(0xffffff),
        // Darker than the status, so that it is read on both bands.
        header: color_of(0x424a53),
        header_band: color_of(0xeaeef2),
        header_band_here: color_of(0xd0d7de),
        status: color_of(0x57606a),
        selection: color_of(0xe1e4e8),
        found: color_of(0xfff0a0),
        found_here: color_of(0xffd76e),
        to_review: color_of(0xbf8700),
        cursor_block: color_of(0xb6d4fe),
        cursor_bar: color_of(0x0550ae),
        key_list: color_of(0xf3f4f6),
        key_name: color_of(0x0550ae),
        code: code_in(&Hues {
            plain: 0x24292f,
            quiet: 0x57606a,
            comment: 0x6e7781,
            red: 0xcf222e,
            navy: 0x0a3069,
            orange: 0x953800,
            purple: 0x8250df,
            blue: 0x0550ae,
            green: 0x116329,
        }),
    }
}

fn dark() -> Palette {
    Palette {
        background: color_of(0x0d1117),
        // Lighter than the status, so that it is read on both bands.
        header: color_of(0xb1bac4),
        header_band: color_of(0x1c2128),
        header_band_here: color_of(0x30363d),
        status: color_of(0x8b949e),
        selection: color_of(0x30363d),
        found: color_of(0x3b3000),
        found_here: color_of(0x544400),
        to_review: color_of(0xd29922),
        cursor_block: color_of(0x2b5a94),
        cursor_bar: color_of(0x79c0ff),
        key_list: color_of(0x161b22),
        key_name: color_of(0x79c0ff),
        code: code_in(&Hues {
            plain: 0xe6edf3,
            quiet: 0x8b949e,
            comment: 0x8b949e,
            red: 0xff7b72,
            navy: 0xa5d6ff,
            orange: 0xffa657,
            purple: 0xd2a8ff,
            blue: 0x79c0ff,
            green: 0x7ee787,
        }),
    }
}

/// The colors of the letters of code in one palette, written `0xRRGGBB`.
struct Hues {
    plain: u32,
    quiet: u32,
    comment: u32,
    red: u32,
    navy: u32,
    orange: u32,
    purple: u32,
    blue: u32,
    green: u32,
}

/// Which code has which color, the same in light and in dark.
fn code_in(hues: &Hues) -> CodeStyles {
    CodeStyles {
        plain: CodeStyle::letters(hues.plain),
        keyword: CodeStyle::letters(hues.red),
        control: CodeStyle::letters(hues.red),
        myself: CodeStyle::letters(hues.blue),
        text: CodeStyle::letters(hues.navy),
        escape: CodeStyle::letters(hues.green),
        comment: CodeStyle::letters(hues.comment),
        doc_comment: CodeStyle::letters(hues.comment),
        type_name: CodeStyle::letters(hues.orange),
        built_in_type: CodeStyle::letters(hues.blue),
        variant: CodeStyle::letters(hues.blue),
        module: CodeStyle::letters(hues.orange),
        definition: CodeStyle::letters(hues.purple),
        type_definition: CodeStyle::letters(hues.orange),
        function: CodeStyle::letters(hues.purple),
        macro_name: CodeStyle::letters(hues.purple),
        parameter: CodeStyle::letters(hues.orange),
        number: CodeStyle::letters(hues.blue),
        constant: CodeStyle::letters(hues.blue),
        property: CodeStyle::letters(hues.blue),
        label: CodeStyle::letters(hues.red),
        operator: CodeStyle::letters(hues.red),
        punctuation: CodeStyle::letters(hues.quiet),
        attribute: CodeStyle::letters(hues.green),
        heading: CodeStyle::letters(hues.blue),
    }
}
