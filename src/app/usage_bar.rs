//! The bar along the bottom of the window. At its left, each agent whose
//! CLI printed an allowance: its mark, a meter, the share used and the
//! time left. At its right, the chats that want something and how long
//! agents ran today.
//!
//! Every figure is one the glance in `topbar.rs` read. Where there is no
//! figure the bar says so in words.

use iced::widget::{Space, button, container, row, text};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::chat::state::State;
use crate::shell::spend::standing::{self, Level};
use crate::style::{self, Icon, Tone, measure, size, space};

use super::topbar::{BarMessage, Drawer, Glance, Line, short, tone};
use super::{App, Message, Pinned};

/// A reading this old says how old it is, and its meter goes grey.
const STALE: u64 = 60 * 60;

/// One figure of an agent, and the words after it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Figure {
    figure: String,
    note: String,
    level: Level,
}

/// The letter in an agent's mark.
fn letter(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "C",
        Agent::Codex => "X",
        Agent::Gemini => "G",
        Agent::Antigravity => "A",
        Agent::Qwen => "Q",
        Agent::OpenCode => "O",
        Agent::DeepSeek => "D",
        Agent::Local => "L",
    }
}

fn slot_of(agent: Agent) -> usize {
    let found = Agent::ALL.iter().position(|known| *known == agent);
    found.unwrap_or(Agent::ALL.len())
}

/// What the bar says of one agent. Empty when its CLI printed no share
/// and it is not out: the bar leaves that agent to the usage panel.
pub(super) fn figures(line: &Line) -> Vec<Figure> {
    if line.level == Level::Out {
        let note = line.back_in.map_or_else(String::new, |left| {
            format!("back in {}", standing::span(left))
        });
        return vec![Figure {
            figure: String::from("Used up"),
            note,
            level: Level::Out,
        }];
    }
    let alone = line.shares.len() == 1;
    let mut said: Vec<Figure> = line
        .shares
        .iter()
        .map(|share| Figure {
            figure: format!("{:.0}%", share.used * 100.0),
            note: match share.resets_in {
                Some(left) if alone => format!("resets in {}", standing::span(left)),
                Some(left) => standing::span(left),
                None => share.window.clone(),
            },
            level: share.level,
        })
        .collect();
    let age = line.shares.first().map_or(0, |share| share.age);
    if let Some(last) = said.last_mut().filter(|_| age >= STALE) {
        last.note = format!("{}, read {} ago", last.note, standing::span(age));
    }
    if said.is_empty() && line.local {
        said.push(Figure {
            figure: String::new(),
            note: String::from("On this Mac"),
            level: Level::Clear,
        });
    }
    said
}

/// How many chats are in a state, in the bar's words.
pub(super) fn count_words(state: State, count: usize) -> Option<String> {
    let words = match (state, count) {
        (State::NeedsInput, 1) => "needs you",
        (State::NeedsInput, _) => "need you",
        (State::Blocked, _) => "blocked",
        (State::Ready, _) => "ready",
        (State::Running, _) => "working",
        (State::Idle, _) => return None,
    };
    Some(format!("{count} {words}"))
}

/// How long agents ran today, or that no length was kept.
pub(super) fn time_words(seconds: Option<u64>) -> String {
    match seconds {
        Some(seconds) => format!("{} today", standing::span(seconds)),
        None => String::from("No agent time today"),
    }
}

fn words<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).wrapping(text::Wrapping::None)
}

/// A part of the bar that is pressed.
fn part<'a>(content: impl Into<Element<'a, Message>>, message: Message) -> Element<'a, Message> {
    button(container(content).center_y(Length::Fill))
        .height(measure::FOOT - space::S)
        .padding(Padding::from([space::NONE, space::M]))
        .style(style::quiet)
        .on_press(message)
        .into()
}

