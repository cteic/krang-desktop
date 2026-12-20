//! The look of the shell: every colour, size, space and font in one place.
//!
//! The view code names roles (a tab, a title bar, a list row) and never a
//! colour or a size, so a different visual direction is a change to this
//! module and nothing else. `tokens` holds the values and the theme choice,
//! `widget` holds one style per role and the few shared pieces of chrome.

pub mod calendar;
pub mod chart;
pub mod diff;
#[allow(dead_code)]
mod foundry_tokens;
pub mod tokens;
pub mod widget;

pub use tokens::{Mode, Terminal, Tokens, contrast, mix, readable, set_paint, tokens};
pub use widget::*;

use std::sync::{Arc, OnceLock};

use iced::advanced::graphics::text::cosmic_text::fontdb;
use iced::font::{Family, Weight};
use iced::{Font, Pixels};

/// Text sizes in pixels. Six steps and no others: 11, 12, 13, 15, 17, 22.
/// Whole numbers only, so a glyph is never scaled to a half pixel on a
/// screen with one pixel a point. See `docs/design-system.md`.
pub mod size {
    /// Controls and the names in the rail.
    pub const BODY: f32 = 13.0;
    /// Rows: the panes listed under a tab, results, properties.
    pub const LABEL: f32 = 13.0;
    /// Metadata: status lines, counts, shortcut hints.
    pub const META: f32 = 12.0;
    /// What an agent wrote and what the person asked: text to be read.
    pub const PROSE: f32 = 15.0;
    /// What the person asked.
    pub const ASK: f32 = PROSE;
    /// The query typed into an overlay panel.
    pub const QUERY: f32 = 17.0;
    /// Headings in rendered Markdown, largest first. The third is the size
    /// of the prose and differs from it by weight.
    pub const TITLE: f32 = 22.0;
    pub const SUBTITLE: f32 = 17.0;
    pub const HEADING: f32 = 15.0;
    /// Terminal cells and code.
    pub const MONO: f32 = 13.0;
    /// A glyph that stands in for an icon.
    pub const GLYPH: f32 = 15.0;
    /// An icon beside a name or alone in a control.
    pub const ICON: f32 = 14.0;
    /// The one figure a panel is about.
    pub const FIGURE: f32 = 22.0;
    /// The tag for a file's kind, small beside the name it marks.
    pub const TAG: f32 = 11.0;
}

/// Line heights, as a multiple of the text size. Text that names none gets
/// 1.3 from iced, which suits a single line of a label.
pub mod leading {
    /// A glyph centred in a square control.
    pub const GLYPH: f32 = 1.0;
    /// A line that is set large, such as a heading.
    pub const DISPLAY: f32 = 1.35;
    /// Paragraphs: 24 pixels a line at the prose size.
    pub const PROSE: f32 = 1.6;
    /// Terminal rows, set open so long output is easy to follow by eye.
    pub const TERMINAL: f32 = 1.5;
}

/// The spacing scale in pixels. Padding and gaps come from these steps.
pub mod space {
    pub const NONE: f32 = 0.0;
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const S: f32 = 6.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 10.0;
    pub const XL: f32 = 14.0;
    pub const XXL: f32 = 18.0;
    pub const HUGE: f32 = 22.0;
}

/// Corner radii in pixels. A thing inside another has the smaller radius.
pub mod radius {
    /// Inline code.
    pub const XS: f32 = 4.0;
    /// A row in a list.
    pub const S: f32 = 6.0;
    /// A tab, a well, a button, an input, a chosen row in an overlay panel.
    pub const M: f32 = 8.0;
    /// A pane, a block of code.
    pub const L: f32 = 10.0;
    /// An overlay panel, the card a message is written in, what was asked.
    pub const XL: f32 = 12.0;
    /// A pill.
    pub const FULL: f32 = 999.0;
}

