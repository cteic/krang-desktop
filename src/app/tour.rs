//! `KRANG_SELFTEST=tour` plays a script on the window, for recording a demo.
//!
//! `KRANG_TOUR` names the script: `script` has its cues. `stage` gives the
//! window the clicks and keys and draws the pointer. `KRANG_TOUR_OUT` names
//! a file, or a pipe, that takes the pictures: raw RGBA, one after another,
//! `KRANG_TOUR_FPS` (15) to a second of the recording and
//! `KRANG_TOUR_SCALE` (2) pixels to a point.
//!
//! The time of a tour is counted in pictures. A slow machine takes longer
//! to play it, and the recording is as smooth as on a fast one.
//!
//! A tour runs only when every program the app can start is a stand-in
//! (`stand_ins`). It never presses a button that answers a request or posts
//! a review: `allow` answers through the same door as the other self-tests.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

use iced::advanced::mouse;
use iced::keyboard::{Key, Modifiers, key};
use iced::{Element, Event, Point, Size};

use super::Message;
use super::selftest::{Step, told_permit};
pub use doors::{answer, heard, ready};
use hand::{Label, eased, found, pressed};
use script::{Cue, Place};

mod doors;
mod hand;
mod pointer;
mod script;
mod stage;
#[cfg(test)]
mod tests;

/// Buttons a tour never presses: they answer a request or post a review.
const NEVER: [&str; 4] = [
    ALLOW,
    "Post this comment to GitHub",
    "Approve on GitHub",
    "Request changes on GitHub",
];
const ALLOW: &str = "Allow once";
/// How near to one of those the pointer may press.
const CLEAR: f32 = 16.0;
/// How long a place may take to come into the window.
const PATIENCE: Duration = Duration::from_secs(20);
/// How far the pointer goes in a second, and the least and most it takes.
const SPEED: f32 = 900.0;
const MOVE: (f32, f32) = (0.35, 0.8);

/// What the hand does in one tick.
#[derive(Debug, Clone, PartialEq)]
enum Beat {
    Rest,
    To(Point),
    Down,
    Up,
    /// Down and up, this many times over.
    Click(u8),
    Wheel(f32),
    Letter(char),
    Press(Key, Modifiers),
    Answer,
}

pub struct Director {
    cues: VecDeque<(usize, Cue)>,
    beats: VecDeque<Beat>,
    waiting: Option<Instant>,
    pub pointer: Point,
    /// Something open over the window is under the pointer.
    pub covered: bool,
    /// What the tour has for the app, until the stage passes it on.
    pub said: Vec<Step>,
    tick: u32,
    last: Option<Instant>,
    pressed: Option<u32>,
    key: Option<(String, u32)>,
    fps: u32,
    scale: f32,
    rolling: bool,
    due: bool,
    over: bool,
    out: Option<File>,
    pictures: u32,
}

fn number(name: &str, or: f32) -> f32 {
    let set = std::env::var(name).ok().and_then(|set| set.parse().ok());
    set.filter(|set| *set > 0.0).unwrap_or(or)
}

impl Director {
    /// Reads the script and opens the file for the pictures.
    pub fn open() -> Result<Rc<RefCell<Self>>, String> {
        ready()?;
        let file = std::env::var_os("KRANG_TOUR").ok_or("KRANG_TOUR names no script")?;
        let script = std::fs::read_to_string(&file).map_err(|error| error.to_string())?;
        let out = std::env::var_os("KRANG_TOUR_OUT").map(|out| {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(out);
            file.map_err(|error| error.to_string())
        });
        let mut director = Self::new(script::parse(&script)?);
        director.out = out.transpose()?;
        director.fps = number("KRANG_TOUR_FPS", 15.0) as u32;
        director.scale = number("KRANG_TOUR_SCALE", 2.0);
        Ok(Rc::new(RefCell::new(director)))
    }

    fn new(cues: Vec<(usize, Cue)>) -> Self {
        Self {
            cues: cues.into(),
            beats: VecDeque::new(),
            waiting: None,
            pointer: Point::new(700.0, 470.0),
            covered: false,
            said: Vec::new(),
            tick: 0,
            last: None,
            pressed: None,
            key: None,
            fps: 15,
            scale: 2.0,
            rolling: true,
            due: false,
            over: false,
            out: None,
            pictures: 0,
        }
    }

    pub fn cursor(&self) -> mouse::Cursor {
        mouse::Cursor::Available(self.pointer)
    }