/// One agent: its mark, then its meter, figures and notes. A narrow
/// window has the mark and the figures alone.
fn agent<'a>(line: &'a Line, said: Vec<Figure>, narrow: bool) -> Element<'a, Message> {
    let mut parts = row![style::agent_mark(letter(line.agent), slot_of(line.agent))]
        .spacing(space::S)
        .align_y(Alignment::Center);
    let out = line.level == Level::Out;
    let stale = line.shares.first().is_some_and(|share| share.age >= STALE);
    let meter = match (&line.share, out) {
        (_, true) => Some((1.0, Tone::Bad)),
        (Some(share), _) if stale => Some((share.used as f32, Tone::Muted)),
        (Some(share), _) => Some((share.used as f32, tone(share.level))),
        (None, false) => None,
    };
    if let Some((used, tone)) = meter.filter(|_| !narrow) {
        parts = parts.push(container(style::gauge(used, tone)).width(measure::METER));
    }
    for Figure {
        figure,
        note,
        level,
    } in said
    {
        if !figure.is_empty() {
            let strong = matches!(level, Level::Near | Level::Out);
            let figure = words(figure).font(match strong {
                true => style::ui_strong(),
                false => style::ui_medium(),
            });
            parts = parts.push(match level {
                Level::Out => figure.style(style::bad),
                Level::Near => figure.style(style::wait),
                Level::Clear | Level::Unknown => figure.style(style::ink),
            });
        }
        if !note.is_empty() && !narrow {
            parts = parts.push(words(note).style(style::muted));
        }
    }
    style::hint_above(
        part(parts, Message::Bar(BarMessage::Toggle(Drawer::Usage))),
        line.agent.label(),
    )
}

/// The left of the bar: an agent for each line that has something to
/// say, or the tokens of today when no CLI printed a share.
fn allowance<'a>(glance: &'a Glance, narrow: bool) -> Element<'a, Message> {
    let mut parts = row![].spacing(space::XXS).align_y(Alignment::Center);
    let told = |line: &Line| !line.shares.is_empty() || line.level == Level::Out;
    if !glance.lines.iter().any(told) {
        let today = row![
            words(short(glance.today + glance.elsewhere))
                .font(style::ui_medium())
                .style(style::ink),
            words(match narrow {
                true => "tokens today",
                false => "tokens today, no allowance read yet",
            })
            .style(style::muted),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        parts = parts.push(style::hint_above(
            part(today, Message::Bar(BarMessage::Toggle(Drawer::Usage))),
            "Usage today and what is left",
        ));
    }
    for line in glance.lines.iter().filter(|line| told(line)) {
        parts = parts.push(agent(line, figures(line), narrow));
    }
    // The agents with no allowance share one line of words. A narrow
    // window has no room for it.
    let local: Vec<&Line> = glance.lines.iter().filter(|line| !told(line)).collect();
    let said = local.iter().find_map(|line| figures(line).pop());
    if let Some(said) = said.filter(|_| !narrow) {
        let marks = local.iter().filter(|line| !figures(line).is_empty());
        let marks = marks.map(|line| style::agent_mark(letter(line.agent), slot_of(line.agent)));
        let content = row(marks)
            .push(words(said.note).style(style::muted))
            .spacing(space::S)
            .align_y(Alignment::Center);
        parts = parts.push(style::hint_above(
            part(content, Message::Bar(BarMessage::Toggle(Drawer::Usage))),
            "These run on this Mac and have no allowance",
        ));
    }
    parts.into()
}

impl App {
    /// The right of the bar: the chats in each state that wants a look,
    /// and how long agents ran today.
    fn standing_parts(&self, narrow: bool) -> Element<'_, Message> {
        let mut parts = row![].spacing(space::XXS).align_y(Alignment::Center);
        for (state, count) in self.live.counts() {
            let (Some(said), Some(marker)) =
                (count_words(state, count), super::chat::marker(state))
            else {
                continue;
            };
            let said = match narrow {
                true => count.to_string(),
                false => said,
            };
            let content = row![style::dot(marker), words(said).style(style::ink)]
                .spacing(space::S)
                .align_y(Alignment::Center);
            parts = parts.push(style::hint_above(
                part(content, Message::Pinned(Pinned::Dashboard)),
                "Chats on the dashboard",
            ));
        }
        if !narrow {
            let seconds = self.bar.glance.seconds;
            let time = words(time_words(seconds));
            let time = match seconds {
                Some(_) => time.style(style::ink),
                None => time.style(style::muted),
            };
            let content = row![style::icon(Icon::Clock).size(size::META), time]
                .spacing(space::S)
                .align_y(Alignment::Center);
            parts = parts.push(style::hint_above(
                part(content, Message::Pinned(Pinned::Worklog)),
                "How long agents ran today, in the worklog",
            ));
        }
        parts.into()
    }

    /// The bar under everything.
    pub(super) fn usage_bar(&self) -> Element<'_, Message> {
        let narrow = self.width < measure::NARROW;
        container(
            row![
                allowance(&self.bar.glance, narrow),
                Space::new().width(Length::Fill),
                self.standing_parts(narrow),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .height(measure::FOOT)
        .padding(Padding::from([space::NONE, space::S]))
        .into()
    }
}
