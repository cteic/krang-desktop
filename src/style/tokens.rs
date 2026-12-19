//! The colour tokens for dark and light, and the choice between them.

use std::sync::atomic::{AtomicUsize, Ordering};

use iced::theme::palette::{Extended, Pair};
use iced::theme::{self, Palette};
use iced::{Color, Theme};

use crate::shell::prefs::Paint;

use super::foundry_tokens::{Rgb, theme_krang_dark as fd, theme_krang_light as fl};

const fn hex(value: u32) -> Color {
    Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// A Foundry colour role as an Iced colour, usable in a `const`.
const fn rgb(color: Rgb) -> Color {
    Color::from_rgb8(color.0, color.1, color.2)
}

impl From<Rgb> for Color {
    fn from(color: Rgb) -> Self {
        rgb(color)
    }
}

/// What a terminal draws with. The 16 colours are the ANSI set in order:
/// black, red, green, yellow, blue, magenta, cyan, white, then the bright
/// eight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Terminal {
    pub foreground: Color,
    /// Behind the text of the focused terminal. Cells a program leaves at
    /// the default background are not painted, so the pane shows through.
    pub background: Color,
    /// Behind the text of a terminal that is not focused.
    pub background_idle: Color,
    pub cursor: Color,
    pub selection: Color,
    pub ansi: [Color; 16],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tokens {
    /// Behind everything: the window and the tab rail.
    pub bg: Color,
    /// A pane that is not focused, and wells inside the focused one.
    pub recess: Color,
    /// The focused pane and anything that floats above the window.
    pub paper: Color,
    /// Lines, and the quiet selection in a list. Muted text is never drawn
    /// on it: in light mode that pair is 4.26:1.
    pub line: Color,
    /// Text.
    pub ink: Color,
    /// Text that is not the point: metadata, placeholders.
    pub muted: Color,
    /// The focused pane's status line, the chosen row, links.
    pub accent: Color,
    /// Text on the accent colour.
    pub accent_ink: Color,
    /// A quiet accent: a notice that needs an answer.
    pub accent_soft: Color,
    pub ok: Color,
    pub ok_soft: Color,
    pub bad: Color,
    pub bad_soft: Color,
    /// Something is waiting on the person.
    pub wait: Color,
    /// Dims the window behind an overlay panel.
    pub scrim: Color,
    /// The soft shadow under the focused pane and overlay panels.
    pub shadow: Color,
    pub terminal: Terminal,
}

/// A block of code in a chat is dark in both modes, so one set of syntax
/// colours reads on it. These are the Base16 Ocean background and text.
pub const CODE_SURFACE: Color = hex(0x2b303b);
pub const CODE_HEAD: Color = hex(0x343d46);
pub const CODE_INK: Color = hex(0xc0c5ce);
pub const CODE_MUTED: Color = hex(0xa7adba);

const DARK_RECESS: Color = hex(0x17151b);
const DARK_PAPER: Color = rgb(fd::SURFACE);
const DARK_INK: Color = rgb(fd::TEXT);
const DARK_MUTED: Color = rgb(fd::TEXT_MUTED);
const DARK_ACCENT: Color = rgb(fd::PRIMARY);
const DARK_OK: Color = rgb(fd::SUCCESS_TEXT);
const DARK_BAD: Color = rgb(fd::DANGER_TEXT);
const DARK_WAIT: Color = rgb(fd::WARNING_TEXT);

pub const DARK: Tokens = Tokens {
    bg: rgb(fd::BG),
    recess: DARK_RECESS,
    paper: DARK_PAPER,
    line: rgb(fd::BORDER),
    ink: DARK_INK,
    muted: DARK_MUTED,
    accent: DARK_ACCENT,
    accent_ink: rgb(fd::ON_PRIMARY),
    accent_soft: rgb(fd::SECONDARY),
    ok: DARK_OK,
    ok_soft: rgb(fd::SUCCESS_BG),
    bad: DARK_BAD,
    bad_soft: rgb(fd::DANGER_BG),
    wait: DARK_WAIT,
    scrim: Color::from_rgba8(15, 14, 18, 0.45),
    shadow: Color::from_rgba8(0, 0, 0, 0.45),
    terminal: Terminal {
        foreground: DARK_INK,
        background: DARK_PAPER,
        background_idle: DARK_RECESS,
        cursor: DARK_INK,
        // The accent at 30% over paper.
        selection: hex(0x5e4359),
        ansi: [
            hex(0x4a4455),
            DARK_BAD,
            DARK_OK,
            DARK_WAIT,
            hex(0x9db4ff),
            DARK_ACCENT,
            hex(0x6fd0d6),
            DARK_INK,
            DARK_MUTED,
            hex(0xffb9af),
            hex(0xa5e6bd),
            hex(0xf2d590),
            hex(0xbccbff),
            hex(0xf7bfe1),
            hex(0x9be0e5),
            hex(0xffffff),
        ],
    },
};

const LIGHT_RECESS: Color = hex(0xeff0f2);
const LIGHT_PAPER: Color = rgb(fl::SURFACE);
const LIGHT_INK: Color = rgb(fl::TEXT);
const LIGHT_MUTED: Color = rgb(fl::TEXT_MUTED);
const LIGHT_ACCENT: Color = rgb(fl::PRIMARY);
const LIGHT_OK: Color = rgb(fl::SUCCESS_TEXT);
const LIGHT_BAD: Color = rgb(fl::DANGER_TEXT);
const LIGHT_WAIT: Color = rgb(fl::WARNING_TEXT);

pub const LIGHT: Tokens = Tokens {
    bg: rgb(fl::BG),
    recess: LIGHT_RECESS,
    paper: LIGHT_PAPER,
    line: rgb(fl::BORDER),
    ink: LIGHT_INK,
    muted: LIGHT_MUTED,
    accent: LIGHT_ACCENT,
    accent_ink: rgb(fl::ON_PRIMARY),
    accent_soft: rgb(fl::SECONDARY),
    ok: LIGHT_OK,
    ok_soft: rgb(fl::SUCCESS_BG),
    bad: LIGHT_BAD,
    bad_soft: rgb(fl::DANGER_BG),
    wait: LIGHT_WAIT,
    scrim: Color::from_rgba8(15, 14, 18, 0.14),
    shadow: Color::from_rgba8(28, 26, 32, 0.14),
    terminal: Terminal {
        foreground: LIGHT_INK,
        background: LIGHT_PAPER,
        background_idle: LIGHT_RECESS,
        cursor: LIGHT_INK,
        // The accent at 30% over paper.
        selection: hex(0xd9bacc),
        // "White" is a grey here: programs print it as plain text, and it
        // has to read on a light background.
        ansi: [
            LIGHT_INK,
            LIGHT_BAD,
            LIGHT_OK,
            LIGHT_WAIT,
            hex(0x2a4fc0),
            LIGHT_ACCENT,
            hex(0x0b6a78),
            LIGHT_MUTED,
            hex(0x6c6875),
            hex(0xc22b1f),
            hex(0x1e7a43),
            hex(0x8a6200),
            hex(0x3a5fd6),
            hex(0xa02a74),
            hex(0x0c7482),
            hex(0x3d3a45),
        ],
    },
};

/// Another family on the same ground rules: the surfaces, the lines and the
/// accent change, and what a colour means (done, failed, waiting) does not.
struct Shades {
    bg: u32,
    recess: u32,
    paper: u32,
    line: u32,
    ink: u32,
    muted: u32,
    accent: u32,
    accent_ink: u32,
    accent_soft: u32,
    selection: u32,
}

const fn shaded(base: Tokens, shades: Shades) -> Tokens {
    let mut tokens = base;
    tokens.bg = hex(shades.bg);
    tokens.recess = hex(shades.recess);
    tokens.paper = hex(shades.paper);
    tokens.line = hex(shades.line);
    tokens.ink = hex(shades.ink);
    tokens.muted = hex(shades.muted);
    tokens.accent = hex(shades.accent);
    tokens.accent_ink = hex(shades.accent_ink);
    tokens.accent_soft = hex(shades.accent_soft);
    tokens.terminal.foreground = tokens.ink;
    tokens.terminal.background = tokens.paper;
    tokens.terminal.background_idle = tokens.recess;
    tokens.terminal.cursor = tokens.ink;
    tokens.terminal.selection = hex(shades.selection);
    tokens
}

const GRAPHITE_DARK: Tokens = shaded(
    DARK,
    Shades {
        bg: 0x141414,
        recess: 0x1a1a1a,
        paper: 0x212121,
        line: 0x383838,
        ink: 0xececec,
        muted: 0xa3a3a3,
        accent: 0x8ab8ff,
        accent_ink: 0x0a1c36,
        accent_soft: 0x1e2c40,
        selection: 0x37485f,
    },
);

const GRAPHITE_LIGHT: Tokens = shaded(
    LIGHT,
    Shades {
        bg: 0xececec,
        recess: 0xf4f4f4,
        paper: 0xffffff,
        line: 0xd6d6d6,
        ink: 0x1b1b1b,
        muted: 0x5e5e5e,
        accent: 0x1f5bb5,
        accent_ink: 0xffffff,
        accent_soft: 0xe3ecfa,
        selection: 0xbccde9,
    },
);

const MIDNIGHT_DARK: Tokens = shaded(
    DARK,
    Shades {
        bg: 0x000000,
        recess: 0x0c0c0d,
        paper: 0x141416,
        line: 0x2c2c30,
        ink: 0xe9e9ec,
        muted: 0x98989f,
        accent: 0x7ea6ff,
        accent_ink: 0x05122e,
        accent_soft: 0x16213c,
        selection: 0x2b3c63,
    },
);

const MIDNIGHT_LIGHT: Tokens = shaded(
    LIGHT,
    Shades {
        bg: 0xf1f1f3,
        recess: 0xf8f8f9,
        paper: 0xffffff,
        line: 0xdadade,
        ink: 0x101014,
        muted: 0x5c5c66,
        accent: 0x2750c4,
        accent_ink: 0xffffff,
        accent_soft: 0xe6ecfc,
        selection: 0xc2d0f5,
    },
);

const CLAY_DARK: Tokens = shaded(
    DARK,
    Shades {
        bg: 0x1a1917,
        recess: 0x201f1c,
        paper: 0x282724,
        line: 0x403e39,
        ink: 0xf1eee6,
        muted: 0xaba69b,
        accent: 0xe9a27f,
        accent_ink: 0x33160a,
        accent_soft: 0x40291f,
        selection: 0x624c3f,
    },
);

const CLAY_LIGHT: Tokens = shaded(
    LIGHT,
    Shades {
        bg: 0xebe8e0,
        recess: 0xf3f1ea,
        paper: 0xfcfbf8,
        line: 0xd8d4c9,
        ink: 0x23211d,
        muted: 0x615d54,
        accent: 0x964221,
        accent_ink: 0xffffff,
        accent_soft: 0xf7e7df,
        selection: 0xdec3b7,
    },
);

const EVERY: [(Paint, &Tokens, &Tokens); 4] = [
    (Paint::Krang, &DARK, &LIGHT),
    (Paint::Midnight, &MIDNIGHT_DARK, &MIDNIGHT_LIGHT),
    (Paint::Graphite, &GRAPHITE_DARK, &GRAPHITE_LIGHT),
    (Paint::Clay, &CLAY_DARK, &CLAY_LIGHT),
];

/// The family in use. The window has one at a time, and every style asks
/// for its colours through [`tokens`], so it is kept in one place.
static PAINT: AtomicUsize = AtomicUsize::new(0);

pub fn set_paint(paint: Paint) {
    let at = EVERY.iter().position(|(known, _, _)| *known == paint);
    PAINT.store(at.unwrap_or(0), Ordering::Relaxed);
}

/// One family's colours, whether or not it is in use, for a sample of it.
pub fn of(paint: Paint, mode: Mode) -> &'static Tokens {
    let (_, dark, light) = EVERY
        .iter()
        .find(|(known, _, _)| *known == paint)
        .unwrap_or(&EVERY[0]);
    match mode {
        Mode::Dark => dark,
        Mode::Light => light,
    }
}

