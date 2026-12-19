//! One style per role, and the few pieces of chrome every pane shares.
//!
//! A style is a function of the theme, so it follows light and dark with no
//! help from the view. The builders at the end draw what iced has no widget
//! for: hairlines, the drawn icons of a status line, step markers.

use iced::border::{self, Radius};
use iced::overlay::menu;
use iced::widget::{
    Space, button, checkbox, column, container, markdown, pane_grid, pick_list, row, scrollable,
    text, text_editor, text_input,
};
use iced::{Background, Border, Color, Element, Length, Padding, Shadow, Theme, Vector};

use super::tokens::{Mode, Tokens, mix, readable, tokens};
use super::{leading, measure, mono, radius, size, space, ui, ui_strong};

fn outline(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: measure::OUTLINE,
        radius: radius.into(),
    }
}

/// The edge of a control that is not the main one, and of a panel that
/// floats: a step stronger than a hairline, far quieter than ink.
fn edge(tokens: &Tokens) -> Color {
    mix(tokens.line, tokens.muted, 0.35)
}

fn soft_shadow(tokens: &Tokens) -> Shadow {
    Shadow {
        color: tokens.shadow,
        offset: Vector::new(0.0, measure::SHADOW_DROP),
        blur_radius: measure::SHADOW_BLUR,
    }
}

// Text.

pub fn ink(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).ink),
    }
}

pub fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).muted),
    }
}

pub fn accent(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).accent),
    }
}

pub fn ok(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).ok),
    }
}

pub fn bad(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).bad),
    }
}

pub fn wait(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(tokens(theme).wait),
    }
}

/// A meaning a colour carries, for text that is told what it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Bad,
    Wait,
    Accent,
    Muted,
}

pub fn toned(tone: Tone) -> fn(&Theme) -> text::Style {
    match tone {
        Tone::Ok => ok,
        Tone::Bad => bad,
        Tone::Wait => wait,
        Tone::Accent => accent,
        Tone::Muted => muted,
    }
}

/// Takes the colour of the surface it is on: the status line sets it.
pub fn inherit(_theme: &Theme) -> text::Style {
    text::Style { color: None }
}

// Surfaces.

/// The window behind the rail and the panes.
pub fn window(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style::default()
        .background(tokens.bg)
        .color(tokens.ink)
}

/// A pane: paper with a soft shadow when focused, recessed when not.
pub fn pane(focused: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        container::Style {
            text_color: Some(tokens.ink),
            background: Some(Background::Color(if focused {
                tokens.paper
            } else {
                tokens.recess
            })),
            border: border::rounded(radius::L),
            shadow: if focused {
                soft_shadow(tokens)
            } else {
                Shadow::default()
            },
            ..container::Style::default()
        }
    }
}

/// How a pane's status line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// The focused pane of several: tinted with the quiet accent, so the
    /// pane with the keyboard is told apart from the rest.
    Focused,
    /// The only pane shown. There is nothing to tell it apart from, so the
    /// line takes the pane's own colour.
    Alone,
    Quiet,
}

impl Line {
    pub fn of(focused: bool, alone: bool) -> Self {
        match (focused, alone) {
            (true, true) => Line::Alone,
            (true, false) => Line::Focused,
            (false, _) => Line::Quiet,
        }
    }

    fn colors(self, tokens: &Tokens) -> (Color, Color) {
        match self {
            Line::Focused => (tokens.accent_soft, tokens.ink),
            Line::Alone => (tokens.paper, tokens.ink),
            Line::Quiet => (tokens.recess, tokens.muted),
        }
    }
}

/// A pane's status line, see [`Line`].
pub fn status_line(line: Line) -> impl Fn(&Theme) -> container::Style {
    move |theme| status(theme, line, Radius::default().top(radius::L))
}

/// The right end of a status line. It is opaque, so a long context never
/// shows through the controls drawn over it.
pub fn status_end(line: Line) -> impl Fn(&Theme) -> container::Style {
    move |theme| status(theme, line, Radius::default().top_right(radius::L))
}

fn status(theme: &Theme, line: Line, radius: Radius) -> container::Style {
    let (background, ink) = line.colors(tokens(theme));
    container::Style {
        text_color: Some(ink),
        background: Some(Background::Color(background)),
        border: Border {
            radius,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A well inside a pane: code, a note's properties. `focused` is the
/// pane's, because a well has to stand out from the surface around it.
pub fn well(focused: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        container::Style::default()
            .background(if focused { tokens.recess } else { tokens.bg })
            .color(tokens.ink)
            .border(border::rounded(radius::M))
    }
}

/// A well that reports a failure.
pub fn well_bad(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style::default()
        .background(tokens.bad_soft)
        .color(tokens.ink)
        .border(border::rounded(radius::M))
}

/// A notice that asks the person for an answer.
pub fn notice(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style::default()
        .background(tokens.accent_soft)
        .color(tokens.ink)
        .border(border::rounded(radius::M))
}

/// A panel that floats above the window: the palette, the quick switcher,
/// a completion list.
pub fn overlay_panel(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style {
        text_color: Some(tokens.ink),
        background: Some(Background::Color(tokens.paper)),
        border: outline(edge(tokens), radius::XL),
        shadow: soft_shadow(tokens),
        ..container::Style::default()
    }
}

/// Dims the window behind an overlay panel.
pub fn scrim(theme: &Theme) -> container::Style {
    container::Style::default().background(tokens(theme).scrim)
}

/// A count that wants attention.
pub fn badge(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style::default()
        .background(tokens.accent)
        .color(tokens.accent_ink)
        .border(border::rounded(radius::FULL))
}

fn fill(color: impl Fn(&Tokens) -> Color) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style::default().background(color(tokens(theme)))
}

// Buttons.

fn flat(ink: Color, background: Option<Color>, radius: f32) -> button::Style {
    button::Style {
        background: background.map(Background::Color),
        text_color: ink,
        border: border::rounded(radius),
        ..button::Style::default()
    }
}

/// The track behind a switch with two or three parts.
pub fn segments(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style::default()
        .background(tokens.recess)
        .border(outline(tokens.line, radius::M))
}

/// One part of that switch.
pub fn segment(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (chosen, status) {
            (true, _) => flat(tokens.ink, Some(tokens.line), radius::S),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                flat(tokens.ink, None, radius::S)
            }
            (false, _) => flat(tokens.muted, None, radius::S),
        }
    }
}

