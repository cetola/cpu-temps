// SPDX-License-Identifier: MIT
use cursive::theme::{BaseColor, BorderStyle, Color, Effect, PaletteColor, Style, Theme};

// (name in config.ini, label in the settings menu)
pub const THEMES: [(&str, &str); 6] = [
    ("classic", "Classic"),
    ("dark", "Dark mode"),
    ("solarized-dark", "Solarized dark"),
    ("solarized-light", "Solarized light"),
    ("hacker", "1337 haxor"),
    ("amber", "Amber monochrome"),
];

const fn rgb(hex: u32) -> Color {
    Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

struct Colors {
    background: u32,
    view: u32,
    text: u32,
    dim: u32,
    title: u32,
    highlight: u32,
    highlight_text: u32,
}

fn colors(name: &str) -> Option<Colors> {
    let [background, view, text, dim, title, highlight, highlight_text] = match name {
        "dark" => [0x101010, 0x1e1e1e, 0xd4d4d4, 0x808080, 0x6cb6ff, 0x3a6ea5, 0xffffff],
        "solarized-dark" => [0x002b36, 0x073642, 0x93a1a1, 0x586e75, 0x2aa198, 0x268bd2, 0xfdf6e3],
        "solarized-light" => [0xeee8d5, 0xfdf6e3, 0x586e75, 0x93a1a1, 0x2aa198, 0x268bd2, 0xfdf6e3],
        "hacker" => [0x000000, 0x001100, 0x33ff33, 0x1a8c1a, 0x66ff66, 0x33ff33, 0x001100],
        "amber" => [0x000000, 0x140c00, 0xffb000, 0x996a00, 0xffcc44, 0xffb000, 0x140c00],
        _ => return None,
    };
    Some(Colors {
        background,
        view,
        text,
        dim,
        title,
        highlight,
        highlight_text,
    })
}

pub fn exists(name: &str) -> bool {
    THEMES.iter().any(|(n, _)| *n == name)
}

// "classic" is the library's own look, much like nmtui.
pub fn theme(name: &str) -> Theme {
    let mut theme = Theme::default();
    let Some(c) = colors(name) else {
        return theme;
    };
    theme.shadow = false;
    theme.borders = BorderStyle::Simple;
    for (slot, hex) in [
        (PaletteColor::Background, c.background),
        (PaletteColor::Shadow, c.background),
        (PaletteColor::View, c.view),
        (PaletteColor::Primary, c.text),
        (PaletteColor::Secondary, c.dim),
        (PaletteColor::Tertiary, c.dim),
        (PaletteColor::TitlePrimary, c.title),
        (PaletteColor::TitleSecondary, c.title),
        (PaletteColor::Highlight, c.highlight),
        (PaletteColor::HighlightInactive, c.dim),
        (PaletteColor::HighlightText, c.highlight_text),
    ] {
        theme.palette[slot] = rgb(hex);
    }
    theme
}

// How a throttled row stands out. The one-color themes swap foreground and
// background so as not to add a second color.
pub fn alert(name: &str) -> Style {
    match name {
        "hacker" | "amber" => Style::from(Effect::Reverse),
        "dark" => Style::from(rgb(0xff6b6b)),
        "solarized-dark" | "solarized-light" => Style::from(rgb(0xdc322f)),
        _ => Style::from(Color::Dark(BaseColor::Red)),
    }
}