fn painted() -> (Paint, &'static Tokens, &'static Tokens) {
    EVERY[PAINT.load(Ordering::Relaxed) % EVERY.len()]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Dark,
    Light,
}

impl Mode {
    /// `light` or `dark`, as written in `KRANG_THEME`.
    pub fn from_setting(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Some(Mode::Light),
            "dark" => Some(Mode::Dark),
            _ => None,
        }
    }

    /// The mode `KRANG_THEME` fixes, if it names one.
    pub fn from_env() -> Option<Self> {
        Self::from_setting(&std::env::var("KRANG_THEME").ok()?)
    }

    /// A setting wins; without one the system's appearance decides, and
    /// dark is used when the system does not say.
    pub fn choose(setting: Option<Mode>, system: theme::Mode) -> Self {
        setting.unwrap_or(match system {
            theme::Mode::Light => Mode::Light,
            theme::Mode::Dark | theme::Mode::None => Mode::Dark,
        })
    }

    pub fn tokens(self) -> &'static Tokens {
        let (_, dark, light) = painted();
        match self {
            Mode::Dark => dark,
            Mode::Light => light,
        }
    }

    pub fn name(self) -> &'static str {
        match (painted().0, self) {
            (Paint::Krang, Mode::Dark) => "Krang Dark",
            (Paint::Krang, Mode::Light) => "Krang Light",
            (Paint::Midnight, Mode::Dark) => "Midnight Dark",
            (Paint::Midnight, Mode::Light) => "Midnight Light",
            (Paint::Graphite, Mode::Dark) => "Graphite Dark",
            (Paint::Graphite, Mode::Light) => "Graphite Light",
            (Paint::Clay, Mode::Dark) => "Clay Dark",
            (Paint::Clay, Mode::Light) => "Clay Light",
        }
    }

    /// The iced theme for the mode. Widgets with no style of their own,
    /// such as the tables, task boxes and quotes of rendered Markdown, draw
    /// from its palette, so the palette's steps are set from the tokens
    /// instead of left to iced, which tints them.
    pub fn theme(self) -> Theme {
        let tokens = *self.tokens();
        Theme::custom_with_fn(
            self.name(),
            Palette {
                background: tokens.paper,
                text: tokens.ink,
                primary: tokens.accent,
                success: tokens.ok,
                warning: tokens.wait,
                danger: tokens.bad,
            },
            move |palette| {
                let mut extended = Extended::generate(palette);
                let step = |color: Color| Pair {
                    color,
                    text: tokens.ink,
                };
                extended.background.weakest = step(mix(tokens.paper, tokens.recess, 0.5));
                extended.background.weaker = step(tokens.recess);
                extended.background.weak = step(mix(tokens.recess, tokens.line, 0.5));
                extended.background.neutral = step(tokens.line);
                extended.background.strong = step(tokens.line);
                extended.background.stronger = step(mix(tokens.line, tokens.muted, 0.2));
                extended.background.strongest = step(mix(tokens.line, tokens.muted, 0.35));
                let accent = Pair {
                    color: tokens.accent,
                    text: tokens.accent_ink,
                };
                extended.primary.base = accent;
                extended.primary.strong = accent;
                extended.primary.weak = step(tokens.accent_soft);
                extended.secondary.base = step(tokens.line);
                extended.secondary.weak = step(tokens.recess);
                extended.secondary.strong = step(mix(tokens.line, tokens.muted, 0.35));
                extended
            },
        )
    }
}