/// The edge that sizes the rail: nothing until the pointer is on it.
pub fn grip<'a, Message: 'a>(lit: bool) -> Element<'a, Message> {
    container(Space::new())
        .width(measure::SPLIT_GRIP)
        .height(Length::Fill)
        .style(move |theme: &Theme| match lit {
            true => container::Style::default()
                .background(tokens(theme).accent)
                .border(border::rounded(radius::FULL)),
            false => container::Style::default(),
        })
        .into()
}

/// A tab in the rail.
pub fn tab(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        let ink = if selected { tokens.ink } else { tokens.muted };
        match status {
            button::Status::Hovered => flat(tokens.ink, Some(tokens.recess), radius::M),
            button::Status::Pressed => flat(tokens.ink, Some(tokens.line), radius::M),
            _ => flat(ink, None, radius::M),
        }
    }
}

/// What the pointer is doing to a surface that is not a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Idle,
    Hovered,
    /// Held down and being moved.
    Dragged,
}

/// A tab that can be dragged among the others. It looks like [`tab`], and
/// stays lit while it is held.
pub fn tab_surface(selected: bool, held: Held) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        let (ink, background) = match held {
            Held::Dragged => (tokens.ink, Some(tokens.line)),
            Held::Hovered => (tokens.ink, Some(tokens.recess)),
            Held::Idle if selected => (tokens.ink, None),
            Held::Idle => (tokens.muted, None),
        };
        container::Style {
            text_color: Some(ink),
            background: background.map(Background::Color),
            border: border::rounded(radius::M),
            ..container::Style::default()
        }
    }
}

/// What holds one of a place's tabs in the top bar. The tab on show is
/// filled, as the open project's tab is in a narrow window.
pub fn place_tab(shown: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        container::Style {
            background: shown.then_some(Background::Color(tokens.line)),
            border: border::rounded(radius::M),
            ..container::Style::default()
        }
    }
}

/// A pane listed under its tab. The current one sits on paper.
pub fn outline_item(current: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (current, status) {
            (true, _) => flat(tokens.ink, Some(tokens.paper), radius::S),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                flat(tokens.ink, Some(tokens.recess), radius::S)
            }
            (false, _) => flat(tokens.muted, None, radius::S),
        }
    }
}

/// A control that stays out of the way: a close mark, a toolbar button.
pub fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let tokens = tokens(theme);
    match status {
        button::Status::Hovered => flat(tokens.ink, Some(tokens.line), radius::S),
        button::Status::Pressed => flat(
            tokens.ink,
            Some(mix(tokens.line, tokens.ink, 0.15)),
            radius::S,
        ),
        button::Status::Disabled => flat(mix(tokens.muted, tokens.bg, 0.5), None, radius::S),
        button::Status::Active => flat(tokens.muted, None, radius::S),
    }
}

/// A control in a status line. It takes the line's own text colour.
pub fn status_control(focused: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        let (ink, base) = if focused {
            (tokens.ink, tokens.accent_soft)
        } else {
            (tokens.muted, tokens.recess)
        };
        let background = match status {
            button::Status::Hovered => Some(mix(base, ink, 0.18)),
            button::Status::Pressed => Some(mix(base, ink, 0.3)),
            _ => None,
        };
        flat(ink, background, radius::S)
    }
}

/// One choice of several: an editor mode, a sidebar view.
pub fn toggle(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (selected, status) {
            (true, _) => flat(tokens.ink, Some(tokens.line), radius::S),
            (false, button::Status::Hovered | button::Status::Pressed) => flat(
                tokens.ink,
                Some(mix(tokens.paper, tokens.line, 0.5)),
                radius::S,
            ),
            (false, _) => flat(tokens.muted, None, radius::S),
        }
    }
}

/// A row in a list inside a pane: a file, a search result, a tag.
pub fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (selected, status) {
            (true, _) => flat(tokens.ink, Some(tokens.line), radius::S),
            (false, button::Status::Hovered | button::Status::Pressed) => flat(
                tokens.ink,
                Some(mix(tokens.paper, tokens.line, 0.5)),
                radius::S,
            ),
            (false, _) => flat(tokens.ink, None, radius::S),
        }
    }
}

/// A node in the graph's drawing. It is opaque, so a line that passes
/// behind it does not run through its words.
pub fn graph_node(open: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        let edge = match (open, status) {
            (true, _) => tokens.accent,
            (false, button::Status::Hovered | button::Status::Pressed) => tokens.muted,
            (false, _) => tokens.line,
        };
        button::Style {
            border: outline(edge, radius::S),
            ..flat(tokens.ink, Some(tokens.paper), radius::S)
        }
    }
}

