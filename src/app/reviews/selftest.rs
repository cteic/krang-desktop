//! The self-test's hand on the review screen: it opens a review and
//! presses keys on it, for pictures and for timing the scroll. It runs
//! only under `KRANG_SELFTEST`, and no key here posts. It also opens the
//! pages that commit, push and open a pull request, up to what they show.

use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::text_editor::{Action, Edit};

use super::super::selftest::Step;
use super::super::{App, Body, Message, Pinned};
use super::screen::{Loaded, Screen, ScreenMessage, for_test};
use super::ship::{ShipMessage, Step as Towards};
use super::{ReviewsMessage, ReviewsPane, Selected};

/// How many steps the scroll is timed over, and how far each goes.
const STEPS: usize = 300;
const STEP: f32 = 120.0;

fn again(after: u64, number: u32) -> Task<Message> {
    let wait = tokio::time::sleep(Duration::from_millis(after));
    Task::perform(wait, move |()| Message::SelfTest(Step::Show(number)))
}

fn typed(words: &str) -> Action {
    Action::Edit(Edit::Paste(std::sync::Arc::new(words.to_string())))
}

/// What a letter of the script does. Small letters and brackets are the
/// screen's own keys.
fn messages(key: char) -> Vec<ScreenMessage> {
    match key {
        'T' => for_test::note(typed("What keeps a blank end date from the range check?")),
        'K' => for_test::labelled(),
        'L' => for_test::look(typed("Please look at the note on the range check.")),
        key => {
            let key = iced::keyboard::Key::Character(key.to_string().into());
            let act = super::screen::act(&key, iced::keyboard::Modifiers::empty());
            act.map(ScreenMessage::Act).into_iter().collect()
        }
    }
}

fn pane(app: &mut App) -> Option<(u64, &mut ReviewsPane)> {
    let mut panes = app.panes.iter_mut();
    panes.find_map(|(id, pane)| match &mut pane.body {
        Body::Reviews(reviews) => Some((*id, reviews.as_mut())),
        _ => None,
    })
}

/// `41]nv` opens pull request 41 and presses `]`, `n` and `v`. `branch`
/// instead of a number opens the first local branch. `S` pretends that an
/// older version of the file was viewed, `T` writes a note, `K` marks the
/// open note a follow-up and a bug of high severity and leaves it open, `L` asks for
/// the page that shows what would be posted, and `M` times the scroll.
pub fn show(app: &mut App, script: &str, number: u32) -> Task<Message> {
    let (what, keys) = match script.strip_prefix("branch") {
        Some(keys) => (None, keys),
        None => {
            let digits = script.trim_end_matches(|c: char| !c.is_ascii_digit());
            (digits.parse::<u32>().ok(), &script[digits.len()..])
        }
    };
    let Some((id, reviews)) = pane(app) else {
        let reviews = Task::done(Message::Pinned(Pinned::Reviews));
        return Task::batch([reviews, again(200, number)]);
    };
    let Some(screen) = &mut reviews.screen else {
        let row = match what {
            None => reviews.first(true),
            Some(wanted) => {
                let repos = reviews.projects.iter().filter_map(super::Project::repo);
                let mut rows = repos.map(|repo| Selected::Pull(repo.slug(), wanted));
                rows.find(|row| reviews.target(row).is_some())
            }
        };
        let read = row.map(|row| Task::done(Message::Reviews(id, ReviewsMessage::Read(row))));
        let read = read.unwrap_or_else(Task::none);
        return Task::batch([read, again(300, number)]);
    };
    if matches!(screen.loaded, Loaded::Reading) {
        return again(100, number);
    }
    let serial = screen.serial;
    if number == 0 {
        let mut presses = Task::none();
        for key in keys.chars().filter(|key| *key != 'M') {
            if key == 'S' {
                for_test::older(screen);
            }
            for message in messages(key) {
                let message = Message::Reviews(id, ReviewsMessage::Screen(serial, message));
                presses = presses.chain(Task::done(message));
            }
        }
        return match keys.contains('M') {
            true => Task::batch([presses, again(1500, 1)]),
            false => presses,
        };
    }
    scroll(app, id)
}

/// `commit`, `push` and `open` show the page of that step for the first
/// local branch. `commit-shown` and `open-shown` go on to the page that
/// shows what would happen, and nothing here goes past it.
pub fn ship(app: &mut App, script: &str, number: u32) -> Task<Message> {
    let again = again(200, number);
    let Some((id, reviews)) = pane(app) else {
        return Task::batch([Task::done(Message::Pinned(Pinned::Reviews)), again]);
    };
    let (name, shown) = match script.strip_suffix("-shown") {
        Some(name) => (name, true),
        None => (script, false),
    };
    let step = match name {
        "commit" => Towards::Commit,
        "push" => Towards::Push,
        _ => Towards::Open,
    };
    let send = move |message| Task::done(Message::Reviews(id, message));
    let Some(ship) = &reviews.ship else {
        let next = match (&reviews.selected, &reviews.detail) {
            (None, _) => reviews.first(true).map(ReviewsMessage::Select),
            (Some(_), None) => None,
            (Some(_), Some(_)) => Some(ReviewsMessage::Begin(step)),
        };
        return Task::batch([next.map_or_else(Task::none, send), again]);
    };
    if step == Towards::Commit && ship.files.is_none() {
        return again;
    }
    let mut messages = Vec::new();
    if step == Towards::Commit {
        // What was staged is left out, so the page has to say so.
        let staged = ship.files.iter().flatten().filter(|file| file.staged);
        messages.extend(staged.map(|file| ShipMessage::Tick(file.path.clone(), false)));
        let words = "fix(import): keep a row with a blank end date\n\nThe range check runs only when both dates are there.";
        messages.push(ShipMessage::Typed(typed(words)));
    }
    if shown {
        messages.push(ShipMessage::Look);
    }
    let serial = ship.serial;
    let sent = messages
        .into_iter()
        .map(|message| send(ReviewsMessage::Ship(serial, message)));
    sent.fold(Task::none(), Task::chain)
}

/// One step of the timed scroll, and what came out of it after the last.
fn scroll(app: &mut App, id: u64) -> Task<Message> {
    let (available, mode) = (app.available.clone(), app.mode);
    let started = Instant::now();
    let Some((_, reviews)) = pane(app) else {
        return Task::none();
    };
    let built = reviews.view(id, &available, mode);
    let built = (started.elapsed(), drop(built)).0;
    let Some(screen) = reviews.screen.as_deref_mut() else {
        return Task::none();
    };
    let lines = screen.page.sheet.lines.len();
    let task = Screen::scroll_by(screen, id, STEP);
    let Some(selftest) = app.selftest.as_mut() else {
        return Task::none();
    };
    if selftest.timed(started, built) < STEPS {
        return Task::batch([task, again(24, 1)]);
    }
    println!("review_scroll_lines {lines}");
    selftest.report_timed("review_scroll");
    task
}