/// Fixed measures of the chrome in pixels.
pub mod measure {
    /// A hairline between two parts of one surface.
    pub const LINE: f32 = 1.0;
    /// The outline of a control or an overlay panel. A whole pixel: a line
    /// of 1.5 is drawn as one sharp pixel and one grey one at one pixel a
    /// point.
    pub const OUTLINE: f32 = 1.0;
    /// The rail of tabs on the left, until the person sets its width.
    pub const RAIL: f32 = crate::shell::prefs::RAIL;
    /// The strip between the rail and the panes that is dragged to size it.
    pub const RAIL_GRIP: f32 = 8.0;
    /// Below this window width the rail becomes a bar across the top.
    pub const NARROW: f32 = 900.0;
    /// The line beside the panes listed under a tab, and beside steps.
    pub const GUIDE: f32 = 2.0;
    /// The bar that marks what the person asked, and the current pane.
    pub const MARK: f32 = 4.0;
    /// A square control in a status line.
    pub const CONTROL: f32 = 20.0;
    /// The box of a drawn icon.
    pub const ICON_WIDTH: f32 = 12.0;
    pub const ICON_HEIGHT: f32 = 10.0;
    /// The marker in front of a step an agent took.
    pub const DOT: f32 = 10.0;
    /// A row in the file tree, which is drawn a window at a time.
    pub const ROW: f32 = 28.0;
    pub const SCROLLBAR: f32 = 8.0;
    pub const SCROLLER: f32 = 4.0;
    /// The line drawn on a divider while the pointer is on it.
    pub const SPLIT_GRIP: f32 = 3.0;
    /// How far from a divider a drag may start.
    pub const SPLIT_LEEWAY: f32 = 10.0;
    /// The marker in front of a name in the files pane: an arrow for a
    /// folder, a short tag for a file's kind.
    pub const FILE_MARK: f32 = 26.0;
    /// The letter at the end of a row that says what git has seen change.
    pub const CHANGE_MARK: f32 = 12.0;
    /// One level of indent in the file tree.
    pub const INDENT: f32 = 18.0;
    /// The widest a page of settings or figures is set.
    pub const PAGE: f32 = 860.0;
    /// The bar across the top, with the window's own buttons at its start.
    pub const BAR: f32 = 36.0;
    pub const TRAFFIC_LIGHTS: f32 = 76.0;
    pub const BAR_CONTROL: f32 = 28.0;
    /// The strip of icons at the far left of a wide window.
    pub const STRIP: f32 = 40.0;
    /// The bar along the bottom, and the meter of one agent in it.
    pub const FOOT: f32 = 28.0;
    pub const METER: f32 = 44.0;
    /// What the top bar keeps for its right end, and the most a tab takes.
    pub const BAR_END: f32 = 330.0;
    pub const PROJECT_TAB: f32 = 180.0;
    /// The panels that open from the right end of the top bar.
    pub const DRAWER: f32 = 320.0;
    pub const SIDEBAR: f32 = 184.0;
    /// From this width a notes pane has its list beside the note.
    pub const NOTES_BESIDE: f32 = 440.0;
    /// From this width the calendar's date and its buttons share a line.
    pub const DATE_LINE: f32 = 400.0;
    /// Under this height the calendar's notes scroll with the day.
    pub const CALENDAR_SHORT: f32 = 460.0;
    /// The same column with a project's documents, whose names run longer.
    pub const DOCUMENTS: f32 = 216.0;
    pub const PROPERTY_KEY: f32 = 88.0;
    /// From this width a pane sets a second column beside its list.
    pub const TWO_COLUMNS: f32 = 880.0;
    /// Below this width a row's actions go under it, not at its end.
    pub const TIGHT: f32 = 560.0;
    /// That second column.
    pub const ASIDE: f32 = 320.0;
    /// The widest a list of rows gets, so a row's end stays near its start.
    pub const LIST: f32 = 960.0;
    /// The box that ticks a row off.
    pub const TICK: f32 = 16.0;
    /// The field that picks one project of several.
    pub const PICKER: f32 = 168.0;
    /// One hour on the day's timeline, so a quarter of an hour is 12.
    pub const HOUR: f32 = 48.0;
    /// The least height of a block on the timeline: one line of `META`.
    pub const BLOCK: f32 = 18.0;
    /// The column of hour names beside the timeline.
    pub const HOUR_NAME: f32 = 44.0;
    /// The least width that shows a week: seven columns and the hours.
    pub const WEEK: f32 = 720.0;
    /// The widest a column of prose gets.
    pub const READING: f32 = 660.0;
    /// The widest box the person's own message takes in that column.
    pub const SAID: f32 = 550.0;
    pub const PALETTE: f32 = 520.0;
    pub const SWITCHER: f32 = 520.0;
    pub const COMPLETION: f32 = 300.0;
    /// How far from the top of the window an overlay panel opens.
    pub const OVERLAY_TOP: f32 = 96.0;
    pub const COMPOSER_MAX: f32 = 160.0;
    /// The tallest a permission request's text gets before it scrolls.
    pub const PERMIT_MAX: f32 = 220.0;
    /// The field a tab's name is typed in, in the bar of a narrow window.
    pub const TAB_NAME: f32 = 180.0;
    /// The soft shadow: how far it falls and how far it spreads.
    pub const SHADOW_DROP: f32 = 6.0;
    pub const SHADOW_BLUR: f32 = 24.0;
    /// The longest a tab title and a status line's context may be.
    pub const TAB_TITLE_CHARS: usize = 22;
    pub const CONTEXT_CHARS: usize = 80;
    /// A project's folder in the switcher, clipped from its start.
    pub const PROJECT_PATH_CHARS: usize = 44;
}