/// A row in an overlay panel. The chosen one is filled with the line
/// colour, as a selected row is in a list.
pub fn choice(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (selected, status) {
            (true, _) => flat(tokens.ink, Some(tokens.line), radius::M),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                flat(tokens.ink, Some(tokens.recess), radius::M)
            }
            (false, _) => flat(tokens.ink, None, radius::M),
        }
    }
}

/// The one action a surface is for: Send.
pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let tokens = tokens(theme);
    let background = match status {
        button::Status::Hovered => mix(tokens.ink, tokens.paper, 0.15),
        button::Status::Pressed => mix(tokens.ink, tokens.paper, 0.3),
        button::Status::Disabled => tokens.line,
        button::Status::Active => tokens.ink,
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: if status == button::Status::Disabled {
            tokens.muted
        } else {
            tokens.paper
        },
        border: outline(background, radius::M),
        ..button::Style::default()
    }
}

/// An action beside the main one: a quiet outline, filled on press.
pub fn secondary(theme: &Theme, status: button::Status) -> button::Style {
    let tokens = tokens(theme);
    match status {
        button::Status::Pressed => button::Style {
            background: Some(Background::Color(tokens.ink)),
            text_color: tokens.paper,
            border: outline(tokens.ink, radius::M),
            ..button::Style::default()
        },
        button::Status::Hovered => button::Style {
            background: Some(Background::Color(tokens.line)),
            text_color: tokens.ink,
            border: outline(tokens.muted, radius::M),
            ..button::Style::default()
        },
        button::Status::Disabled => button::Style {
            background: None,
            text_color: tokens.muted,
            border: outline(tokens.line, radius::M),
            ..button::Style::default()
        },
        button::Status::Active => button::Style {
            background: None,
            text_color: tokens.ink,
            border: outline(edge(tokens), radius::M),
            ..button::Style::default()
        },
    }
}

/// An action that ends something: Stop.
pub fn danger(theme: &Theme, status: button::Status) -> button::Style {
    let tokens = tokens(theme);
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => Some(tokens.bad_soft),
        _ => None,
    };
    button::Style {
        background: background.map(Background::Color),
        text_color: tokens.bad,
        border: outline(tokens.bad, radius::M),
        ..button::Style::default()
    }
}

/// Text that acts as a link: a backlink, a note to open.
pub fn link(theme: &Theme, status: button::Status) -> button::Style {
    let tokens = tokens(theme);
    match status {
        button::Status::Hovered | button::Status::Pressed => {
            flat(tokens.accent, Some(tokens.accent_soft), radius::S)
        }
        _ => flat(tokens.accent, None, radius::S),
    }
}

// Inputs.

/// A field with an outline: the composer's neighbours, a property value.
pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let tokens = tokens(theme);
    let edge = match status {
        text_input::Status::Focused { .. } => tokens.accent,
        text_input::Status::Hovered => tokens.muted,
        _ => tokens.line,
    };
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: outline(edge, radius::M),
        icon: tokens.muted,
        placeholder: tokens.muted,
        value: tokens.ink,
        selection: tokens.terminal.selection,
    }
}

/// A field with no outline, for a surface that is itself the field: the
/// query of an overlay panel.
pub fn bare_input(theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let tokens = tokens(theme);
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: tokens.muted,
        placeholder: tokens.muted,
        value: tokens.ink,
        selection: tokens.terminal.selection,
    }
}

/// The note being written: the pane itself is the page.
pub fn page(theme: &Theme, _status: text_editor::Status) -> text_editor::Style {
    let tokens = tokens(theme);
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: tokens.muted,
        value: tokens.ink,
        selection: tokens.terminal.selection,
    }
}

/// The box a message to an agent is written in.
pub fn composer(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let tokens = tokens(theme);
    let edge = match status {
        text_editor::Status::Focused { .. } => tokens.accent,
        text_editor::Status::Hovered => tokens.muted,
        _ => tokens.line,
    };
    text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: outline(edge, radius::L),
        placeholder: tokens.muted,
        value: tokens.ink,
        selection: tokens.terminal.selection,
    }
}

/// The box that ticks a row off.
pub fn tick(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let tokens = tokens(theme);
    let (checked, edge) = match status {
        checkbox::Status::Active { is_checked } => (is_checked, tokens.muted),
        checkbox::Status::Hovered { is_checked } => (is_checked, tokens.ink),
        checkbox::Status::Disabled { is_checked } => (is_checked, tokens.line),
    };
    let (background, edge) = match checked {
        true => (tokens.ok, tokens.ok),
        false => (Color::TRANSPARENT, edge),
    };
    checkbox::Style {
        background: Background::Color(background),
        icon_color: tokens.paper,
        border: outline(edge, radius::XS),
        text_color: None,
    }
}

/// A field that opens a list to pick from.
pub fn picker(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let tokens = tokens(theme);
    let edge = match status {
        pick_list::Status::Opened { .. } => tokens.accent,
        pick_list::Status::Hovered => tokens.muted,
        pick_list::Status::Active => tokens.line,
    };
    pick_list::Style {
        text_color: tokens.ink,
        placeholder_color: tokens.muted,
        handle_color: tokens.muted,
        background: Background::Color(Color::TRANSPARENT),
        border: outline(edge, radius::S),
    }
}

/// The list a [`picker`] opens.
pub fn picker_menu(theme: &Theme) -> menu::Style {
    let tokens = tokens(theme);
    menu::Style {
        background: Background::Color(tokens.paper),
        border: outline(edge(tokens), radius::S),
        text_color: tokens.ink,
        selected_text_color: tokens.ink,
        selected_background: Background::Color(tokens.line),
        shadow: soft_shadow(tokens),
    }
}