    /// The pointer for what is under anything open over the window.
    pub fn cursor_under(&self) -> mouse::Cursor {
        match self.covered {
            true => mouse::Cursor::Unavailable,
            false => self.cursor(),
        }
    }

    pub fn since_press(&self) -> Option<u32> {
        self.pressed.map(|at| self.tick - at)
    }

    pub fn key_shown(&self) -> Option<&str> {
        let shown = self.key.as_ref().filter(|(_, until)| self.tick < *until);
        shown.map(|(name, _)| name.as_str())
    }

    pub fn is_due(&self, now: Instant) -> bool {
        !self.over
            && self
                .last
                .is_none_or(|last| now > last && now >= self.next())
    }

    pub fn next(&self) -> Instant {
        let every = Duration::from_secs(1) / self.fps.max(1);
        self.last.map_or_else(Instant::now, |last| last + every)
    }

    /// Whether this drawing is one to keep, and at what scale.
    pub fn wants_picture(&mut self) -> Option<f32> {
        let due = std::mem::take(&mut self.due);
        (due && self.rolling && self.out.is_some()).then_some(self.scale)
    }

    pub fn keep(&mut self, size: Size<u32>, pixels: &[u8]) {
        if self.pictures == 0 {
            println!("tour_picture {}x{}", size.width, size.height);
        }
        self.pictures += 1;
        let kept = self.out.as_mut().map(|out| out.write_all(pixels));
        if let Some(Err(error)) = kept {
            self.stop(&format!("could not keep a picture: {error}"));
        }
    }

    /// Ends a tour that cannot go on. What follows would be of a window the
    /// script did not expect, so nothing more is recorded.
    fn stop(&mut self, why: &str) {
        eprintln!("krang-desktop: the tour stopped: {why}");
        println!("tour_failed {why}");
        self.over = true;
        self.out = None;
        self.said.push(Step::Finish);
    }

    fn ticks(&self, seconds: f32) -> usize {
        (seconds * self.fps as f32).round().max(1.0) as usize
    }

    /// One step of the tour, and the events it gives the window.
    pub fn tick(&mut self, labels: &[Label], now: Instant) -> Vec<Event> {
        self.last = Some(now);
        self.tick += 1;
        self.due = true;
        while self.beats.is_empty() {
            let Some((line, cue)) = self.cues.front().cloned() else {
                self.over = true;
                println!("tour_pictures {}", self.pictures);
                self.said.push(Step::Finish);
                return Vec::new();
            };
            match self.begin(&cue, labels) {
                Ok(true) => {
                    self.waiting = None;
                    self.cues.pop_front();
                }
                // Not there yet. The window has until `PATIENCE` is up.
                Ok(false) if self.waiting.get_or_insert(now).elapsed() < PATIENCE => {
                    return Vec::new();
                }
                Ok(false) => {
                    let seen: Vec<&str> = labels.iter().map(|it| it.words.as_str()).collect();
                    self.stop(&format!("line {line} waited too long: {cue:?} in {seen:?}"));
                    return Vec::new();
                }
                Err(why) => {
                    self.stop(&format!("line {line}: {why}"));
                    return Vec::new();
                }
            }
        }
        let beat = self.beats.pop_front().unwrap_or(Beat::Rest);
        if matches!(beat, Beat::Down | Beat::Click(_))
            && let Some(label) = labels.iter().find(|label| self.forbids(label))
        {
            self.stop(&format!("a tour does not press \"{}\"", label.words));
            return Vec::new();
        }
        self.play(beat)
    }

    /// Whether a press here could reach a button no tour may press.
    fn forbids(&self, label: &Label) -> bool {
        NEVER.contains(&label.words.as_str()) && label.bounds.expand(CLEAR).contains(self.pointer)
    }

