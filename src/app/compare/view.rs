//! How the Compare pane looks: the prompt and the agents to tick, then a
//! column per answer, or the eval sets and their table of results.

use iced::widget::{
    Column, Space, button, checkbox, column, container, row, scrollable, text, text_editor,
    text_input,
};
use iced::{Alignment, Element, Length, Padding};

use crate::chat::Agent;
use crate::compare::{self as model, Answer, EvalRun, Verdict};
use crate::style::{self, measure, size, space};

use super::{CompareMessage, ComparePane, Page};
use crate::app::Message;

fn label<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::LABEL)
}

fn meta<'a>(words: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(words).size(size::META).style(style::muted)
}

fn heading<'a>(words: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    container(text(words).size(size::HEADING).font(style::ui_strong()))
        .padding(Padding::default().top(space::L))
        .into()
}

fn press<'a>(words: &'a str, message: Option<Message>) -> iced::widget::Button<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::secondary)
        .on_press_maybe(message)
}

fn main_press<'a>(words: &'a str, message: Option<Message>) -> iced::widget::Button<'a, Message> {
    button(label(words).style(style::inherit))
        .padding(Padding::from([space::XXS, space::L]))
        .style(style::primary)
        .on_press_maybe(message)
}

/// The words and tone of a verdict, for a cell of the table.
fn verdict_text<'a>(verdict: &Verdict) -> iced::widget::Text<'a> {
    let tone = match verdict {
        Verdict::Pass => style::ok,
        Verdict::Fail(_) => style::bad,
        Verdict::Waiting | Verdict::NotRun(_) => style::muted,
    };
    label(verdict.word()).font(style::ui_medium()).style(tone)
}

impl ComparePane {
    pub fn view(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Compare(id, message);
        let part = |words: &'static str, page: Page| -> Element<'_, Message> {
            button(label(words).font(style::ui_medium()).style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::segment(self.page == page))
                .on_press(send(CompareMessage::Show(page)))
                .into()
        };
        let pages = container(
            row![
                part("One prompt", Page::Prompt),
                part("Eval sets", Page::Evals)
            ]
            .spacing(space::XXS),
        )
        .padding(space::XXS)
        .style(style::segments);
        let keep = checkbox(self.local_only)
            .label("Keep on this Mac")
            .size(measure::TICK)
            .text_size(size::LABEL)
            .style(style::tick)
            .on_toggle(move |keep| send(CompareMessage::Keep(keep)));
        let head = row![
            pages,
            Space::new().width(Length::Fill),
            keep,
            button(label("Refresh").style(style::inherit))
                .padding(Padding::from([space::XXS, space::L]))
                .style(style::quiet)
                .on_press(send(CompareMessage::Refresh)),
        ]
        .spacing(space::L)
        .align_y(Alignment::Center);
        let mut body = column![head, self.agents(id)].spacing(space::M);
        if let Some(notice) = &self.notice {
            body = body.push(label(notice.as_str()).style(style::wait));
        }
        body = match self.page {
            Page::Prompt => self.prompt_page(id, body),
            Page::Evals => self.eval_page(id, body),
        };
        scrollable(
            container(body)
                .width(Length::Fill)
                .padding(Padding::from([space::L, space::XL])),
        )
        .direction(style::scroll_direction())
        .style(style::scrollbar)
        .height(Length::Fill)
        .into()
    }