// Scrolling and splitting.

/// A thin scrollbar that shows only as much as it must.
pub fn scrollbar(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let tokens = tokens(theme);
    let (hovered, dragged) = match status {
        scrollable::Status::Active { .. } => (false, false),
        scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered,
            is_vertical_scrollbar_hovered,
            ..
        } => (
            is_horizontal_scrollbar_hovered || is_vertical_scrollbar_hovered,
            false,
        ),
        scrollable::Status::Dragged { .. } => (true, true),
    };
    let scroller = if dragged {
        tokens.ink
    } else if hovered {
        tokens.muted
    } else {
        tokens.line
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(scroller),
            border: border::rounded(radius::FULL),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(tokens.paper),
            border: outline(tokens.line, radius::FULL),
            shadow: Shadow::default(),
            icon: tokens.muted,
        },
    }
}

/// The scrollbar every scrolling surface uses.
pub fn scroll_direction() -> scrollable::Direction {
    scrollable::Direction::Vertical(thin_bar())
}

pub fn scroll_direction_across() -> scrollable::Direction {
    scrollable::Direction::Horizontal(thin_bar())
}

/// The same bar in a lane of its own, for a list with controls at the end of
/// its rows: the bar never lies over them.
pub fn scroll_lane() -> scrollable::Direction {
    scrollable::Direction::Vertical(thin_bar().spacing(space::XXS))
}

fn thin_bar() -> scrollable::Scrollbar {
    scrollable::Scrollbar::new()
        .width(measure::SCROLLBAR)
        .scroller_width(measure::SCROLLER)
        .margin(space::XXS)
}

/// The divider between panes shows as an accent line while the pointer is
/// on it, and where a dragged pane would land.
pub fn splits(theme: &Theme) -> pane_grid::Style {
    let tokens = tokens(theme);
    let grip = pane_grid::Line {
        color: tokens.accent,
        width: measure::SPLIT_GRIP,
    };
    pane_grid::Style {
        hovered_region: pane_grid::Highlight {
            background: Background::Color(tokens.accent.scale_alpha(0.18)),
            border: outline(tokens.accent, radius::L),
        },
        picked_split: grip,
        hovered_split: pane_grid::Line {
            color: tokens.muted,
            width: measure::SPLIT_GRIP,
        },
    }
}

// Rendered Markdown.

/// How rendered Markdown is set: prose at `text_size`, links in the accent,
/// inline code on a quiet patch. `focused` is the pane's.
pub fn prose(mode: Mode, focused: bool, text_size: f32) -> markdown::Settings {
    let tokens = mode.tokens();
    let style = markdown::Style {
        font: ui(),
        inline_code_highlight: markdown::Highlight {
            background: Background::Color(if focused { tokens.recess } else { tokens.line }),
            border: border::rounded(radius::XS),
        },
        inline_code_padding: Padding::from([space::NONE, space::XS]),
        inline_code_color: tokens.ink,
        inline_code_font: mono(),
        code_block_font: mono(),
        link_color: tokens.accent,
    };
    markdown::Settings {
        text_size: text_size.into(),
        h1_size: size::TITLE.into(),
        h2_size: size::SUBTITLE.into(),
        h3_size: size::HEADING.into(),
        h4_size: text_size.into(),
        h5_size: text_size.into(),
        h6_size: text_size.into(),
        code_size: size::MONO.into(),
        spacing: space::XL.into(),
        style,
    }
}

/// A paragraph of rendered Markdown, with room between its lines. iced
/// sets a paragraph at 1.3, which is a label's line height.
pub fn paragraph<'a, Message: 'a>(
    settings: markdown::Settings,
    words: &markdown::Text,
    on_link: fn(markdown::Uri) -> Message,
) -> Element<'a, Message> {
    iced::widget::rich_text(words.spans(settings.style))
        .size(settings.text_size)
        .line_height(leading::PROSE)
        .on_link_click(on_link)
        .into()
}

/// A heading of rendered Markdown, in the strong weight. iced draws a
/// heading in the plain weight and tells it from prose by size alone.
pub fn heading<'a, Message: 'a>(
    settings: markdown::Settings,
    level: &markdown::HeadingLevel,
    words: &markdown::Text,
    index: usize,
    on_link: fn(markdown::Uri) -> Message,
) -> Element<'a, Message> {
    let size = match level {
        markdown::HeadingLevel::H1 => settings.h1_size,
        markdown::HeadingLevel::H2 => settings.h2_size,
        _ => settings.h3_size,
    };
    container(
        iced::widget::rich_text(words.spans(settings.style))
            .size(size)
            .font(ui_strong())
            .line_height(leading::DISPLAY)
            .on_link_click(on_link),
    )
    .padding(Padding::default().top(if index > 0 { space::M } else { space::NONE }))
    .into()
}

/// The syntax colours the editor draws Markdown source with.
pub fn highlight(mode: Mode) -> iced::highlighter::Theme {
    match mode {
        Mode::Dark => iced::highlighter::Theme::Base16Ocean,
        Mode::Light => iced::highlighter::Theme::InspiredGitHub,
    }
}

/// How highlighted Markdown source is drawn in the editor: the syntax
/// colours, in the text font, so a bold heading matches the prose around it.
pub fn source(
    highlight: &iced::highlighter::Highlight,
    theme: &Theme,
) -> iced::advanced::text::highlighter::Format<iced::Font> {
    let tokens = tokens(theme);
    // The harder of the two backgrounds a pane can have.
    let background = if theme.extended_palette().is_dark {
        tokens.paper
    } else {
        tokens.recess
    };
    iced::advanced::text::highlighter::Format {
        color: highlight
            .color()
            .map(|color| readable(color, background, tokens.ink, TEXT_CONTRAST)),
        font: highlight.font().map(|font| iced::Font {
            family: ui().family,
            ..font
        }),
    }
}

