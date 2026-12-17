//! Adding a calendar in the app, and the list of those there are.
//!
//! The link is a secret. It is drawn as dots while it is typed, leaves the
//! window when it is kept, and is in no message this pane shows.

use iced::widget::{button, checkbox, column, container, row, scrollable, text_input};
use iced::{Alignment, Element, Length, Padding, Task};

use crate::app::worklog::calendars::{Ask, Calendars};
use crate::app::worklog::{heading, label, meta};
use crate::shell::worklog::feeds::Secret;
use crate::shell::worklog::links;
use crate::shell::worklog::looks::{self, Change, Hue};
use crate::style::{self, measure, size, space};

use super::{CalendarMessage, CalendarPane, Message, View};

/// Where each service shows a calendar's link, in the words of its own
/// help pages: see docs/calendar.md.
const STEPS: [(&str, &str); 3] = [
    (
        "Google Calendar",
        "On a computer, open Settings. Under Settings for my calendars pick the calendar, then Integrate calendar. Copy the link under Secret address in iCal format. A work or school account may not offer one.",
    ),
    (
        "Proton Calendar",
        "Needs a paid plan and the web app. Open Settings, All settings, Calendars and pick the calendar. Under Share with anyone press Create link, choose Full view, then Copy link.",
    ),
    (
        "Reclaim",
        "Its help pages name no private link. It puts its blocks in the main calendar of your Google or Outlook account, so add that calendar.",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkField {
    Name,
    Link,
}

impl LinkField {
    /// The id of the field's input, for the keyboard and for tests.
    pub fn id(self, pane: u64) -> iced::widget::Id {
        iced::widget::Id::from(format!("calendar-{pane}-{self:?}"))
    }
}

/// What is typed. Nothing is kept or fetched until Add is pressed.
#[derive(Debug, Default)]
pub struct Form {
    pub name: String,
    pub link: Secret,
}

/// The id of the dot that opens a calendar's colours, for tests.
pub fn colour_id(pane: u64, name: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("calendar-{pane}-colour-{name}"))
}

impl CalendarPane {
    /// Keeps what was typed and fetches it. A form that was refused keeps
    /// what was typed.
    pub(super) fn add(&mut self, id: u64) -> Task<Message> {
        let dir = self.dir.as_deref();
        let dir = dir.ok_or_else(|| String::from("There is no folder to keep the calendar in."));
        let added = dir.and_then(|dir| links::add(dir, &self.form.name, &self.form.link));
        if let Err(problem) = added {
            self.problem = Some(problem);
            return Task::none();
        }
        self.form = Form::default();
        self.view = Some(View::Calendars);
        self.added = true;
        self.read_again(id, Ask::Old)
    }

    pub(super) fn remove(&mut self, id: u64, name: &str) -> Task<Message> {
        let Some(dir) = self.dir.as_deref() else {
            return Task::none();
        };
        self.problem = links::remove(dir, name).err();
        self.view = Some(View::Calendars);
        self.read_again(id, Ask::Read)
    }

    /// Keeps a calendar's colour, or whether it is shown, and draws the
    /// week again. Every view of it reads the change.
    pub(super) fn change_look(&mut self, name: &str, change: Change) {
        let Some(dir) = self.dir.as_deref() else {
            return;
        };
        if let Err(problem) = looks::set(dir, name, change) {
            self.problem = Some(problem);
            return;
        }
        let known = self.calendars.known.iter();
        if let Some(at) = known.clone().position(|calendar| calendar.name == name) {
            let mut look = self.calendars.look(at);
            match change {
                Change::Hue(hue) => look.hue = hue,
                Change::Shown(shown) => look.shown = shown,
            }
            if let Some(kept) = self.calendars.looks.get_mut(at) {
                *kept = look;
            }
        }
        self.go(self.day);
    }

    /// A calendar's tick, the dot that opens its colours, and the colours
    /// when they are open.
    fn look_of<'a>(
        &'a self,
        id: u64,
        at: usize,
        name: &'a str,
    ) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
        let send = move |message| Message::Calendar(id, message);
        let look = self.calendars.look(at);
        let open = self.colours.as_deref() == Some(name);
        let opens = CalendarMessage::Colours((!open).then(|| name.to_string()));
        let dot = button(style::calendar::dot(look.hue))
            .padding(space::XS)
            .style(style::toggle(open))
            .on_press(send(opens));
        let dot = container(dot).id(colour_id(id, name));
        let owned = name.to_string();
        let tick = checkbox(look.shown)
            .label(name)
            .size(measure::TICK)
            .text_size(size::LABEL)
            .style(style::tick)
            .on_toggle(move |shown| send(CalendarMessage::Shown(owned.clone(), shown)));
        let mine = row![dot, tick]
            .spacing(space::M)
            .align_y(Alignment::Center)
            .into();
        let choices = open.then(|| {
            let mut choices = row![].spacing(space::S);
            for hue in Hue::ALL {
                let words = row![style::calendar::dot(hue), label(hue.name())]
                    .spacing(space::S)
                    .align_y(Alignment::Center);
                let choose = CalendarMessage::Hue(name.to_string(), hue);
                choices = choices.push(
                    button(words)
                        .padding(Padding::from([space::XXS, space::L]))
                        .style(style::toggle(hue == look.hue))
                        .on_press(send(choose)),
                );
            }
            choices.wrap().into()
        });
        (mine, choices)
    }

    pub(super) fn calendars_view(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Calendar(id, message);
        let mut known = column![heading("Your calendars", "read only")].spacing(space::S);
        let shown = self.calendars.known.iter().zip(&self.calendars.feeds);
        for (at, (calendar, cached)) in shown.enumerate() {
            let (mine, choices) = self.look_of(id, at, &calendar.name);
            let name = container(mine).width(Length::FillPortion(2));
            let mut fetched = Calendars::fetched_words(cached, &self.zone, self.now);
            if !self.calendars.look(at).shown {
                fetched.push_str(", hidden");
            }
            let fetched = container(meta(fetched)).width(Length::FillPortion(2));
            let end: Element<'_, Message> = if calendar.added {
                button(label("Remove").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::L]))
                    .style(style::quiet)
                    .on_press(send(CalendarMessage::Remove(calendar.name.clone())))
                    .into()
            } else {
                meta("from settings.toml")
            };
            let end = container(end)
                .width(Length::FillPortion(1))
                .align_x(Alignment::End);
            let line = row![name, fetched, end].align_y(Alignment::Center);
            known = known.push(line.spacing(space::L).height(measure::ROW));
            if let Some(choices) = choices {
                known = known.push(choices);
            }
        }
        let how = "Untick a calendar to hide its events everywhere. It is still fetched and kept. The dot picks its colour.";
        let known = known.push(meta(how));
        let known = (!self.calendars.known.is_empty()).then_some(known);
        let mut steps = column![].spacing(space::M);
        for (service, words) in STEPS {
            let service = label(service).font(style::ui_strong());
            steps = steps.push(column![service, label(words)].spacing(space::XXS));
        }
        let field = |field: LinkField, hint: &'static str, value: &str| {
            text_input(hint, value)
                .id(field.id(id))
                .on_submit(send(CalendarMessage::Add))
                .size(size::BODY)
                .padding(Padding::from([space::XS, space::M]))
                .style(style::input)
        };
        let name = field(LinkField::Name, "Name, such as Work", &self.form.name)
            .on_input(move |name| send(CalendarMessage::Name(name)))
            .width(Length::FillPortion(1));
        let link = field(
            LinkField::Link,
            "Private link, shown as dots",
            self.form.link.typed(),
        )
        .secure(true)
        .on_input(move |link| send(CalendarMessage::Link(Secret::new(link))))
        .width(Length::FillPortion(2));
        let add = button(label("Add").style(style::inherit))
            .padding(Padding::from([space::XS, space::XL]))
            .style(style::primary)
            .on_press(send(CalendarMessage::Add));
        let secret = "Anyone who holds the link can read the calendar. It is kept in a file only your account can read, and is not shown again. Nothing is fetched until you press Add, and nothing is ever written to a calendar.";
        let form = container(
            column![
                heading("Add a calendar", "with its private iCal link"),
                steps,
                row![name, link, add]
                    .spacing(space::M)
                    .align_y(Alignment::Center),
                meta(secret),
            ]
            .spacing(space::XL),
        )
        .padding(Padding::from([space::L, space::XL]))
        .style(style::well(true));
        let page = column![known, form]
            .spacing(space::HUGE)
            .max_width(measure::READING);
        scrollable(container(page).padding(Padding::default().right(space::XL)))
            .direction(style::scroll_direction())
            .style(style::scrollbar)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}