/// A colour between two others: `amount` of `b` over `a`.
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * amount,
        g: a.g + (b.g - a.g) * amount,
        b: a.b + (b.b - a.b) * amount,
        a: 1.0,
    }
}

/// A colour that reads as text on a background: the colour itself when it
/// already has `ratio` contrast, or else moved toward `ink` until it does.
/// Syntax colours come from fixed sets made for other backgrounds.
pub fn readable(color: Color, background: Color, ink: Color, ratio: f32) -> Color {
    let mut result = Color { a: 1.0, ..color };
    for _ in 0..12 {
        if contrast(result, background) >= ratio {
            break;
        }
        result = mix(result, ink, 0.2);
    }
    result
}

/// The tokens a theme was built from.
pub fn tokens(theme: &Theme) -> &'static Tokens {
    match theme.extended_palette().is_dark {
        true => Mode::Dark.tokens(),
        false => Mode::Light.tokens(),
    }
}

fn luminance(color: Color) -> f32 {
    let channel = |value: f32| {
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// The WCAG contrast ratio of two opaque colours, from 1 to 21.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The dark and the light tokens of every colour family.
    pub fn families() -> Vec<Tokens> {
        let both = |(_, dark, light): &(Paint, &Tokens, &Tokens)| [**dark, **light];
        EVERY.iter().flat_map(both).collect()
    }

    /// The least contrast for normal text in WCAG 2 level AA.
    const TEXT: f32 = 4.5;

    #[test]
    fn code_text_reads_on_the_code_surface() {
        for ink in [CODE_INK, CODE_MUTED] {
            assert!(contrast(ink, CODE_SURFACE) >= 4.5);
            assert!(contrast(ink, CODE_HEAD) >= 4.5);
        }
    }

    #[test]
    fn contrast_matches_known_ratios() {
        assert!((contrast(Color::BLACK, Color::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color::WHITE, Color::WHITE) - 1.0).abs() < 0.01);
        assert_eq!(
            contrast(DARK.ink, DARK.bg),
            contrast(DARK.bg, DARK.ink),
            "the order of the two colours does not matter"
        );
        // #767676 on white is the textbook 4.54:1.
        assert!((contrast(hex(0x767676), Color::WHITE) - 4.54).abs() < 0.01);
    }

    #[test]
    fn a_setting_wins_and_dark_is_the_fallback() {
        assert_eq!(Mode::from_setting("light"), Some(Mode::Light));
        assert_eq!(Mode::from_setting(" DARK "), Some(Mode::Dark));
        assert_eq!(Mode::from_setting("system"), None);
        assert_eq!(Mode::from_setting(""), None);
        assert_eq!(Mode::choose(None, theme::Mode::Light), Mode::Light);
        assert_eq!(Mode::choose(None, theme::Mode::Dark), Mode::Dark);
        assert_eq!(Mode::choose(None, theme::Mode::None), Mode::Dark);
        assert_eq!(
            Mode::choose(Some(Mode::Dark), theme::Mode::Light),
            Mode::Dark
        );
        assert_eq!(
            Mode::choose(Some(Mode::Light), theme::Mode::Dark),
            Mode::Light
        );
    }

    #[test]
    fn a_colour_too_faint_to_read_is_moved_toward_the_ink() {
        for tokens in EVERY.iter().flat_map(|(_, dark, light)| [*dark, *light]) {
            // Already readable: left alone.
            assert_eq!(
                readable(tokens.accent, tokens.paper, tokens.ink, TEXT),
                tokens.accent
            );
            // The line colour is far too faint for text.
            let fixed = readable(tokens.line, tokens.paper, tokens.ink, TEXT);
            assert_ne!(fixed, tokens.line);
            assert!(contrast(fixed, tokens.paper) >= TEXT);
        }
    }

    #[test]
    fn the_theme_palette_is_built_from_the_tokens() {
        for mode in [Mode::Dark, Mode::Light] {
            let (theme, tokens) = (mode.theme(), mode.tokens());
            let extended = theme.extended_palette();
            assert_eq!(extended.background.base.color, tokens.paper);
            assert_eq!(extended.background.strong.color, tokens.line);
            assert_eq!(extended.primary.base.color, tokens.accent);
            assert_eq!(extended.primary.base.text, tokens.accent_ink);
            assert_eq!(extended.is_dark, mode == Mode::Dark);
        }
    }

    #[test]
    fn a_theme_leads_back_to_its_tokens() {
        assert_eq!(tokens(&Mode::Dark.theme()), &DARK);
        assert_eq!(tokens(&Mode::Light.theme()), &LIGHT);
    }

    #[test]
    fn text_reads_on_every_background_it_is_drawn_on() {
        for tokens in EVERY.iter().flat_map(|(_, dark, light)| [*dark, *light]) {
            let inks = [
                tokens.ink,
                tokens.muted,
                tokens.accent,
                tokens.ok,
                tokens.bad,
                tokens.wait,
            ];
            for background in [tokens.bg, tokens.recess, tokens.paper] {
                for ink in inks {
                    assert!(
                        contrast(ink, background) >= TEXT,
                        "{ink:?} on {background:?}"
                    );
                }
            }
            assert!(contrast(tokens.accent_ink, tokens.accent) >= TEXT);
            assert!(contrast(tokens.paper, tokens.ink) >= TEXT);
            assert!(contrast(tokens.ink, tokens.line) >= TEXT);
            assert!(contrast(tokens.ink, tokens.accent_soft) >= TEXT);
            assert!(contrast(tokens.ink, tokens.bad_soft) >= TEXT);
            assert!(contrast(tokens.bad, tokens.bad_soft) >= TEXT);
            assert!(contrast(tokens.ink, tokens.ok_soft) >= TEXT);
            assert!(contrast(tokens.ok, tokens.ok_soft) >= TEXT);
        }
    }

    #[test]
    fn terminal_colours_read_on_both_terminal_backgrounds() {
        for tokens in EVERY.iter().flat_map(|(_, dark, light)| [*dark, *light]) {
            let terminal = &tokens.terminal;
            assert!(contrast(terminal.foreground, terminal.selection) >= TEXT);
            for background in [terminal.background, terminal.background_idle] {
                assert!(contrast(terminal.foreground, background) >= TEXT);
                assert!(contrast(terminal.cursor, background) >= TEXT);
                for (index, color) in terminal.ansi.iter().enumerate() {
                    // Black on a dark background is a background colour,
                    // not text: it stays dark, as in every dark scheme.
                    if index == 0 && contrast(tokens.bg, Color::BLACK) < 2.0 {
                        continue;
                    }
                    assert!(contrast(*color, background) >= TEXT, "ansi {index}");
                }
            }
        }
    }

    /// The Krang paint before its colours came from Foundry. Moving them
    /// must not change one: (name, now, before).
    #[test]
    fn the_krang_paint_keeps_its_colours() {
        let pins = |t: &Tokens| {
            [
                ("bg", t.bg),
                ("recess", t.recess),
                ("paper", t.paper),
                ("line", t.line),
                ("ink", t.ink),
                ("muted", t.muted),
                ("accent", t.accent),
                ("accent_ink", t.accent_ink),
                ("accent_soft", t.accent_soft),
                ("ok", t.ok),
                ("ok_soft", t.ok_soft),
                ("bad", t.bad),
                ("bad_soft", t.bad_soft),
                ("wait", t.wait),
            ]
        };
        let dark = [
            0x0f0e12, 0x17151b, 0x201d26, 0x37323f, 0xece8f1, 0xa39cae, 0xf09bd0, 0x2a0a1d,
            0x3a1f30, 0x7fd6a0, 0x173022, 0xff9a8d, 0x3a1b18, 0xe6bf6a,
        ];
        let light = [
            0xe6e7ea, 0xeff0f2, 0xfcfcfb, 0xd3d4d9, 0x1c1a20, 0x625e6a, 0x86205f, 0xffffff,
            0xf6e4ef, 0x24703f, 0xe3f3e8, 0xad2318, 0xfbe9e6, 0x7a5600,
        ];
        for (tokens, before) in [(&DARK, dark), (&LIGHT, light)] {
            for ((name, now), old) in pins(tokens).into_iter().zip(before) {
                assert_eq!(now, hex(old), "{name}");
            }
            let terminal = &tokens.terminal;
            assert_eq!(terminal.foreground, tokens.ink);
            assert_eq!(terminal.background, tokens.paper);
            assert_eq!(terminal.background_idle, tokens.recess);
            assert_eq!(terminal.cursor, tokens.ink);
        }
        assert_eq!(DARK.terminal.ansi[1], hex(0xff9a8d));
        assert_eq!(DARK.terminal.ansi[2], hex(0x7fd6a0));
        assert_eq!(DARK.terminal.ansi[3], hex(0xe6bf6a));
        assert_eq!(DARK.terminal.ansi[5], hex(0xf09bd0));
        assert_eq!(LIGHT.terminal.ansi[0], hex(0x1c1a20));
        assert_eq!(LIGHT.terminal.ansi[5], hex(0x86205f));
        assert_eq!(LIGHT.terminal.ansi[7], hex(0x625e6a));
    }

    /// A control boundary needs 3:1 against the page in WCAG 2.
    #[test]
    fn the_strong_border_stands_out_from_the_page() {
        use super::super::foundry_tokens::{theme_krang_dark as fd, theme_krang_light as fl};
        let pairs = [
            (fd::BORDER_STRONG, fd::BG),
            (fd::BORDER_STRONG, fd::SURFACE),
            (fl::BORDER_STRONG, fl::BG),
            (fl::BORDER_STRONG, fl::SURFACE),
        ];
        for (border, page) in pairs {
            assert!(contrast(border.into(), page.into()) >= 3.0);
        }
    }
}