/// The least contrast for text, from WCAG 2 level AA.
const TEXT_CONTRAST: f32 = 4.5;

/// The settings for highlighting source in a mode. `syntax` names the
/// language by its file extension: `md` for a note.
pub fn source_settings(mode: Mode, syntax: &str) -> iced::highlighter::Settings {
    iced::highlighter::Settings {
        theme: highlight(mode),
        token: syntax.to_string(),
    }
}

/// A block of code or output: plain monospace in a well that scrolls
/// sideways, so a long line never widens the pane.
pub fn code_block<'a, Message: 'a>(code: &'a str, focused: bool) -> Element<'a, Message> {
    container(
        scrollable(
            container(
                text(code.trim_end())
                    .font(mono())
                    .size(size::MONO)
                    .wrapping(text::Wrapping::None),
            )
            .padding(Padding::from([space::L, space::XL])),
        )
        .direction(scroll_direction_across())
        .style(scrollbar),
    )
    .width(Length::Fill)
    .style(well(focused))
    .into()
}

/// A block of code in a chat: the language and a Copy button on a bar,
/// then the code with its syntax colours, scrolling sideways.
pub fn code_card<'a, Message: Clone + 'a>(
    language: Option<&'a str>,
    lines: &'a [markdown::Text],
    settings: markdown::Settings,
    on_copy: Message,
    on_link: fn(markdown::Uri) -> Message,
) -> Element<'a, Message> {
    use super::tokens::{CODE_HEAD, CODE_INK, CODE_MUTED, CODE_SURFACE};
    let on_code = |_: &Theme, status: button::Status| match status {
        button::Status::Hovered | button::Status::Pressed => flat(CODE_INK, None, radius::S),
        _ => flat(CODE_MUTED, None, radius::S),
    };
    let bar = row![
        text(language.filter(|name| !name.is_empty()).unwrap_or("code"))
            .font(mono())
            .size(size::TAG)
            .color(CODE_MUTED)
            .width(Length::Fill),
        button(text("Copy").size(size::META).style(inherit))
            .padding(Padding::from([space::XXS, space::M]))
            .style(on_code)
            .on_press(on_copy),
    ]
    .align_y(iced::Alignment::Center);
    let code = column(lines.iter().map(|line| {
        iced::widget::rich_text(line.spans(settings.style))
            .on_link_click(on_link)
            .font(mono())
            .size(size::MONO)
            .color(CODE_INK)
            .wrapping(text::Wrapping::None)
            .into()
    }));
    let rounded = |color: Color, corners: border::Radius| {
        move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: corners,
                ..Border::default()
            },
            ..container::Style::default()
        }
    };
    column![
        container(bar)
            .width(Length::Fill)
            .padding(Padding::from([space::XS, space::XS]).left(space::XL))
            .style(rounded(CODE_HEAD, border::Radius::default().top(radius::L))),
        container(
            scrollable(container(code).padding(Padding::from([space::L, space::XL])))
                .direction(scroll_direction_across())
                .style(scrollbar),
        )
        .width(Length::Fill)
        .style(rounded(
            CODE_SURFACE,
            border::Radius::default().bottom(radius::L)
        )),
    ]
    .into()
}

/// What the person said in a chat: a rounded patch at the right.
pub fn bubble(focused: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        container::Style::default()
            .background(if focused { tokens.recess } else { tokens.bg })
            .color(tokens.ink)
            .border(border::rounded(radius::XL))
    }
}

/// The card a message is written in: the text on top, its controls below.
pub fn composer_card(focused: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        container::Style {
            text_color: Some(tokens.ink),
            background: Some(Background::Color(if focused {
                tokens.recess
            } else {
                tokens.bg
            })),
            border: Border {
                color: tokens.line,
                width: measure::LINE,
                radius: radius::XL.into(),
            },
            ..container::Style::default()
        }
    }
}

// Shared chrome.

/// A horizontal hairline.
pub fn hline<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(measure::LINE)
        .style(fill(|tokens| tokens.line))
        .into()
}

/// A vertical hairline.
pub fn vline<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(measure::LINE)
        .height(Length::Fill)
        .style(fill(|tokens| tokens.line))
        .into()
}

/// A vertical guide: beside the panes of a tab, beside an agent's steps.
pub fn guide<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(measure::GUIDE)
        .height(Length::Fill)
        .style(fill(|tokens| tokens.line))
        .into()
}

/// What a block on the day's timeline is. Each kind also says what it is
/// in words, so the fills are not the only difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// An event from a calendar, in the calendar's colour.
    Event(crate::shell::worklog::looks::Hue),
    /// Time that was worked.
    Worked,
    /// A block planned for later.
    Planned,
}

/// A block of time on the day's timeline.
pub fn block(kind: Block) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        let background = match kind {
            Block::Event(hue) => super::calendar::wash(theme, hue),
            Block::Worked => tokens.ok_soft,
            Block::Planned => tokens.accent_soft,
        };
        container::Style::default()
            .background(background)
            .color(tokens.ink)
            .border(border::rounded(radius::S))
    }
}

/// The line across the day's timeline at the time now.
pub fn now_line<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(measure::GUIDE)
        .style(fill(|tokens| tokens.accent))
        .into()
}