/// The typefaces the app carries, so text looks the same on every Mac:
/// Inter for text and JetBrains Mono for data. Both are under the SIL Open
/// Font License, Version 1.1: see `assets/fonts`.
///
/// Each face is listed with the heavier weights it also answers to. The
/// text stack leaves a family unless one of its faces has exactly the
/// weight asked for, and then draws the first exact match it finds
/// elsewhere, which on macOS is Menlo Bold. So bold (700) is given to the
/// semibold face, and the one italic stands in for the heavier italics.
const BUNDLED: &[(&[u8], &[u16])] = &[
    (include_bytes!("../../assets/fonts/Inter-Regular.ttf"), &[]),
    (include_bytes!("../../assets/fonts/Inter-Medium.ttf"), &[]),
    (include_bytes!("../../assets/fonts/KrangIcons.ttf"), &[]),
    (
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
        &[700],
    ),
    (
        include_bytes!("../../assets/fonts/Inter-Italic.ttf"),
        &[500, 600, 700],
    ),
    (
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
        &[],
    ),
    (
        include_bytes!("../../assets/fonts/JetBrainsMono-SemiBold.ttf"),
        &[700],
    ),
    (
        include_bytes!("../../assets/fonts/JetBrainsMono-Italic.ttf"),
        &[600, 700],
    ),
];

/// Font families, tried in order. The first one found is used: the bundled
/// face, then fonts macOS ships in case the bundled one fails to load.
///
/// The system font (SF Pro) is not in these lists. The font database lists
/// it as one variable face named "System Font", and the text stack sets
/// only its weight, never its optical size, so its small sizes come out
/// with the spacing of a display cut.
pub const UI_FAMILIES: &[&str] = &["Inter", "Helvetica Neue", "Helvetica"];
pub const MONO_FAMILIES: &[&str] = &["JetBrains Mono", "Menlo", "Monaco"];

#[derive(Debug, Clone, Copy)]
struct Families {
    ui: Family,
    mono: Family,
}