    /// Every agent, four to a line: a tick, its model, or why it is out.
    fn agents(&self, id: u64) -> Element<'_, Message> {
        let send = move |message| Message::Compare(id, message);
        let mut lines = column![meta(format!(
            "Tick {} to {} agents. Each runs read only, in an empty folder, on its own login or the key you chose for it in Settings.",
            model::LEAST,
            model::MOST
        ))]
        .spacing(space::S);
        for four in Agent::ALL.chunks(4) {
            let mut line = row![].spacing(space::L);
            for agent in four.iter().copied() {
                let why = self.why_not(agent);
                let ticked = self.picked.contains(&agent);
                let tick = checkbox(ticked)
                    .label(agent.label())
                    .size(measure::TICK)
                    .text_size(size::LABEL)
                    .style(style::tick)
                    .on_toggle_maybe(
                        (why.is_none() || ticked)
                            .then_some(move |on| send(CompareMessage::Tick(agent, on))),
                    );
                let under: Element<'_, Message> = match (&why, ticked) {
                    (Some(why), _) => meta(why.clone()).into(),
                    (None, true) => {
                        let model = self
                            .model_of(agent)
                            .unwrap_or_else(|| String::from("Default model"));
                        let can = !self.model_choices(agent).is_empty() && !self.is_running();
                        button(meta(model).style(style::inherit))
                            .padding(Padding::from([space::NONE, space::XS]))
                            .style(style::quiet)
                            .on_press_maybe(can.then_some(send(CompareMessage::NextModel(agent))))
                            .into()
                    }
                    (None, false) => meta("").into(),
                };
                let cell = column![tick, container(under).clip(true)]
                    .spacing(space::XXS)
                    .width(Length::Fill);
                line = line.push(cell);
            }
            lines = lines.push(line);
        }
        container(lines)
            .padding(Padding::from([space::M, space::L]))
            .width(Length::Fill)
            .style(style::well(false))
            .into()
    }

    fn prompt_page<'a>(&'a self, id: u64, body: Column<'a, Message>) -> Column<'a, Message> {
        let send = move |message| Message::Compare(id, message);
        let editor = text_editor(&self.prompt)
            .placeholder("One prompt for every ticked agent")
            .height(96)
            .size(size::BODY)
            .padding(space::M)
            .style(style::composer)
            .on_action(move |action| send(CompareMessage::Draft(action)));
        let running = self.is_running();
        let run = match running {
            true => press("Stop", Some(send(CompareMessage::Stop))),
            false => main_press("Run", Some(send(CompareMessage::Run))),
        };
        let mut acts = row![run].spacing(space::L).align_y(Alignment::Center);
        if let Some(why) = self.cannot_run().filter(|_| !running) {
            acts = acts.push(meta(why));
        }
        let mut body = body.push(editor).push(acts);
        if let Some(run) = &self.run {
            if run.local_only {
                body = body.push(meta("This prompt was kept on this Mac."));
            }
            let mut columns = row![].spacing(space::M);
            for (place, answer) in run.answers.iter().enumerate() {
                let best = run.best == Some(place);
                columns = columns.push(self.answer_column(id, place, answer, best));
            }
            body = body.push(columns);
        }
        self.past_list(id, body)
    }

    fn answer_column<'a>(
        &'a self,
        id: u64,
        place: usize,
        answer: &'a Answer,
        best: bool,
    ) -> Element<'a, Message> {
        let send = move |message| Message::Compare(id, message);
        let running = self.is_running() && answer.elapsed_ms.is_none() && answer.failed.is_none();
        let time = match (running, answer.elapsed_ms) {
            (true, _) => String::from("running"),
            (false, Some(ms)) => model::time_words(ms),
            (false, None) => String::from("not started"),
        };
        let mut column = column![
            label(answer.agent.label()).font(style::ui_strong()),
            meta(answer.model_words()),
            row![
                meta(time).font(style::mono()),
                meta(model::cost_words(&answer.usage)).font(style::mono()),
            ]
            .spacing(space::L),
            meta(model::token_words(&answer.usage)).font(style::mono()),
        ]
        .spacing(space::XXS);
        if let Some(failed) = &answer.failed {
            column = column.push(label(failed.as_str()).style(style::bad));
        }
        let said = match answer.text.is_empty() {
            true if running => meta("Waiting for the first words..."),
            true => meta("No answer."),
            false => label(answer.text.as_str()),
        };
        column = column.push(container(said).padding(Padding::default().top(space::S)));
        if !running {
            let mut marks = row![
                button(label("Best").style(style::inherit))
                    .padding(Padding::from([space::XXS, space::M]))
                    .style(style::toggle(best))
                    .on_press(send(CompareMessage::Best(place)))
            ]
            .spacing(space::XXS)
            .align_y(Alignment::Center);
            marks = marks.push(Space::new().width(space::M));
            for score in 1..=5u8 {
                let chosen = answer.score == Some(score);
                marks = marks.push(
                    button(label(score.to_string()).style(style::inherit))
                        .padding(Padding::from([space::XXS, space::S]))
                        .style(style::toggle(chosen))
                        .on_press(send(CompareMessage::Score(place, score))),
                );
            }
            column = column.push(container(marks).padding(Padding::default().top(space::S)));
        }
        container(column)
            .width(Length::Fill)
            .padding(Padding::from([space::M, space::L]))
            .style(style::well(best))
            .into()
    }

    fn past_list<'a>(&'a self, id: u64, body: Column<'a, Message>) -> Column<'a, Message> {
        if self.past.is_empty() {
            return body;
        }
        let mut body = body.push(heading("Earlier runs"));
        for record in &self.past {
            let agents: Vec<&str> = record.agents().iter().map(|agent| agent.label()).collect();
            let mut about = agents.join(", ");
            if record.local_only() {
                about.push_str(" · kept on this Mac");
            }
            let open = self.shown_id() == Some(record.id());
            let line = row![
                container(
                    label(record.title())
                        .wrapping(text::Wrapping::None)
                        .style(style::inherit)
                )
                .width(Length::Fill)
                .clip(true),
                meta(about),
            ]
            .spacing(space::L)
            .align_y(Alignment::Center);
            body = body.push(
                button(line)
                    .width(Length::Fill)
                    .padding(Padding::from([space::S, space::L]))
                    .style(style::list_row(open))
                    .on_press(Message::Compare(
                        id,
                        CompareMessage::Reopen(record.id().to_string()),
                    )),
            );
        }
        body
    }

    fn shown_id(&self) -> Option<&str> {
        match self.page {
            Page::Prompt => self.run.as_ref().map(|run| run.id.as_str()),
            Page::Evals => self.eval.as_ref().map(|eval| eval.id.as_str()),
        }
    }

    fn eval_page<'a>(&'a self, id: u64, body: Column<'a, Message>) -> Column<'a, Message> {
        let send = move |message| Message::Compare(id, message);
        let mut sets = column![].spacing(space::XXS);
        if self.sets.is_empty() {
            sets = sets.push(meta(
                "No eval sets yet. Name one below, then add cases to it.",
            ));
        }
        for set in &self.sets {
            let chosen = self.set.as_deref() == Some(set.id.as_str());
            let mut about = match set.cases.len() {
                1 => String::from("1 case"),
                count => format!("{count} cases"),
            };
            if set.local_only {
                about.push_str(" · kept on this Mac");
            }
            if !set.commands().is_empty() {
                about.push_str(" · runs commands");
            }
            sets = sets.push(
                button(
                    row![
                        label(set.name.as_str())
                            .font(style::ui_medium())
                            .style(style::inherit)
                            .width(Length::Fill),
                        meta(about)
                    ]
                    .spacing(space::L),
                )
                .width(Length::Fill)
                .padding(Padding::from([space::S, space::L]))
                .style(style::list_row(chosen))
                .on_press(send(CompareMessage::PickSet(set.id.clone()))),
            );
        }
        let mut body = body.push(sets);
        if let Some(set) = self.chosen_set() {
            let mut cases = column![].spacing(space::XS);
            for case in &set.cases {
                let checks: Vec<String> = case.checks.iter().map(|check| check.line()).collect();
                cases = cases.push(
                    column![
                        row![
                            label(case.name.as_str()).font(style::ui_medium()),
                            label(crate::chat::event::one_line(&case.prompt))
                        ]
                        .spacing(space::L),
                        meta(checks.join(" · ")).font(style::mono()),
                    ]
                    .spacing(space::XXS),
                );
            }
            body = body.push(heading(set.name.as_str())).push(cases);
            let running = self.is_running();
            let acts = match running {
                true => row![press("Stop", Some(send(CompareMessage::Stop)))],
                false => row![main_press(
                    "Run the set on the ticked agents",
                    Some(send(CompareMessage::RunSet))
                )],
            };
            body = body.push(acts.spacing(space::L));
            if self.asking.as_deref() == Some(set.id.as_str()) {
                body = body.push(self.ask(id, set.commands()));
            }
        }
        if let Some(eval) = &self.eval {
            body = body.push(heading(format!("Results: {}", eval.set_name)));
            body = body.push(table(eval));
        }
        body = body.push(heading("Add to the eval sets"));
        let name = text_input("Name of a new set", &self.set_name)
            .size(size::LABEL)
            .padding(Padding::from([space::XS, space::M]))
            .style(style::input)
            .on_input(move |name| send(CompareMessage::SetName(name)))
            .on_submit(send(CompareMessage::NewSet));
        body = body.push(
            row![name, press("New set", Some(send(CompareMessage::NewSet)))]
                .spacing(space::L)
                .align_y(Alignment::Center),
        );
        if self.chosen_set().is_some() {
            let prompt = text_input("The case's prompt", &self.case_prompt)
                .size(size::LABEL)
                .padding(Padding::from([space::XS, space::M]))
                .style(style::input)
                .on_input(move |prompt| send(CompareMessage::CasePrompt(prompt)));
            let checks = text_editor(&self.case_checks)
                .placeholder("Checks, one a line: contains 42, pattern ^fn main, command grep -q 42 answer.txt")
                .height(72)
                .size(size::MONO)
                .font(style::mono())
                .padding(space::M)
                .style(style::composer)
                .on_action(move |action| send(CompareMessage::CaseChecks(action)));
            body = body.push(prompt).push(checks).push(press(
                "Add the case to this set",
                Some(send(CompareMessage::AddCase)),
            ));
        }
        self.past_list(id, body)
    }

    /// The question before a set's commands run for the first time.
    fn ask<'a>(&'a self, id: u64, commands: Vec<&'a str>) -> Element<'a, Message> {
        let send = move |message| Message::Compare(id, message);
        let mut said = column![label(
            "This set runs these commands on this Mac, each in a new folder that holds the answer as answer.txt. Run them?"
        )]
        .spacing(space::XS);
        for command in commands {
            said = said.push(text(command).size(size::MONO).font(style::mono()));
        }
        said = said.push(
            row![
                main_press("Allow and run", Some(send(CompareMessage::Allow))),
                press("Cancel", Some(send(CompareMessage::Cancel))),
            ]
            .spacing(space::L),
        );
        container(said)
            .padding(Padding::from([space::M, space::L]))
            .width(Length::Fill)
            .style(style::notice)
            .into()
    }
}