/// The accent bar beside what the person asked and beside the current pane.
pub fn mark<'a, Message: 'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(measure::MARK)
        .height(Length::Fill)
        .style(|theme: &Theme| {
            container::Style::default()
                .background(tokens(theme).accent)
                .border(border::rounded(radius::XS))
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Done,
    Failed,
    Running,
    Quiet,
    /// The agent has stopped to ask the person something.
    Waiting,
    /// A turn ended and the person has not looked at it yet.
    Ready,
}

/// The marker in front of a step: a dot, or a square for a failure, so the
/// two differ by more than colour.
pub fn dot<'a, Message: 'a>(step: Step) -> Element<'a, Message> {
    if step == Step::Ready {
        // A bar, so it differs from a running dot and a waiting ring by
        // more than colour. It keeps a dot's place in a row.
        let bar = container(Space::new())
            .width(measure::DOT)
            .height(measure::DOT * 0.4)
            .style(|theme: &Theme| {
                container::Style::default()
                    .background(tokens(theme).ok)
                    .border(border::rounded(radius::XS / 2.0))
            });
        return container(bar)
            .height(measure::DOT)
            .align_y(iced::alignment::Vertical::Center)
            .into();
    }
    container(Space::new())
        .width(measure::DOT)
        .height(measure::DOT)
        .style(move |theme: &Theme| {
            let tokens = tokens(theme);
            let (color, radius) = match step {
                Step::Done => (tokens.ok, radius::FULL),
                Step::Failed => (tokens.bad, radius::XS / 2.0),
                Step::Running => (tokens.accent, radius::FULL),
                Step::Quiet => (tokens.muted, radius::FULL),
                Step::Waiting => (tokens.wait, radius::FULL),
                Step::Ready => (tokens.ok, radius::XS / 2.0),
            };
            if step == Step::Waiting {
                // A ring, so it differs from a running dot by more than
                // colour.
                return container::Style::default().border(
                    border::rounded(radius)
                        .color(color)
                        .width(measure::DOT / 4.0),
                );
            }
            container::Style::default()
                .background(color)
                .border(border::rounded(radius))
        })
        .into()
}

/// The app's icons: glyphs of one small font cut from Lucide. See
/// `assets/fonts/KrangIcons-LICENSE.txt` and docs/design-system.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Add,
    Archive,
    Bell,
    Branch,
    Calendar,
    Chart,
    Chat,
    Check,
    ChevronDown,
    ChevronRight,
    Clock,
    Close,
    Comment,
    Copy,
    Dashboard,
    Document,
    Folder,
    Gauge,
    Hide,
    History,
    Home,
    Lock,
    Magnify,
    More,
    Open,
    Palette,
    Phone,
    Pin,
    Refresh,
    Restore,
    Review,
    Search,
    Settings,
    Show,
    SplitDown,
    SplitRight,
    Star,
    Tasks,
    Terminal,
    Web,
}

impl Icon {
    const fn glyph(self) -> char {
        match self {
            Icon::Add => '\u{e140}',
            Icon::Archive => '\u{e045}',
            Icon::Bell => '\u{e05d}',
            Icon::Branch => '\u{e0e5}',
            Icon::Calendar => '\u{e067}',
            Icon::Chart => '\u{e2a2}',
            Icon::Chat => '\u{e11a}',
            Icon::Check => '\u{e070}',
            Icon::ChevronDown => '\u{e071}',
            Icon::ChevronRight => '\u{e073}',
            Icon::Clock => '\u{e08b}',
            Icon::Close => '\u{e1b1}',
            Icon::Comment => '\u{e56c}',
            Icon::Copy => '\u{e0a2}',
            Icon::Dashboard => '\u{e1c0}',
            Icon::Document => '\u{e0d0}',
            Icon::Folder => '\u{e0dc}',
            Icon::Gauge => '\u{e1be}',
            Icon::Hide => '\u{e0bf}',
            Icon::History => '\u{e1f4}',
            Icon::Home => '\u{e0f8}',
            Icon::Lock => '\u{e10e}',
            Icon::Magnify => '\u{e116}',
            Icon::More => '\u{e0ba}',
            Icon::Open => '\u{e0bd}',
            Icon::Palette => '\u{e1dc}',
            Icon::Phone => '\u{e166}',
            Icon::Pin => '\u{e258}',
            Icon::Refresh => '\u{e148}',
            Icon::Restore => '\u{e11e}',
            Icon::Review => '\u{e0e8}',
            Icon::Search => '\u{e154}',
            Icon::Settings => '\u{e157}',
            Icon::Show => '\u{e0be}',
            Icon::SplitDown => '\u{e43d}',
            Icon::SplitRight => '\u{e09c}',
            Icon::Star => '\u{e179}',
            Icon::Tasks => '\u{e1cf}',
            Icon::Terminal => '\u{e209}',
            Icon::Web => '\u{e0eb}',
        }
    }
}

/// An icon in the colour of the text around it.
pub fn icon<'a>(icon: Icon) -> iced::widget::Text<'a> {
    text(icon.glyph().to_string())
        .font(super::icons())
        .size(size::ICON)
        .line_height(text::LineHeight::Relative(1.0))
        .style(inherit)
}

/// What a control does, shown when the pointer rests on it, with its key.
pub fn hint<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    says: &'a str,
    shortcut: Option<&'a str>,
) -> Element<'a, Message> {
    hint_at(
        control,
        says,
        shortcut,
        iced::widget::tooltip::Position::Bottom,
    )
}

/// The same for a control at the window's left edge.
pub fn hint_beside<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    says: &'a str,
    shortcut: Option<&'a str>,
) -> Element<'a, Message> {
    hint_at(
        control,
        says,
        shortcut,
        iced::widget::tooltip::Position::Right,
    )
}