/// Loads the bundled faces, picks the first family found from each list and
/// makes the pair the system's answer to "sans-serif" and "monospace" too,
/// so text a widget styles on its own, such as bold in highlighted source,
/// matches the rest.
fn installed() -> Families {
    let generic = Families {
        ui: Family::SansSerif,
        mono: Family::Monospace,
    };
    let Ok(mut system) = iced::advanced::graphics::text::font_system().write() else {
        return generic;
    };
    let database = system.raw().db_mut();
    for (bytes, also) in BUNDLED {
        let source = fontdb::Source::Binary(Arc::new(bytes.to_vec()));
        for id in database.load_font_source(source) {
            for weight in *also {
                if let Some(mut face) = database.face(id).cloned() {
                    face.weight = fontdb::Weight(*weight);
                    database.push_face_info(face);
                }
            }
        }
    }
    let first = |wanted: &[&'static str]| {
        wanted.iter().copied().find(|name| {
            database
                .faces()
                .any(|face| face.families.iter().any(|(family, _)| family == name))
        })
    };
    let (ui, mono) = (first(UI_FAMILIES), first(MONO_FAMILIES));
    if let Some(name) = ui {
        database.set_sans_serif_family(name);
    }
    if let Some(name) = mono {
        database.set_monospace_family(name);
    }
    Families {
        ui: ui.map_or(generic.ui, Family::Name),
        mono: mono.map_or(generic.mono, Family::Name),
    }
}

fn families() -> Families {
    static FAMILIES: OnceLock<Families> = OnceLock::new();
    *FAMILIES.get_or_init(installed)
}

/// The font for text.
pub fn ui() -> Font {
    Font {
        family: families().ui,
        ..Font::DEFAULT
    }
}

/// The text font at the weight that marks a name or a heading.
pub fn ui_strong() -> Font {
    Font {
        weight: Weight::Semibold,
        ..ui()
    }
}

/// The font for what is pressed: rows, tabs and buttons. A little heavier
/// than text, so a control reads as one without a box around it.
pub fn ui_medium() -> Font {
    Font {
        weight: Weight::Medium,
        ..ui()
    }
}

/// The icon font. It is loaded with the others, so they are asked for first.
fn icons() -> Font {
    let _ = families();
    Font::with_name("Krang Icons")
}

/// The font for data: paths, counts, tool calls, code, the terminal.
pub fn mono() -> Font {
    Font {
        family: families().mono,
        ..Font::DEFAULT
    }
}

pub fn mono_strong() -> Font {
    Font {
        weight: Weight::Semibold,
        ..mono()
    }
}

/// The size the app draws text at when a widget names none.
pub fn default_text_size() -> Pixels {
    Pixels(size::BODY)
}

/// A shortcut as macOS writes it: `Cmd+Shift+O` becomes `⇧⌘O`. Text that
/// is not modifiers and then one key is left as it is, and so is every
/// shortcut on other systems.
pub fn shortcut(label: &str) -> String {
    if cfg!(target_os = "macos") {
        mac_shortcut(label)
    } else {
        label.to_string()
    }
}

fn mac_shortcut(label: &str) -> String {
    let Some((modifiers, key)) = label.rsplit_once('+') else {
        return label.to_string();
    };
    // Apple's order: Control, Option, Shift, Command.
    const SIGNS: [(&str, char); 4] = [("Ctrl", '⌃'), ("Alt", '⌥'), ("Shift", '⇧'), ("Cmd", '⌘')];
    let named: Vec<&str> = modifiers.split('+').collect();
    let known = |name: &&str| SIGNS.iter().any(|(modifier, _)| modifier == name);
    if key.is_empty() || !named.iter().all(known) {
        return label.to_string();
    }
    let mut written: String = SIGNS
        .iter()
        .filter(|(modifier, _)| named.contains(modifier))
        .map(|(_, sign)| *sign)
        .collect();
    written.push_str(match key {
        "Enter" => "↩",
        "Tab" => "⇥",
        key => key,
    });
    written
}