    /// Lays out the beats of a cue, or says that its place is not there yet.
    fn begin(&mut self, cue: &Cue, labels: &[Label]) -> Result<bool, String> {
        let rest = |director: &mut Self, seconds: f32| {
            let ticks = director.ticks(seconds);
            director.beats.extend(vec![Beat::Rest; ticks]);
        };
        match cue {
            Cue::Wait(ms) => rest(self, *ms as f32 / 1000.0),
            Cue::Await { words, gone } => {
                let there = labels.iter().any(|label| label.words.contains(words));
                return Ok(there != *gone);
            }
            Cue::Roll(rolling) => self.rolling = *rolling,
            Cue::Point(place) => return Ok(self.go(place, labels)),
            Cue::Click { place, times } => {
                if !self.go(place, labels) {
                    return Ok(false);
                }
                rest(self, 0.15);
                self.beats.push_back(Beat::Click(*times));
                rest(self, 0.25);
            }
            Cue::Drag(by) => {
                let from = self.pointer;
                self.beats.push_back(Beat::Down);
                self.travel(from, from + *by);
                self.beats.push_back(Beat::Up);
            }
            Cue::Scroll(far) => {
                let ticks = self.ticks((far.abs() / SPEED).clamp(0.4, 1.6));
                let mut gone = 0.0;
                for at in 1..=ticks {
                    let reached = far * eased(at as f32 / ticks as f32);
                    self.beats.push_back(Beat::Wheel(gone - reached));
                    gone = reached;
                }
            }
            Cue::Type(words) => self.beats.extend(words.chars().map(Beat::Letter)),
            Cue::Press(key, modifiers) => {
                self.beats.push_back(Beat::Press(key.clone(), *modifiers));
                rest(self, 0.2);
            }
            Cue::Break => {
                self.said.push(Step::Break);
                rest(self, 0.2);
            }
            Cue::Allow => {
                if told_permit().is_none() {
                    return Err(String::from("KRANG_SELFTEST_PERMIT gives no answer"));
                }
                let button = Place::Words {
                    words: String::from(ALLOW),
                    nth: 1,
                    offset: None,
                };
                if !self.go(&button, labels) {
                    return Ok(false);
                }
                rest(self, 0.3);
                self.beats.push_back(Beat::Answer);
                rest(self, 0.25);
            }
        }
        Ok(true)
    }

    /// Sends the pointer to a place, when the place is in the window.
    fn go(&mut self, place: &Place, labels: &[Label]) -> bool {
        let Some(to) = found(place, labels) else {
            return false;
        };
        self.travel(self.pointer, to);
        true
    }

    fn travel(&mut self, from: Point, to: Point) {
        let way = to - from;
        let far = way.x.hypot(way.y);
        if far < 1.0 {
            return;
        }
        let ticks = self.ticks((far / SPEED).clamp(MOVE.0, MOVE.1));
        let steps = (1..=ticks).map(|at| from + way * eased(at as f32 / ticks as f32));
        self.beats.extend(steps.map(Beat::To));
    }

    fn play(&mut self, beat: Beat) -> Vec<Event> {
        let button = mouse::Button::Left;
        let down = Event::Mouse(mouse::Event::ButtonPressed(button));
        let up = Event::Mouse(mouse::Event::ButtonReleased(button));
        if matches!(beat, Beat::Down | Beat::Click(_) | Beat::Answer) {
            self.pressed = Some(self.tick);
        }
        match beat {
            Beat::Rest => Vec::new(),
            Beat::To(position) => {
                self.pointer = position;
                vec![Event::Mouse(mouse::Event::CursorMoved { position })]
            }
            Beat::Down => vec![down],
            Beat::Up => vec![up],
            Beat::Click(times) => (0..times)
                .flat_map(|_| [down.clone(), up.clone()])
                .collect(),
            Beat::Wheel(y) => {
                let delta = mouse::ScrollDelta::Pixels { x: 0.0, y };
                vec![Event::Mouse(mouse::Event::WheelScrolled { delta })]
            }
            Beat::Letter(letter) => {
                let key = match letter {
                    ' ' => Key::Named(key::Named::Space),
                    letter => Key::Character(letter.to_string().into()),
                };
                pressed(key, Modifiers::empty(), Some(letter.to_string()))
            }
            Beat::Press(key, modifiers) => {
                let until = self.tick + self.ticks(1.1) as u32;
                self.key = Some((script::written(&key, modifiers), until));
                let text = match &key {
                    _ if modifiers.logo() || modifiers.control() => None,
                    Key::Character(letter) => Some(letter.to_string()),
                    Key::Named(key::Named::Enter) => Some(String::from("\r")),
                    _ => None,
                };
                pressed(key, modifiers, text)
            }
            Beat::Answer => {
                self.said.push(Step::Answer);
                Vec::new()
            }
        }
    }
}

pub fn around<'a>(
    window: Element<'a, Message>,
    director: &Rc<RefCell<Director>>,
) -> Element<'a, Message> {
    stage::stage(window, director.clone())
}