/// The same for a control at the bottom of the window.
pub fn hint_above<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    says: &'a str,
) -> Element<'a, Message> {
    hint_at(control, says, None, iced::widget::tooltip::Position::Top)
}

fn hint_at<'a, Message: 'a>(
    control: impl Into<Element<'a, Message>>,
    says: &'a str,
    shortcut: Option<&'a str>,
    position: iced::widget::tooltip::Position,
) -> Element<'a, Message> {
    let mut words = row![text(says).size(size::META)].spacing(space::M);
    if let Some(shortcut) = shortcut {
        words = words.push(
            text(super::shortcut(shortcut))
                .size(size::META)
                .style(muted),
        );
    }
    iced::widget::tooltip(
        control,
        container(words)
            .padding(Padding::from([space::XS, space::M]))
            .style(tip),
        position,
    )
    .gap(space::XS)
    .delay(HINT_DELAY)
    .into()
}

/// Long enough that a pointer passing over a row of controls shows nothing.
const HINT_DELAY: std::time::Duration = std::time::Duration::from_millis(450);

fn tip(theme: &Theme) -> container::Style {
    let tokens = tokens(theme);
    container::Style {
        text_color: Some(tokens.ink),
        background: Some(Background::Color(tokens.paper)),
        border: outline(edge(tokens), radius::S),
        shadow: soft_shadow(tokens),
        ..container::Style::default()
    }
}

/// A project's tab in the top bar. The one that is open joins the window
/// below it.
pub fn project_tab(shown: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let tokens = tokens(theme);
        match (shown, status) {
            (true, _) => flat(tokens.ink, Some(tokens.line), radius::M),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                flat(tokens.ink, Some(tokens.recess), radius::M)
            }
            (false, _) => flat(tokens.muted, None, radius::M),
        }
    }
}

/// The star that keeps a project's tab, in the accent when it is set.
pub fn star(set: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = quiet(theme, status);
        if set {
            style.text_color = tokens(theme).accent;
        }
        style
    }
}

/// The box of a choice that is on or off.
pub fn check_box(on: bool) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let tokens = tokens(theme);
        let (fill, edge) = match on {
            true => (tokens.accent, tokens.accent),
            false => (tokens.recess, tokens.muted),
        };
        container::Style::default()
            .background(fill)
            .color(tokens.accent_ink)
            .border(outline(edge, radius::S))
    }
}

/// A press target with no look of its own.
pub fn plain(theme: &Theme, _status: button::Status) -> button::Style {
    flat(tokens(theme).ink, None, radius::S)
}

/// A row that shows a theme in its own colours.
pub fn swatch(
    paint: crate::shell::prefs::Paint,
    mode: super::Mode,
    chosen: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let (own, shown) = (super::tokens::of(paint, mode), tokens(theme));
        let edge = match (chosen, status) {
            (true, _) => shown.accent,
            (false, button::Status::Hovered | button::Status::Pressed) => shown.muted,
            (false, _) => shown.line,
        };
        button::Style {
            background: Some(Background::Color(own.paper)),
            text_color: own.ink,
            border: outline(edge, radius::M),
            ..button::Style::default()
        }
    }
}

/// A dot of a theme's accent.
pub fn accent_dot<'a, Message: 'a>(
    paint: crate::shell::prefs::Paint,
    mode: super::Mode,
) -> Element<'a, Message> {
    let accent = super::tokens::of(paint, mode).accent;
    container(Space::new())
        .width(space::L)
        .height(space::L)
        .style(move |_: &Theme| {
            container::Style::default()
                .background(accent)
                .border(border::rounded(radius::FULL))
        })
        .into()
}

/// How much of something is used, as a thin bar.
pub fn gauge<'a, Message: 'a>(used: f32, tone: Tone) -> Element<'a, Message> {
    let filled = ((used.clamp(0.0, 1.0) * 1000.0) as u16).max(1);
    let part = |portion: u16, tone: Option<Tone>| {
        container(Space::new())
            .width(Length::FillPortion(portion))
            .height(space::S)
            .style(move |theme: &Theme| {
                let tokens = tokens(theme);
                let color = match tone {
                    Some(Tone::Bad) => tokens.bad,
                    Some(Tone::Wait) => tokens.wait,
                    Some(Tone::Muted) => tokens.muted,
                    Some(_) => tokens.accent,
                    None => tokens.line,
                };
                container::Style::default()
                    .background(color)
                    .border(border::rounded(radius::FULL))
            })
    };
    let mut line = row![part(filled, Some(tone))].spacing(space::XXS);
    if filled < 1000 {
        line = line.push(part(1000 - filled, None));
    }
    line.into()
}