/// Cases down, agents across, then each agent's total and middle time.
fn table(eval: &EvalRun) -> Element<'_, Message> {
    let first = measure::PICKER;
    let mut head = row![label("Case").font(style::ui_strong()).width(first)].spacing(space::L);
    for agent in &eval.agents {
        head = head.push(
            label(agent.label())
                .font(style::ui_strong())
                .width(Length::Fill),
        );
    }
    let mut table = column![head].spacing(space::S);
    for (case, cells) in eval.cases.iter().zip(&eval.cells) {
        let mut line = row![
            label(case.name.as_str())
                .width(first)
                .wrapping(text::Wrapping::None)
        ]
        .spacing(space::L);
        for cell in cells {
            let mut said = column![verdict_text(&cell.verdict)].spacing(space::XXS);
            let why = match &cell.verdict {
                Verdict::Fail(why) | Verdict::NotRun(why) => Some(why.as_str()),
                _ => None,
            };
            if let Some(why) = why {
                said = said.push(meta(why));
            }
            if let Some(ms) = cell.answer.elapsed_ms {
                said = said.push(meta(model::time_words(ms)).font(style::mono()));
            }
            line = line.push(container(said).width(Length::Fill));
        }
        table = table.push(style::hline()).push(line);
    }
    let mut passed = row![label("Passed").font(style::ui_medium()).width(first)].spacing(space::L);
    let mut median =
        row![label("Median time").font(style::ui_medium()).width(first)].spacing(space::L);
    for place in 0..eval.agents.len() {
        passed = passed.push(
            label(format!("{} of {}", eval.passed(place), eval.cases.len()))
                .font(style::ui_medium())
                .width(Length::Fill),
        );
        let time = eval
            .median_ms(place)
            .map_or_else(|| String::from("none ran"), model::time_words);
        median = median.push(label(time).font(style::mono()).width(Length::Fill));
    }
    table = table.push(style::hline()).push(passed).push(median);
    container(table)
        .padding(Padding::from([space::M, space::L]))
        .width(Length::Fill)
        .style(style::well(false))
        .into()
}