/// The scale the window is drawn at, from `KRANG_SCALE`: `2` draws every
/// point as two pixels, so a picture taken on a plain screen shows what a
/// Retina screen shows, and `1.15` is a larger interface.
pub fn scale(setting: Option<&str>) -> f32 {
    setting
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|scale| (0.5..=4.0).contains(scale))
        .unwrap_or(1.0)
}

/// Shortens a title to a number of characters, marking the cut.
pub fn clip_end(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

/// Shortens a path to a number of characters, keeping its end: the file or
/// the innermost folders say more than the root does.
pub fn clip_start(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_string();
    }
    let kept: String = text.chars().skip(count - limit.saturating_sub(1)).collect();
    format!("…{}", kept.trim_start())
}

/// A path with the home folder written as `~`.
pub fn tilde(path: &std::path::Path) -> String {
    let shown = path.to_string_lossy();
    match dirs::home_dir() {
        Some(home) => tilde_in(&shown, &home.to_string_lossy()),
        None => shown.into_owned(),
    }
}

/// What a tool was used on, with paths made short: a path inside the
/// chat's folder loses the folder, and the home folder is written `~`.
pub fn short_paths(text: &str, folder: Option<&std::path::Path>) -> String {
    let home = dirs::home_dir().map(|home| home.to_string_lossy().into_owned());
    let folder = folder.map(|folder| folder.to_string_lossy().into_owned());
    short_paths_in(text, folder.as_deref(), home.as_deref())
}

fn short_paths_in(text: &str, folder: Option<&str>, home: Option<&str>) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    let folder = folder
        .map(|path| path.trim_end_matches('/'))
        .filter(|path| !path.is_empty());
    let home = home
        .map(|path| path.trim_end_matches('/'))
        .filter(|path| !path.is_empty());
    let mut boundary = true;
    while let Some(ch) = rest.chars().next() {
        if boundary && ch == '/' {
            let suffix = |root: &str| rest.strip_prefix(root)?.strip_prefix('/');
            if let Some(tail) = folder.and_then(suffix) {
                rest = tail;
                boundary = false;
                continue;
            }
            if let Some(tail) = home.and_then(suffix) {
                shown.push_str("~/");
                rest = tail;
                boundary = false;
                continue;
            }
        }
        shown.push(ch);
        rest = &rest[ch.len_utf8()..];
        boundary = ch.is_whitespace() || matches!(ch, '\'' | '"' | '(' | '[' | '=');
    }
    shown
}