/// An agent's mark: its letter in a box edged in the agent's chart colour.
pub fn agent_mark<'a, Message: 'a>(letter: &'a str, slot: usize) -> Element<'a, Message> {
    container(
        text(letter)
            .size(size::TAG)
            .font(super::ui_strong())
            .line_height(text::LineHeight::Relative(1.0)),
    )
    .center_x(measure::TICK)
    .center_y(measure::TICK)
    .style(move |theme: &Theme| {
        let edge = super::chart::colour(theme, super::chart::Series::Agent(slot));
        container::Style::default().border(outline(edge, radius::XS))
    })
    .into()
}

/// What stands in front of a name in the files pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// A folder that is closed, and one that is open.
    Closed,
    Open,
    /// An open folder whose contents are still being read.
    Loading,
    /// An open folder that could not be read.
    Unreadable,
    /// A file, with a short tag for its kind, or none.
    Tag(&'static str),
}

/// The marker of a row in the files pane, in a column of fixed width so
/// the names line up. `selected` is the row's.
pub fn file_marker<'a, Message: 'a>(marker: Marker, selected: bool) -> Element<'a, Message> {
    let (label, tone) = match marker {
        Marker::Closed => ("▸", None),
        Marker::Open => ("▾", None),
        Marker::Loading => ("…", Some(Tone::Muted)),
        Marker::Unreadable => ("!", Some(Tone::Bad)),
        Marker::Tag(tag) => (tag, Some(Tone::Muted)),
    };
    let glyph = matches!(marker, Marker::Closed | Marker::Open);
    let label = text(label)
        .size(if glyph { size::LABEL } else { size::TAG })
        .font(if glyph { ui() } else { mono() })
        .wrapping(text::Wrapping::None);
    container(match tone {
        Some(tone) if !selected => label.style(toned(tone)),
        _ => label.style(inherit),
    })
    .width(measure::FILE_MARK)
    .into()
}

/// The letter that says what git has seen change in a row of the files
/// pane. On a selected row it takes the row's own ink.
pub fn change_mark<'a, Message: 'a>(
    letter: &'static str,
    tone: Tone,
    selected: bool,
) -> Element<'a, Message> {
    let letter = text(letter)
        .font(super::mono_strong())
        .size(size::META)
        .wrapping(text::Wrapping::None);
    container(if selected {
        letter.style(inherit)
    } else {
        letter.style(toned(tone))
    })
    .width(measure::CHANGE_MARK)
    .into()
}

/// A square button for a status line, holding an icon or a close mark.
pub fn control<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    focused: bool,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(content)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(measure::CONTROL)
    .height(measure::CONTROL)
    .padding(space::NONE)
    .style(status_control(focused))
    .on_press(on_press)
    .into()
}

/// The close mark.
pub fn close_mark<'a>() -> iced::widget::Text<'a> {
    icon(Icon::Close)
}

/// A key or a shortcut, written as the system writes it.
pub fn keys<'a, Message: 'a>(label: &'a str) -> Element<'a, Message> {
    text(super::shortcut(label))
        .size(size::META)
        .style(inherit)
        .into()
}

/// A name and what belongs to it on one line, as in a status line: the
/// name is strong, the rest is plain.
pub fn named<'a, Message: 'a>(name: &'a str, rest: String) -> Element<'a, Message> {
    row![
        text(name)
            .font(super::ui_strong())
            .size(size::META)
            .style(inherit)
            .wrapping(text::Wrapping::None),
        text(rest)
            .size(size::META)
            .style(inherit)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(space::L)
    .into()
}

/// One row of an overlay panel: a name, and a quiet note at the right such
/// as a shortcut or the folder a note is in.
pub fn choice_row<'a, Message: Clone + 'a>(
    name: impl text::IntoFragment<'a>,
    note: Option<Element<'a, Message>>,
    selected: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let mut content = row![
        text(name)
            .size(size::BODY)
            .style(inherit)
            .wrapping(text::Wrapping::None)
            .width(Length::Fill)
    ]
    .spacing(space::L)
    .align_y(iced::Alignment::Center);
    if let Some(note) = note {
        content = content.push(note);
    }
    button(content)
        .width(Length::Fill)
        .padding(Padding::from([space::M, space::L]))
        .style(choice(selected))
        .on_press(on_press)
        .into()
}

/// The quiet note at the right of a row in an overlay panel.
pub fn choice_note<'a, Message: 'a>(note: String, selected: bool) -> Element<'a, Message> {
    let written = super::shortcut(&note);
    let font = if written == note { mono() } else { ui() };
    text(written)
        .font(font)
        .size(size::META)
        .wrapping(text::Wrapping::None)
        .style(if selected { inherit } else { muted })
        .into()
}

/// An overlay panel: the query on top, the choices, and the keys that act
/// on them along the bottom.
pub fn panel<'a, Message: 'a>(
    query: impl Into<Element<'a, Message>>,
    choices: Vec<Element<'a, Message>>,
    hints: &[(&'static str, &'static str)],
    width: f32,
) -> Element<'a, Message> {
    let mut footer = row![].spacing(space::XL);
    let hint_count = hints.len();
    for (key, action) in hints {
        footer = footer.push(
            row![
                text(*key).font(mono()).size(size::META).style(muted),
                text(*action).size(size::META).style(muted)
            ]
            .spacing(space::S)
            .align_y(iced::Alignment::Center),
        );
    }
    let mut body = column![container(query.into()).padding(Padding::from([space::L, space::XL]))];
    if !choices.is_empty() {
        body = body.push(hline()).push(
            scrollable(column(choices).spacing(space::XXS).padding(space::S))
                .direction(scroll_direction())
                .style(scrollbar),
        );
    }
    body = body.push(hline()).push(
        container(if hint_count > 0 {
            Element::from(footer.wrap())
        } else {
            Space::new().into()
        })
        .padding(Padding::from([space::M, space::XXL])),
    );
    container(body)
        .width(width)
        .padding(measure::OUTLINE)
        .style(overlay_panel)
        .into()
}

/// Puts an overlay panel over a dimmed surface, a set distance from its top.
pub fn overlay<'a, Message: 'a>(panel: Element<'a, Message>, top: f32) -> Element<'a, Message> {
    container(panel)
        .center_x(Length::Fill)
        .height(Length::Fill)
        .padding(
            Padding::default()
                .top(top)
                .bottom(space::HUGE)
                .left(space::L)
                .right(space::L),
        )
        .style(scrim)
        .into()
}