fn tilde_in(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some("") => String::from("~"),
        Some(rest) if rest.starts_with('/') && !home.is_empty() => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The smallest the window goes: a rail's worth of text and its controls.
pub const LEAST_WINDOW: iced::Size = iced::Size::new(560.0, 400.0);

/// The window's size when nothing asks for another.
pub const DEFAULT_WINDOW: (f32, f32) = (1280.0, 800.0);

/// The window size asked for in `KRANG_WINDOW_SIZE`, written `1280x800`.
pub fn window_size(setting: Option<&str>) -> Option<(f32, f32)> {
    let (width, height) = setting?.split_once('x')?;
    let width: f32 = width.trim().parse().ok()?;
    let height: f32 = height.trim().parse().ok()?;
    (width >= 200.0 && height >= 150.0).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviates_only_paths_that_start_at_a_boundary() {
        let folder = Some("/Users/demo/my app");
        let home = Some("/Users/demo");
        assert_eq!(
            short_paths_in(
                "cat /mirror/Users/demo/my app/a /Users/demo/my app/b",
                folder,
                home
            ),
            "cat /mirror/Users/demo/my app/a b"
        );
        assert_eq!(
            short_paths_in(
                "diff '/Users/demo/one' /backup/Users/demo/two",
                folder,
                home
            ),
            "diff '~/one' /backup/Users/demo/two"
        );
    }

    #[test]
    fn titles_are_cut_at_the_end_and_paths_at_the_start() {
        assert_eq!(clip_end("short", 10), "short");
        assert_eq!(clip_end("a long tab title", 7), "a long…");
        let (folder, home) = (Some("/Users/demo/src/api"), Some("/Users/demo"));
        assert_eq!(
            short_paths_in("/Users/demo/src/api/src/main.rs", folder, home),
            "src/main.rs"
        );
        assert_eq!(
            short_paths_in("cat /Users/demo/notes/a.md /etc/hosts", folder, home),
            "cat ~/notes/a.md /etc/hosts"
        );
        assert_eq!(
            short_paths_in("/Users/demolition/x", folder, home),
            "/Users/demolition/x"
        );
        assert_eq!(short_paths_in("ls /", Some("/"), None), "ls /");
        assert_eq!(clip_start("~/src/demo", 20), "~/src/demo");
        assert_eq!(clip_start("~/src/demo/notes/today.md", 9), "…today.md");
        assert_eq!(clip_end("naïve café", 6).chars().count(), 6);
    }

    #[test]
    fn every_weight_the_app_asks_for_is_a_bundled_face() {
        let families = families();
        let mut system = iced::advanced::graphics::text::font_system()
            .write()
            .expect("the font system");
        let database = system.raw().db();
        for (family, name) in [(families.ui, "Inter"), (families.mono, "JetBrains Mono")] {
            assert_eq!(family, Family::Name(name));
            for style in [fontdb::Style::Normal, fontdb::Style::Italic] {
                for weight in [400, 600, 700] {
                    assert!(
                        database.faces().any(|face| {
                            face.families.iter().any(|(family, _)| family == name)
                                && face.style == style
                                && face.weight.0 == weight
                        }),
                        "{name} {style:?} {weight}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_shortcut_is_written_with_the_signs_of_the_mac_keyboard() {
        assert_eq!(mac_shortcut("Cmd+K"), "⌘K");
        assert_eq!(mac_shortcut("Cmd+Shift+O"), "⇧⌘O");
        assert_eq!(mac_shortcut("Shift+Cmd+Enter"), "⇧⌘↩");
        assert_eq!(mac_shortcut("Ctrl+Alt+Cmd+."), "⌃⌥⌘.");
        // Not a shortcut: left alone.
        assert_eq!(mac_shortcut("notes/C++"), "notes/C++");
        assert_eq!(mac_shortcut("a+b"), "a+b");
        assert_eq!(mac_shortcut("Enter"), "Enter");
        assert_eq!(mac_shortcut("Cmd+"), "Cmd+");
    }

    #[test]
    fn a_scale_is_a_number_within_reason() {
        assert_eq!(scale(Some("2")), 2.0);
        assert_eq!(scale(Some(" 1.15 ")), 1.15);
        assert_eq!(scale(Some("0")), 1.0);
        assert_eq!(scale(Some("40")), 1.0);
        assert_eq!(scale(Some("big")), 1.0);
        assert_eq!(scale(None), 1.0);
    }

    #[test]
    fn the_home_folder_is_written_as_a_tilde() {
        assert_eq!(tilde_in("/home/me", "/home/me"), "~");
        assert_eq!(tilde_in("/home/me/src", "/home/me"), "~/src");
        assert_eq!(tilde_in("/home/meadow", "/home/me"), "/home/meadow");
        assert_eq!(tilde_in("/tmp/demo", "/home/me"), "/tmp/demo");
    }

    #[test]
    fn a_window_size_is_two_numbers_and_a_cross() {
        assert_eq!(window_size(Some("1280x800")), Some((1280.0, 800.0)));
        assert_eq!(window_size(Some("900 x 600")), Some((900.0, 600.0)));
        assert_eq!(window_size(Some("wide")), None);
        assert_eq!(window_size(Some("10x10")), None);
        assert_eq!(window_size(None), None);
    }
}
