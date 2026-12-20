//! A scripted run for tests and benchmarks, chosen with `KRANG_SELFTEST`.
//! It needs no keyboard focus and no person: it drives the app through its
//! own messages, prints `name value` lines on standard output, and exits.
//!
//! | Scenario            | What it does                                              |
//! | ------------------- | --------------------------------------------------------- |
//! | `first-frame`       | Prints the time from process start to the first frame     |
//! | `hold`              | Stays open `KRANG_SELFTEST_SECONDS`, saves, exits         |
//! | `flood`             | Pings the pane titled `quiet` each second while the others print |
//! | `resize`            | Moves the first divider every frame and times the frames |
//! | `editor`            | Opens `KRANG_SELFTEST_NOTE`, types, searches the vault    |
//! | `terminal-latency`  | Types into the first terminal and times the echo         |
//! | `web`               | Waits for the first web pane to load                      |
//! | `showcase`          | Fills the chat pane, then holds; for screenshots          |
//! | `chat-scroll`       | Fills a chat past its pane and reports where it is scrolled |
//! | `tabs`              | Names a tab, moves it, saves it as a layout, prints the tabs |
//! | `files`             | Opens `KRANG_SELFTEST_DIR` in a files pane and times it   |
//! | `session`           | Sends one chat message and times the reply; run twice to see a resume |
//! | `tour`              | Plays a script with a pointer, for recording: see `tour.rs` |
//!
//! `KRANG_SELFTEST_SHOT=<file.bmp>` writes what the window has drawn to a
//! picture just before any scenario finishes. The app draws it itself, so
//! it works with the screen locked, where `screencapture` does not. Native
//! web views are not in it: they are drawn by the system, over the window.
//!
//! `KRANG_SELFTEST_FRAMES=<dir>` writes a numbered picture of the window
//! into `<dir>` about every `KRANG_SELFTEST_FRAME_MS` milliseconds (80 by
//! default) while any scenario runs, and the time of each in `frames.txt`.
//! `scripts/make-gif.py` turns them into a GIF.
//!
//! `showcase` sends two messages to the first chat pane, the second one
//! failing (`KRANG_SELFTEST_PROMPTS`, split on `|`, replaces them, and
//! `KRANG_SELFTEST_GAP_MS` sets the wait between sends), so a transcript with a tool step, code, a cost and an error is
//! on screen. `KRANG_SELFTEST_SHOW=palette` then opens the command palette
//! and `KRANG_SELFTEST_SHOW=switcher` the first editor's quick switcher.
//! `KRANG_SELFTEST_SHOW=allowance` presses Refresh allowance in a usage pane.
//! `KRANG_SELFTEST_SHOW=worklog` goes to the Worklog tab.
//! `KRANG_SELFTEST_SHOW=calendar` goes to the Calendar tab, or shows the
//! list of calendars when that tab is open already.
//! `KRANG_SELFTEST_SHOW=dashboard-stale` selects old issues on the
//! dashboard, and `dashboard-done` marks one done: both do nothing unless
//! the tracker is `scripts/fake-krang` with `FAKE_KRANG_DIR` set.
//! `KRANG_SELFTEST_SHOW=sessions` opens a made-up chat in every state and
//! shows the sessions list on the dashboard. `KRANG_SELFTEST_SHOW=note`
//! shows one of those chats with a note from another waiting as a card.
//! `KRANG_SELFTEST_SHOW=break` puts the work timer on a break, so the
//! cover is over the window. `KRANG_SELFTEST_SHOW=output` shows the first
//! worklog pane's view of hours beside agent run time.
//! `KRANG_SELFTEST_SHOW=work` opens the first ready issue in a work pane,
//! and `work-start` also starts a chat on it. `KRANG_SELFTEST_SHOW=plan`
//! shows a work pane's plan and `plan-end` the end of it.
//! `KRANG_SELFTEST_SHOW=document-changed` edits the first editor's file in
//! the pane and on disk, so the pane asks which to keep.
//! `KRANG_SELFTEST_SHOW=reviews`
//! shows the Reviews tab, `reviews-pull` opens its first pull request with
//! a failed check, `reviews-branch` its first local branch, and
//! `reviews-review` also reviews that branch. `reviews-feedback` shows
//! its PR feedback tab. `KRANG_SELFTEST_SHOW=ship-commit`,
//! `ship-push` and `ship-open` show the page of that step for the same
//! branch, and `ship-commit-shown` and `ship-open-shown` what it would do.
//! None commits, pushes or opens anything. `KRANG_SELFTEST_SHOW=permit`
//! waits for the first chat to show a permission request and leaves it on
//! screen. `KRANG_SELFTEST_PERMIT=allow` or `deny` then answers it as a
//! click on that button would. That variable does nothing in a normal run.
//! `KRANG_SELFTEST_SHOW=search` keeps made-up chats and searches them,
//! `search-none` finds nothing, and `search-open` opens the first result.
//!
//! `chat-scroll` opens a chat in a new tab, sends it messages until the
//! transcript is taller than the pane, and prints how much of it is out of
//! sight below the view: while a reply streams, and after it stops. Zero
//! means the newest line is showing. `KRANG_SELFTEST_SHOW=restored` sends
//! nothing and measures the chat that came back from the saved workspace.
//!
//! `tabs` prints the tab names as they are at the start, so a second run on
//! the same state shows what was restored. It then adds two tabs, names the
//! first `Planning` through the same messages a double click and typing
//! send, moves it one place right, saves it as a layout, prints the names
//! again and holds. `KRANG_SELFTEST_SHOW=rename` leaves the name field open.
//!
//! `files` first prints the folder and open folders of any files pane that
//! came back from the saved workspace. It then opens `KRANG_SELFTEST_DIR`
//! in a new tab, or with no folder named uses the files pane that is
//! there, and prints how long the listing took, how long the rows
//! took, and the time from a Page Down to the frame that shows it, sixty
//! times over. `KRANG_SELFTEST_OPEN` is a comma-separated list of paths
//! under the folder to click in turn, a folder before what is in it; the
//! panes of the tab are printed afterwards. `KRANG_SELFTEST_SHOW=restored`
//! opens nothing new.
//!
//! `projects` prints the projects and each tab's project as they are at the
//! start, so a second run on the same state shows what was restored. It
//! then opens each folder in `KRANG_SELFTEST_PROJECTS` (separated by
//! commas) as a project, makes the first a favourite, goes from project to
//! project twenty times, and prints the time from each request to the
//! frame that shows it. `KRANG_SELFTEST_SHOW=switcher` leaves the list of
//! projects open.
//!
//! `session` first prints how many transcript items the first Claude Code
//! chat came back with (`session_restored_items`) and whether it still has
//! the agent's session id (`session_resume_id_kept`), opening a new chat
//! when there is none. It then sends one message and prints the time from
//! Send to the first thing the agent adds to the transcript, and to the end
//! of the turn, then the session id, and exits. It looks at the chat once a
//! millisecond, so the times are that coarse. A second run on the same
//! `KRANG_STATE_DIR` shows what was restored and times a resumed turn. With
//! `scripts/fake-agent` the times are the app's own overhead and the start
//! of a shell script, not a provider.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::text_editor::{Action, Edit};

use crate::web::host::WebEvent;

use crate::shell::layout::{PaneKind, PaneSpec, TabSpec, Tree};

use super::chat::{ChatMessage, ChatPane};
use super::editor::EditorMessage;
use super::files::{FilesMessage, Nav};
use super::palette::{Command, NewPane};
use super::projects::ProjectMessage;
use super::scroll::{Locate, Place};
use super::shortcuts::Action as Shortcut;
use super::terminal::TerminalPane;
use super::tour::{self, Director};
use super::work::WorkMessage;
use super::{App, Body, Message, Pane};
use crate::shell::projects::name_of;

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Called first thing in `main`, so the first-frame time covers the app's
/// own start-up.
pub fn mark_process_start() {
    let _ = PROCESS_START.set(Instant::now());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    FirstFrame,
    Hold,
    Flood,
    Resize,
    Editor,
    TerminalLatency,
    Web,
    Showcase,
    ChatScroll,
    Tabs,
    Files,
    Projects,
    Session,
    Tour,
}

impl Plan {
    pub fn from_env() -> Option<Self> {
        Some(match std::env::var("KRANG_SELFTEST").ok()?.as_str() {
            "first-frame" => Plan::FirstFrame,
            "hold" => Plan::Hold,
            "flood" => Plan::Flood,
            "resize" => Plan::Resize,
            "editor" => Plan::Editor,
            "terminal-latency" => Plan::TerminalLatency,
            "web" => Plan::Web,
            "showcase" => Plan::Showcase,
            "chat-scroll" => Plan::ChatScroll,
            "tabs" => Plan::Tabs,
            "files" => Plan::Files,
            "projects" => Plan::Projects,
            "session" => Plan::Session,
            "tour" => {
                // Before the app starts, so nothing real is asked first.
                if let Err(why) = tour::ready() {
                    eprintln!("krang-desktop: no tour: {why}");
                    std::process::exit(2);
                }
                Plan::Tour
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub enum Step {
    Begin,
    Ping(u32),
    Type(u32),
    TerminalType(u32),
    Show(u32),
    Measured(&'static str, Place),
    Shot(iced::window::Screenshot),
    /// An event of a tour, for the window's own listeners.
    Heard(iced::Event, iced::event::Status),
    /// A tour answers the request on show.
    Answer,
    /// A tour puts the work timer on a break.
    Break,
    Frame(u32),
    FrameShot(u32, iced::window::Screenshot),
    Finish,
}

fn seconds() -> u64 {
    std::env::var("KRANG_SELFTEST_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(30)
}

fn after(delay: Duration, step: Step) -> Task<Message> {
    Task::perform(tokio::time::sleep(delay), move |()| {
        Message::SelfTest(step.clone())
    })
}

fn report(name: &str, value: impl std::fmt::Display) {
    println!("{name} {value}");
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e3
}

/// Median, 99th percentile and largest of a set of times, in milliseconds.
pub fn summary(times: &mut [Duration]) -> (f64, f64, f64) {
    if times.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    times.sort();
    let at = |fraction: f64| times[((times.len() - 1) as f64 * fraction).round() as usize];
    (
        millis(at(0.5)),
        millis(at(0.99)),
        millis(times[times.len() - 1]),
    )
}

fn report_summary(name: &str, times: &mut [Duration]) {
    let (median, p99, max) = summary(times);
    report(&format!("{name}_count"), times.len());
    report(&format!("{name}_median_ms"), format!("{median:.2}"));
    report(&format!("{name}_p99_ms"), format!("{p99:.2}"));
    report(&format!("{name}_max_ms"), format!("{max:.2}"));
}

/// Waits for the frame that shows a change: the next redraw draws it, and
/// the one after starts once that frame is on screen.
struct Probe {
    since: Instant,
    frames: u8,
}

pub struct SelfTest {
    plan: Plan,
    first_frame: bool,
    probe: Option<Probe>,
    frames: Vec<Instant>,
    resize_until: Option<Instant>,
    pings: Vec<(u32, Instant)>,
    ping_times: Vec<Duration>,
    key_times: Vec<Duration>,
    echo_times: Vec<Duration>,
    typed: Option<(Instant, usize)>,
    edit_times: Vec<Duration>,
    nav_times: Vec<Duration>,
    files_started: Option<Instant>,
    /// When the session test sent its message, and how many items the
    /// transcript had then.
    sent: Option<(Instant, usize)>,
    first_event: bool,
    shot_taken: bool,
    vault_ready: bool,
    web_started: Instant,
    tour: Option<Rc<RefCell<Director>>>,
}

impl SelfTest {
    pub fn new(plan: Plan) -> Self {
        Self {
            plan,
            first_frame: false,
            probe: None,
            frames: Vec::new(),
            resize_until: None,
            pings: Vec::new(),
            ping_times: Vec::new(),
            key_times: Vec::new(),
            echo_times: Vec::new(),
            typed: None,
            edit_times: Vec::new(),
            nav_times: Vec::new(),
            files_started: None,
            sent: None,
            first_event: false,
            shot_taken: false,
            vault_ready: false,
            web_started: Instant::now(),
            tour: None,
        }
    }

    pub fn start(&mut self) -> Task<Message> {
        if self.plan == Plan::Tour {
            match Director::open() {
                Ok(director) => self.tour = Some(director),
                Err(why) => {
                    eprintln!("krang-desktop: no tour: {why}");
                    return iced::exit();
                }
            }
        }
        // Give shells a moment to print their prompts.
        after(Duration::from_millis(1500), Step::Begin)
    }

    /// The tour that plays, which the window is drawn inside.
    pub fn tour(&self) -> Option<&Rc<RefCell<Director>>> {
        self.tour.as_ref()
    }

    /// Times a change the caller makes now: how long its view took to
    /// build, and how long until a frame shows it. Gives how many it timed.
    pub fn timed(&mut self, since: Instant, built: Duration) -> usize {
        self.nav_times.push(built);
        self.probe = Some(Probe { since, frames: 0 });
        self.nav_times.len()
    }

    pub fn report_timed(&mut self, name: &str) {
        report_summary(&format!("{name}_view"), &mut self.nav_times);
        report_summary(&format!("{name}_to_frame"), &mut self.key_times);
    }

    pub fn wants_frames(&self) -> bool {
        !self.first_frame || self.probe.is_some() || self.resize_until.is_some()
    }

    pub fn frame(&mut self, at: Instant) -> Task<Message> {
        if !self.first_frame {
            self.first_frame = true;
            if let Some(start) = PROCESS_START.get() {
                report(
                    "first_frame_ms",
                    format!("{:.1}", millis(at.duration_since(*start))),
                );
            }
            if self.plan == Plan::FirstFrame {
                return iced::exit();
            }
        }
        if let Some(probe) = self.probe.as_mut() {
            probe.frames += 1;
            if probe.frames >= 2 {
                let since = probe.since;
                self.probe = None;
                self.key_times.push(at.duration_since(since));
            }
        }
        if let Some(until) = self.resize_until {
            self.frames.push(at);
            if at >= until {
                self.resize_until = None;
                let mut intervals: Vec<Duration> = self
                    .frames
                    .windows(2)
                    .map(|pair| pair[1].duration_since(pair[0]))
                    .collect();
                report_summary("resize_frame", &mut intervals);
                return Task::done(Message::SelfTest(Step::Finish));
            }
        }
        Task::none()
    }

    pub fn terminal_output(&mut self, _id: u64, terminal: &TerminalPane) -> Task<Message> {
        let Some(session) = &terminal.session else {
            return Task::none();
        };
        if terminal.title.as_deref() == Some("quiet") || self.plan == Plan::Flood {
            let screen = session.snapshot().text();
            let now = Instant::now();
            self.pings.retain(|(number, sent)| {
                let seen = screen
                    .lines()
                    .any(|line| line.trim() == format!("ping-{number}"));
                if seen {
                    self.ping_times.push(now.duration_since(*sent));
                }
                !seen
            });
        }
        if let Some((since, before)) = self.typed {
            let count = session.snapshot().text().matches('x').count();
            if count > before {
                self.typed = None;
                self.echo_times.push(since.elapsed());
                self.probe = Some(Probe { since, frames: 0 });
            }
        }
        Task::none()
    }

    pub fn vault_opened(&mut self) -> Task<Message> {
        self.vault_ready = true;
        Task::none()
    }

    pub fn web_event(&mut self, event: &WebEvent) {
        if self.plan == Plan::Web
            && let WebEvent::Loaded { url, .. } = event
        {
            report(
                "web_loaded_ms",
                format!("{:.1}", millis(self.web_started.elapsed())),
            );
            report("web_loaded_url", url);
        }
    }

    pub fn edited(&mut self, started: Instant) {
        if self.plan == Plan::Editor {
            self.edit_times.push(started.elapsed());
        }
    }
}

fn find_pane(app: &App, wanted: impl Fn(&Pane) -> bool) -> Option<u64> {
    let mut ids: Vec<u64> = app
        .panes
        .iter()
        .filter(|(_, pane)| wanted(pane))
        .map(|(id, _)| *id)
        .collect();
    ids.sort_unstable();
    ids.first().copied()
}

fn quiet_terminal(app: &App) -> Option<u64> {
    find_pane(app, |pane| {
        pane.title.as_deref() == Some("quiet") && matches!(pane.body, Body::Terminal(_))
    })
}

pub fn step(app: &mut App, step: Step) -> Task<Message> {
    match step {
        Step::Frame(number) => return frame(app, number),
        Step::FrameShot(number, shot) => return frame_written(number, &shot),
        Step::Heard(event, status) => return tour::heard(app, &event, status),
        Step::Answer => return tour::answer(app),
        Step::Break => return Task::done(Message::Break(super::breaks::BreakMessage::Show)),
        Step::Begin if frames_dir().is_some() => {
            return Task::batch([
                run(app, Step::Begin),
                after(Duration::from_millis(300), Step::Frame(0)),
            ]);
        }
        _ => {}
    }
    run(app, step)
}

fn frames_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("KRANG_SELFTEST_FRAMES").map(std::path::PathBuf::from)
}

fn frame_started() -> &'static Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now)
}

fn frame(app: &mut App, number: u32) -> Task<Message> {
    let _ = frame_started();
    match app.window {
        Some(window) => iced::window::screenshot(window)
            .map(move |shot| Message::SelfTest(Step::FrameShot(number, shot))),
        None => Task::none(),
    }
}

fn frame_written(number: u32, shot: &iced::window::Screenshot) -> Task<Message> {
    let Some(dir) = frames_dir() else {
        return Task::none();
    };
    let elapsed = millis(frame_started().elapsed());
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(format!("frame-{number:05}.bmp")), bitmap(shot)))
        .and_then(|()| {
            use std::io::Write;
            let mut times = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("frames.txt"))?;
            writeln!(times, "{number} {elapsed:.0}")
        });
    if let Err(error) = written {
        eprintln!("krang-desktop: could not write a frame: {error}");
        return Task::none();
    }
    let wait = std::env::var("KRANG_SELFTEST_FRAME_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(80);
    after(Duration::from_millis(wait), Step::Frame(number + 1))
}

fn run(app: &mut App, step: Step) -> Task<Message> {
    let Some(plan) = app.selftest.as_ref().map(|selftest| selftest.plan) else {
        return Task::none();
    };
    match (plan, step) {
        (Plan::FirstFrame, _) => Task::none(),
        (Plan::Hold | Plan::Web, Step::Begin) => {
            after(Duration::from_secs(seconds()), Step::Finish)
        }
        (Plan::Showcase, Step::Begin) => Task::batch([
            after(Duration::from_millis(200), Step::Show(0)),
            after(Duration::from_secs(seconds()), Step::Finish),
        ]),
        (Plan::Showcase, Step::Show(number)) => showcase(app, number),
        (Plan::Session, Step::Begin) => session(app, 0),
        (Plan::Session, Step::Show(number)) => session(app, number),
        (Plan::Projects, Step::Begin) => projects(app, 0),
        (Plan::Projects, Step::Show(number)) => projects(app, number),
        (Plan::Files, Step::Begin) => files(app, 0),
        (Plan::Files, Step::Show(number)) => files(app, number),
        (Plan::Tabs, Step::Begin) => tabs(app, 0),
        (Plan::Tabs, Step::Show(number)) => tabs(app, number),
        (Plan::ChatScroll, Step::Begin) => chat_scroll(app, 0),
        (Plan::ChatScroll, Step::Show(number)) => chat_scroll(app, number),
        (Plan::ChatScroll, Step::Measured(name, place)) => {
            report(
                &format!("chat_scroll_{name}_below_px"),
                format!("{:.0}", place.below),
            );
            report(
                &format!("chat_scroll_{name}_hidden_px"),
                format!("{:.0}", place.hidden),
            );
            Task::none()
        }
        (Plan::Flood, Step::Begin) => {
            report("flood_seconds", seconds());
            Task::batch([
                after(Duration::from_secs(1), Step::Ping(0)),
                after(Duration::from_secs(seconds()), Step::Finish),
            ])
        }
        (Plan::Flood, Step::Ping(number)) => {
            if let Some(id) = quiet_terminal(app)
                && let Some(Pane {
                    body:
                        Body::Terminal(TerminalPane {
                            session: Some(session),
                            ..
                        }),
                    ..
                }) = app.panes.get(&id)
            {
                session.write(format!("echo ping-{number}\r").into_bytes());
                if let Some(selftest) = app.selftest.as_mut() {
                    selftest.pings.push((number, Instant::now()));
                }
            }
            after(Duration::from_secs(1), Step::Ping(number + 1))
        }
        (Plan::Resize, Step::Begin) => {
            if let Some(selftest) = app.selftest.as_mut() {
                selftest.resize_until =
                    Some(Instant::now() + Duration::from_secs(seconds().min(20)));
            }
            Task::none()
        }
        (Plan::TerminalLatency, Step::Begin) => {
            Task::done(Message::SelfTest(Step::TerminalType(0)))
        }
        (Plan::TerminalLatency, Step::TerminalType(number)) => {
            if number >= 60 {
                return Task::done(Message::SelfTest(Step::Finish));
            }
            let Some(id) = find_pane(app, |pane| matches!(pane.body, Body::Terminal(_))) else {
                return Task::none();
            };
            if let Some(Pane {
                body:
                    Body::Terminal(TerminalPane {
                        session: Some(session),
                        ..
                    }),
                ..
            }) = app.panes.get_mut(&id)
            {
                let before = session.snapshot().text().matches('x').count();
                if let Some(selftest) = app.selftest.as_mut() {
                    selftest.typed = Some((Instant::now(), before));
                }
                session.type_bytes(b"x".to_vec());
            }
            after(Duration::from_millis(60), Step::TerminalType(number + 1))
        }
        (Plan::Editor, Step::Begin) => {
            let ready = app
                .selftest
                .as_ref()
                .is_some_and(|selftest| selftest.vault_ready);
            if !ready {
                return after(Duration::from_millis(100), Step::Begin);
            }
            let Some(id) = find_pane(app, |pane| matches!(pane.body, Body::Editor(_))) else {
                return Task::none();
            };
            let note = std::env::var("KRANG_SELFTEST_NOTE").unwrap_or_default();
            if let Some(Pane {
                body: Body::Editor(editor),
                ..
            }) = app.panes.get_mut(&id)
            {
                let started = Instant::now();
                let _ = editor.open(&note);
                report(
                    "editor_open_ms",
                    format!("{:.1}", millis(started.elapsed())),
                );
                report("editor_open_lines", editor.content.line_count());
                if let Some(selftest) = app.selftest.as_mut() {
                    selftest.probe = Some(Probe {
                        since: started,
                        frames: 0,
                    });
                }
            }
            after(Duration::from_millis(1500), Step::Type(0))
        }
        (Plan::Editor, Step::Type(number)) => {
            if number == 0
                && let Some(selftest) = app.selftest.as_mut()
            {
                // The first probe measured the open; keystrokes start here.
                if let Some(first) = selftest.key_times.first().copied() {
                    report("editor_open_to_frame_ms", format!("{:.1}", millis(first)));
                }
                selftest.key_times.clear();
                selftest.edit_times.clear();
            }
            if number >= 100 {
                return Task::done(Message::SelfTest(Step::Finish));
            }
            let Some(id) = find_pane(app, |pane| matches!(pane.body, Body::Editor(_))) else {
                return Task::none();
            };
            if let Some(selftest) = app.selftest.as_mut() {
                selftest.probe = Some(Probe {
                    since: Instant::now(),
                    frames: 0,
                });
            }
            let c = char::from(b'a' + (number % 26) as u8);
            Task::batch([
                Task::done(Message::Editor(
                    id,
                    EditorMessage::Action(Action::Edit(Edit::Insert(c))),
                )),
                after(Duration::from_millis(40), Step::Type(number + 1)),
            ])
        }
        (_, Step::Shot(shot)) => {
            if let Some(file) = std::env::var_os("KRANG_SELFTEST_SHOT") {
                match std::fs::write(&file, bitmap(&shot)) {
                    Ok(()) => report(
                        "screenshot",
                        format!("{}x{}", shot.size.width, shot.size.height),
                    ),
                    Err(error) => eprintln!("krang-desktop: could not write the picture: {error}"),
                }
            }
            finish(app)
        }
        (_, Step::Finish) => {
            let wanted = std::env::var_os("KRANG_SELFTEST_SHOT").is_some();
            let taken = app
                .selftest
                .as_mut()
                .is_none_or(|selftest| std::mem::replace(&mut selftest.shot_taken, true));
            match app.window {
                Some(window) if wanted && !taken => {
                    iced::window::screenshot(window).map(|shot| Message::SelfTest(Step::Shot(shot)))
                }
                _ => finish(app),
            }
        }
        _ => Task::none(),
    }
}

/// What the showcase says to the agent. The second message holds the word
/// the fake agent fails on.
const SHOWCASE_PROMPTS: [&str; 2] = [
    "Why does the import drop rows with a blank date?",
    "Run the linter and report the first error.",
];

/// The prompts the showcase sends: `KRANG_SELFTEST_PROMPTS`, split on `|`,
/// or the two above.
fn showcase_prompts() -> Vec<String> {
    match std::env::var("KRANG_SELFTEST_PROMPTS") {
        Ok(prompts) if !prompts.is_empty() => prompts.split('|').map(str::to_string).collect(),
        _ => SHOWCASE_PROMPTS
            .iter()
            .map(|prompt| (*prompt).to_string())
            .collect(),
    }
}

fn showcase(app: &mut App, number: u32) -> Task<Message> {
    let prompts = showcase_prompts();
    let prompt = prompts.get(number as usize);
    let chat = find_pane(app, |pane| matches!(pane.body, Body::Chat(_)));
    if let (Some(prompt), Some(id)) = (prompt, chat) {
        let paste = Action::Edit(Edit::Paste(std::sync::Arc::new(prompt.clone())));
        let gap = std::env::var("KRANG_SELFTEST_GAP_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(2500);
        return Task::batch([
            Task::done(Message::Chat(id, ChatMessage::Draft(paste))),
            Task::done(Message::Chat(id, ChatMessage::Send)),
            after(Duration::from_millis(gap), Step::Show(number + 1)),
        ]);
    }
    if number as usize > prompts.len() {
        return Task::none();
    }
    match std::env::var("KRANG_SELFTEST_SHOW").as_deref() {
        Ok("palette") => Task::done(Message::Shortcut(Shortcut::Palette)),
        Ok("usage") => Task::done(Message::Pinned(super::Pinned::Usage)),
        Ok("dashboard") => Task::done(Message::Pinned(super::Pinned::Dashboard)),
        // Poses the dashboard, once its issues are read: see `scene`.
        Ok(show @ ("dashboard-stale" | "dashboard-done")) => super::dashboard::scene(app, show)
            .unwrap_or_else(|| after(Duration::from_millis(200), Step::Show(number))),
        Ok("worklog") => Task::done(Message::Pinned(super::Pinned::Worklog)),
        // Opens the Calendar tab, or the list of calendars in an open one.
        Ok("calendar") => match find_pane(app, |pane| matches!(pane.body, Body::Calendar(_))) {
            Some(id) => Task::done(Message::Calendar(id, super::calendar::show_calendars())),
            None => Task::done(Message::Pinned(super::Pinned::Calendar)),
        },
        // Opens a made-up chat in every state and shows the sessions list.
        Ok("sessions") => super::sessions::scene(app),
        // The same chats, with a note from one waiting as a card in another.
        Ok("note") => super::sessions::note_scene(app),
        // Terminals that asked for the person: `alerts`, the same on the
        // dashboard, and the Alerts settings.
        Ok("alerts") => super::alerts::scene(app, ""),
        Ok("alerts-list") => super::alerts::scene(app, "list"),
        Ok("alerts-settings") => super::alerts::scene(app, "settings"),
        Ok("break") => Task::done(Message::Break(super::breaks::BreakMessage::Show)),
        Ok("output") => match find_pane(app, |pane| matches!(pane.body, Body::Worklog(_))) {
            Some(id) => Task::done(Message::Worklog(id, super::worklog::show_output())),
            None => Task::done(Message::Pinned(super::Pinned::Worklog)),
        },
        // Opens the first chat's list of agents.
        Ok("agents") => match find_pane(app, |pane| matches!(pane.body, Body::Chat(_))) {
            Some(id) => Task::done(Message::Chat(id, super::chat::ChatMessage::Agents)),
            None => Task::none(),
        },
        // Hands the first chat to Codex, as the button under it does.
        Ok("handoff") => match find_pane(app, |pane| matches!(pane.body, Body::Chat(_))) {
            Some(id) => {
                let to = super::chat::ChatMessage::HandOff(crate::chat::Agent::Codex);
                Task::done(Message::Chat(id, to))
            }
            None => Task::none(),
        },
        // Opens the newest conversation in the chat history.
        Ok("reopen") => match app.recent.first() {
            Some(entry) => Task::done(Message::Reopen(entry.id.clone())),
            None => Task::none(),
        },
        Ok("permit") => permit(app, number),
        // Search chats over made-up chats: results, none, or one opened.
        Ok(show @ ("search" | "search-none" | "search-open")) => {
            super::search_scene::scene(app, show)
        }
        Ok(
            show @ ("search-source"
            | "imported-chat"
            | "imported-continue"
            | "rail-groups"
            | "rail-personal"
            | "rail-personal-settings"),
        ) => super::search_scene::imported(app, show),
        // Presses "Refresh allowance" in the first usage pane.
        // `usage-daily` scrolls the pane down to its daily chart,
        // `usage-plans` to its subscriptions, `usage-flow` to its flow
        // diagram, `usage-share` to its breakdowns and `usage-end` to its
        // end.
        Ok(
            show @ ("allowance" | "usage-daily" | "usage-plans" | "usage-flow" | "usage-share"
            | "usage-end"),
        ) => match find_pane(app, |pane| matches!(pane.body, Body::Usage(_))) {
            Some(id) if show == "allowance" => {
                let refresh = super::usage::UsageMessage::RefreshAllowance;
                Task::done(Message::Usage(id, refresh))
            }
            Some(id) => iced::widget::operation::scroll_to(
                super::usage::UsagePane::scroll_id(id),
                iced::widget::scrollable::AbsoluteOffset {
                    x: None,
                    y: Some(match show {
                        "usage-end" => 1e6,
                        "usage-share" => 2190.0,
                        "usage-flow" => 1720.0,
                        "usage-daily" => 580.0,
                        _ => 900.0,
                    }),
                },
            ),
            None => Task::none(),
        },
        Ok(show @ ("work" | "work-start")) => {
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Work(work) => Some((*id, work.first_ready().cloned())),
                _ => None,
            });
            match found {
                Some((id, Some(issue))) => {
                    let agents = crate::work::agents_for(&issue, &app.available);
                    let start = agents
                        .first()
                        .filter(|_| show == "work-start")
                        .map(|agent| {
                            Message::Work(id, WorkMessage::Start(issue.id.clone(), *agent))
                        });
                    let select = Message::Work(id, WorkMessage::Select(issue.id));
                    Task::batch([
                        Task::done(select),
                        start.map_or_else(Task::none, Task::done),
                    ])
                }
                // The issues have not loaded yet.
                Some((_, None)) => after(Duration::from_millis(200), Step::Show(number)),
                None => Task::none(),
            }
        }
        // Opens the graph's map, its list, or a node whose link crosses.
        Ok(show @ ("graph" | "graph-list" | "graph-open")) => {
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Graph(graph) => {
                    Some((*id, graph.first_crossing().map(|node| node.id.clone())))
                }
                _ => None,
            });
            match found {
                Some((id, Some(node))) if show == "graph-open" => {
                    Task::done(Message::Graph(id, super::graph::GraphMessage::Open(node)))
                }
                Some((id, Some(_))) if show == "graph-list" => {
                    Task::done(Message::Graph(id, super::graph::GraphMessage::Map(false)))
                }
                Some((_, Some(_))) => Task::none(),
                Some((_, None)) => after(Duration::from_millis(200), Step::Show(number)),
                None => Task::batch([
                    Task::done(Message::Pinned(super::Pinned::Graph)),
                    after(Duration::from_millis(200), Step::Show(number)),
                ]),
            }
        }
        // Opens a panel of the top bar.
        Ok("glance") => Task::done(Message::Bar(super::topbar::BarMessage::Toggle(
            super::topbar::Drawer::Usage,
        ))),
        Ok(show @ ("settings" | "settings-privacy")) => {
            if show == "settings-privacy" {
                app.bar.settings = super::settings::Page::Privacy;
            }
            Task::done(Message::Shortcut(super::shortcuts::Action::Settings))
        }
        // The Billing section of Settings, `billing-key` with a key saved.
        Ok(show @ ("billing" | "billing-key")) => super::billing::scene(app, show),
        // Shows the plan of the first work pane, once its issues are read.
        // `plan-end` then scrolls the plan to its end.
        Ok(show @ ("plan" | "plan-end")) => {
            use super::work::{PlanMessage, WorkPane};
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Work(work) => Some((*id, work.first_ready().is_some(), work.plan.showing)),
                _ => None,
            });
            match found {
                Some((id, true, false)) => {
                    let plan = WorkMessage::Plan(PlanMessage::Show(true));
                    let again = after(Duration::from_millis(600), Step::Show(number));
                    Task::batch([Task::done(Message::Work(id, plan)), again])
                }
                Some((id, true, true)) if show == "plan-end" => iced::widget::operation::scroll_to(
                    WorkPane::scroll_id(id),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(1e6),
                    },
                ),
                Some((_, false, _)) => after(Duration::from_millis(200), Step::Show(number)),
                _ => Task::none(),
            }
        }
        // Asks about the picture in the first preview pane, once there is one.
        Ok("preview-ask") => {
            use super::preview::PreviewMessage;
            let shows = |pane: &Pane| matches!(&pane.body, Body::Preview(preview) if preview.picture().is_some());
            match find_pane(app, shows) {
                Some(id) => Task::done(Message::Preview(
                    id,
                    PreviewMessage::Ask(crate::chat::Agent::Claude),
                )),
                None => after(Duration::from_millis(200), Step::Show(number)),
            }
        }
        // Presses Control this simulator in the first preview pane, once it
        // has a picture. `preview-control-install` then presses Install.
        // `preview-control-drive` then runs the script in the file
        // `KRANG_SELFTEST_HUB_SCRIPT` in the hub's page every 100 ms, once
        // it is open: that is how taps through the pane itself are tried.
        // A page behind other windows gets few timers of its own.
        Ok("preview-control-drive") => {
            use super::preview::{Control, ControlMessage, PreviewMessage};
            let open = |pane: &Pane| matches!(&pane.body, Body::Preview(preview) if preview.hub().is_some());
            if let Some(id) = find_pane(app, open).filter(|id| app.web.has(*id)) {
                let script = std::env::var_os("KRANG_SELFTEST_HUB_SCRIPT")
                    .and_then(|file| std::fs::read_to_string(file).ok())
                    .unwrap_or_default();
                app.web.run_script(id, &script);
                return after(Duration::from_millis(100), Step::Show(number));
            }
            let off = |pane: &Pane| matches!(&pane.body, Body::Preview(preview) if preview.picture().is_some() && preview.control() == &Control::Off);
            let again = after(Duration::from_millis(300), Step::Show(number));
            match find_pane(app, off) {
                Some(id) => Task::batch([
                    Task::done(Message::Preview(
                        id,
                        PreviewMessage::Control(ControlMessage::Ask),
                    )),
                    again,
                ]),
                None => again,
            }
        }
        Ok(show @ ("preview-control" | "preview-control-install")) => {
            use super::preview::{Control, ControlMessage, PreviewMessage};
            let control =
                |id, message| Task::done(Message::Preview(id, PreviewMessage::Control(message)));
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Preview(preview)
                    if preview.picture().is_some() || preview.control() != &Control::Off =>
                {
                    Some((*id, preview.control().clone()))
                }
                _ => None,
            });
            let again = after(Duration::from_millis(200), Step::Show(number));
            match found {
                Some((id, Control::Off)) => Task::batch([control(id, ControlMessage::Ask), again]),
                Some((id, Control::Asking(_))) if show == "preview-control-install" => {
                    control(id, ControlMessage::Install)
                }
                Some((_, Control::Checking)) | None => again,
                Some(_) => Task::none(),
            }
        }
        // Shows the Reviews tab. `reviews-pull` then opens the first pull
        // request with a failed check, `reviews-branch` the first local
        // branch, and `reviews-review` also reviews that branch.
        Ok(show @ ("reviews" | "reviews-pull" | "reviews-branch" | "reviews-review")) => {
            use super::reviews::ReviewsMessage;
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Reviews(reviews) => Some((*id, reviews.first(show != "reviews-pull"))),
                _ => None,
            });
            let again = after(Duration::from_millis(200), Step::Show(number));
            match found {
                None if show == "reviews" => Task::done(Message::Pinned(super::Pinned::Reviews)),
                None => Task::batch([Task::done(Message::Pinned(super::Pinned::Reviews)), again]),
                Some(_) if show == "reviews" => Task::none(),
                Some((id, Some(selected))) => {
                    let send = |message| Task::done(Message::Reviews(id, message));
                    let review = match show {
                        "reviews-review" => send(ReviewsMessage::ConfirmReview),
                        _ => Task::none(),
                    };
                    Task::batch([send(ReviewsMessage::Select(selected)), review])
                }
                // Nothing has loaded yet.
                Some((_, None)) => again,
            }
        }
        // Shows the PR feedback tab, which asks GitHub what became of the
        // notes kept in the state folder.
        Ok("reviews-feedback") => {
            use super::reviews::{ReviewsMessage, feedback::FeedbackMessage};
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Reviews(_) => Some(*id),
                _ => None,
            });
            match found {
                None => Task::batch([
                    Task::done(Message::Pinned(super::Pinned::Reviews)),
                    after(Duration::from_millis(200), Step::Show(number)),
                ]),
                Some(id) => {
                    let show = ReviewsMessage::Feedback(FeedbackMessage::Show);
                    Task::done(Message::Reviews(id, show))
                }
            }
        }
        Ok(show) if show.starts_with("plugins") => super::plugins::scene::show(app, show, number),
        Ok(show) if show.starts_with("worktrees") || show.starts_with("own-copy") => {
            super::worktrees::scene::show(app, show, number)
        }
        Ok(show) if show.starts_with("compare") => super::compare::scene::show(app, show, number),
        // `read-41]n` opens the review of pull request 41 and presses keys.
        Ok(show) if show.starts_with("read-") => {
            super::reviews::selftest::show(app, &show["read-".len()..], number)
        }
        // `ship-commit-shown` shows what a commit of the first local branch
        // would be. It commits nothing.
        Ok(show) if show.starts_with("ship-") => {
            super::reviews::selftest::ship(app, &show["ship-".len()..], number)
        }
        // Types into the first editor, then changes its file on disk before
        // the pause that saves, so the pane has to ask. The file is the
        // self-test's own: this never runs outside one.
        Ok("document-changed") => {
            let found = app.panes.iter().find_map(|(id, pane)| match &pane.body {
                Body::Editor(editor) => Some((*id, editor.absolute(editor.path.as_deref()?))),
                _ => None,
            });
            let Some((id, file)) = found else {
                return Task::none();
            };
            let edit = EditorMessage::Action(Action::Edit(Edit::Insert(' ')));
            let typed = app.update(Message::Editor(id, edit));
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let _ = std::fs::write(&file, format!("{text}\nA line from elsewhere.\n"));
            typed
        }
        Ok("switcher") => {
            let editor = find_pane(app, |pane| matches!(pane.body, Body::Editor(_)));
            let pane = editor.and_then(|id| {
                app.tab()
                    .grid
                    .iter()
                    .find(|(_, known)| **known == id)
                    .map(|(pane, _)| *pane)
            });
            match pane {
                Some(pane) => {
                    app.tab_mut().focus = Some(pane);
                    Task::done(Message::Shortcut(Shortcut::QuickSwitcher))
                }
                None => Task::none(),
            }
        }
        _ => Task::none(),
    }
}

/// The answer a self-test gives to a permission request, when it is told
/// to give one. Without a self-test there is no answer, whatever the
/// variable says: in a normal run only the person's click answers.
fn scripted_permit(plan: Option<Plan>, answer: Option<&str>) -> Option<bool> {
    plan?;
    match answer? {
        "allow" => Some(true),
        "deny" => Some(false),
        _ => None,
    }
}

/// What this run was told to answer, if it is a self-test that was told.
pub(super) fn told_permit() -> Option<bool> {
    let told = std::env::var("KRANG_SELFTEST_PERMIT").ok();
    scripted_permit(Plan::from_env(), told.as_deref())
}

/// Waits for a chat to show a permission request, then answers it if the
/// self-test was told to, and waits for the next.
fn permit(app: &App, number: u32) -> Task<Message> {
    let again = after(Duration::from_millis(200), Step::Show(number));
    let asked = app.panes.iter().find_map(|(id, pane)| match &pane.body {
        Body::Chat(chat) => Some((*id, chat.permit_number()?)),
        _ => None,
    });
    let Some((id, request)) = asked else {
        return again;
    };
    match told_permit() {
        Some(allow) => {
            report("permit_answered", if allow { "allow" } else { "deny" });
            let answer = ChatMessage::Permit {
                number: request,
                allow,
            };
            Task::batch([Task::done(Message::Chat(id, answer)), again])
        }
        None => {
            report("permit_waiting", request);
            Task::none()
        }
    }
}

fn first_files(app: &App) -> Option<u64> {
    find_pane(app, |pane| matches!(pane.body, Body::Files(_)))
}

/// The files pane the test opened: the newest one.
fn last_files(app: &App) -> Option<u64> {
    app.panes
        .iter()
        .filter(|(_, pane)| matches!(pane.body, Body::Files(_)))
        .map(|(id, _)| *id)
        .max()
}

/// What each pane of the shown tab is, and what it has open.
fn report_panes(app: &App, name: &str) {
    let tab = app.tab();
    let panes: Vec<String> = super::leaf_ids(&tab.grid, tab.grid.layout())
        .into_iter()
        .filter_map(|id| app.panes.get(&id))
        .map(|pane| match &pane.body {
            Body::Terminal(_) => String::from("terminal"),
            Body::Chat(_) => String::from("chat"),
            Body::Usage(_) => String::from("usage"),
            Body::Worklog(_) => String::from("worklog"),
            Body::Calendar(_) => String::from("calendar"),
            Body::Work(_) => String::from("work"),
            Body::Dashboard(_) => String::from("dashboard"),
            Body::Reviews(_) => String::from("reviews"),
            Body::Preview(_) => String::from("preview"),
            Body::Plugins(_) => String::from("plugins"),
            Body::Compare(_) => String::from("compare"),
            Body::Worktrees(_) => String::from("worktrees"),
            Body::Graph(_) => String::from("graph"),
            Body::Files(files) => format!("files:{}", files.selected().unwrap_or("")),
            Body::Editor(editor) => format!("editor:{}", editor.path.as_deref().unwrap_or("")),
            Body::Web(web) => format!(
                "web:{}",
                web.url.rsplit('/').next().unwrap_or(web.url.as_str())
            ),
        })
        .collect();
    report(name, panes.join(" | "));
}

const FILES_PAGES: u32 = 60;

fn files(app: &mut App, number: u32) -> Task<Message> {
    let next = |delay: u64| after(Duration::from_millis(delay), Step::Show(number + 1));
    let again = |delay: u64| after(Duration::from_millis(delay), Step::Show(number));
    let restored = std::env::var("KRANG_SELFTEST_SHOW").as_deref() == Ok("restored");
    if number == 0 {
        if let Some(Pane {
            body: Body::Files(files),
            ..
        }) = first_files(app).and_then(|id| app.panes.get(&id))
        {
            report("files_restored_root", files.tree.root().display());
            report("files_restored_open", files.tree.expanded().join(","));
            report("files_restored_hidden", files.tree.show_hidden());
        }
        if restored {
            return after(Duration::from_millis(800), Step::Show(1));
        }
        if let Some(selftest) = app.selftest.as_mut() {
            selftest.files_started = Some(Instant::now());
        }
        // With no folder named, the test drives the files pane that is
        // already there, such as one from a layout.
        let Ok(directory) = std::env::var("KRANG_SELFTEST_DIR") else {
            return next(1);
        };
        let spec = TabSpec {
            title: String::from("files"),
            named: false,
            tree: Tree::Pane(PaneSpec {
                title: None,
                kind: PaneKind::Files {
                    directory: Some(directory),
                    expanded: Vec::new(),
                    hidden: false,
                },
            }),
            focus: Some(0),
            maximized: false,
            project: None,
        };
        let (tab, load) = app.build_tab(spec);
        app.tabs.push(tab);
        app.active = app.tabs.len() - 1;
        return Task::batch([load, app.show_tab(), next(1)]);
    }
    let Some(id) = last_files(app) else {
        return Task::done(Message::SelfTest(Step::Finish));
    };
    let Some(Pane {
        body: Body::Files(pane),
        ..
    }) = app.panes.get(&id)
    else {
        return Task::none();
    };
    if restored {
        report("files_restored_rows", pane.tree.len());
        return Task::done(Message::SelfTest(Step::Finish));
    }
    let pages = 2..2 + FILES_PAGES;
    match number {
        1 if !pane.tree.is_ready() => again(1),
        1 => {
            report("files_rows", pane.tree.len());
            report("files_list_ms", format!("{:.2}", millis(pane.timings.list)));
            report("files_rows_ms", format!("{:.3}", millis(pane.timings.rows)));
            if let Some(selftest) = app.selftest.as_mut()
                && let Some(started) = selftest.files_started
            {
                report(
                    "files_open_to_listed_ms",
                    format!("{:.1}", millis(started.elapsed())),
                );
                selftest.probe = Some(Probe {
                    since: started,
                    frames: 0,
                });
            }
            next(500)
        }
        step if pages.contains(&step) => {
            if step == pages.start
                && let Some(selftest) = app.selftest.as_mut()
            {
                if let Some(first) = selftest.key_times.first().copied() {
                    report("files_open_to_frame_ms", format!("{:.1}", millis(first)));
                }
                selftest.key_times.clear();
            }
            let started = Instant::now();
            let task = app.files_nav(id, Nav::PageDown);
            if let Some(selftest) = app.selftest.as_mut() {
                selftest.nav_times.push(started.elapsed());
                selftest.probe = Some(Probe {
                    since: started,
                    frames: 0,
                });
            }
            Task::batch([task, next(40)])
        }
        step => {
            let opens: Vec<String> = std::env::var("KRANG_SELFTEST_OPEN")
                .map(|list| {
                    list.split(',')
                        .filter(|path| !path.is_empty())
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            let index = (step - pages.end) as usize;
            if index == 0 {
                if let Some(selftest) = app.selftest.as_mut() {
                    report_summary("files_page_update", &mut selftest.nav_times);
                    report_summary("files_page_to_frame", &mut selftest.key_times);
                }
                report("files_selected", pane.selected().unwrap_or(""));
            }
            match opens.get(index) {
                Some(path) => match pane.tree.position(path) {
                    Some(row) => Task::batch([
                        Task::done(Message::Files(id, FilesMessage::Press(row))),
                        next(400),
                    ]),
                    None => {
                        report("files_not_found", path);
                        next(1)
                    }
                },
                None => {
                    report_panes(app, "files_tab_panes");
                    after(Duration::from_secs(seconds()), Step::Finish)
                }
            }
        }
    }
}

fn report_tabs(app: &App, name: &str) {
    let names: Vec<String> = app.tabs.iter().map(|tab| app.tab_name(tab)).collect();
    report(name, names.join(" | "));
    report(&format!("{name}_active"), app.active);
}

fn tabs(app: &mut App, number: u32) -> Task<Message> {
    let next = |delay: u64| after(Duration::from_millis(delay), Step::Show(number + 1));
    let show = std::env::var("KRANG_SELFTEST_SHOW").ok();
    match number {
        0 => {
            report_tabs(app, "tabs_at_start");
            Task::batch([
                app.new_tab(NewPane::Editor),
                app.new_tab(NewPane::Terminal),
                next(300),
            ])
        }
        1 => Task::batch([
            Task::done(Message::TabPressed(0)),
            Task::done(Message::TabReleased),
            Task::done(Message::RenameTab(0)),
            Task::done(Message::RenameDraft(String::from("Planning"))),
            next(300),
        ]),
        2 if show.as_deref() == Some("rename") => {
            after(Duration::from_secs(seconds()), Step::Finish)
        }
        2 => Task::batch([Task::done(Message::RenameDone), next(300)]),
        3 => Task::batch([
            Task::done(Message::PaletteRun(Some(Command::MoveTabRight))),
            next(300),
        ]),
        4 => Task::batch([
            Task::done(Message::PaletteRun(Some(Command::SaveLayout))),
            next(300),
        ]),
        5 => {
            report_tabs(app, "tabs_at_end");
            if let Some((_, notice)) = &app.notice {
                report("tabs_notice", notice);
            }
            after(Duration::from_secs(seconds()), Step::Finish)
        }
        _ => Task::none(),
    }
}

const PROJECT_SWITCHES: u32 = 20;

fn report_projects(app: &App, name: &str) {
    let known: Vec<String> = app
        .projects
        .ordered()
        .iter()
        .map(|project| {
            format!(
                "{}{}",
                project.name(),
                if project.favourite { "*" } else { "" }
            )
        })
        .collect();
    report(name, known.join(", "));
    let of = |tab: &super::Tab| tab.project.as_deref().map_or_else(|| "-".into(), name_of);
    let tabs: Vec<String> = app.tabs.iter().map(of).collect();
    report(&format!("{name}_tabs"), tabs.join(", "));
}

fn projects(app: &mut App, number: u32) -> Task<Message> {
    let next = |delay: u64| after(Duration::from_millis(delay), Step::Show(number + 1));
    let folders: Vec<String> = std::env::var("KRANG_SELFTEST_PROJECTS")
        .map(|list| {
            list.split(',')
                .filter(|folder| !folder.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let count = folders.len() as u32;
    let open = |folder: &str| Message::Project(ProjectMessage::Open(folder.to_string()));
    if number == 0 {
        report_projects(app, "projects_at_start");
    }
    match number {
        opening if opening < count => {
            Task::batch([Task::done(open(&folders[opening as usize])), next(300)])
        }
        starring if starring == count => {
            let plain =
                |path: &String| app.projects.get(path).is_some_and(|known| !known.favourite);
            let first = app
                .tabs
                .iter()
                .find_map(|tab| tab.project.clone())
                .filter(plain);
            let star = first.map(|path| Message::Project(ProjectMessage::Favourite(path)));
            Task::batch([star.map_or_else(Task::none, Task::done), next(300)])
        }
        switching if switching <= count + PROJECT_SWITCHES && count > 0 => {
            let folder = &folders[(switching % count) as usize];
            if let Some(selftest) = app.selftest.as_mut() {
                selftest.probe = Some(Probe {
                    since: Instant::now(),
                    frames: 0,
                });
            }
            Task::batch([Task::done(open(folder)), next(120)])
        }
        _ => {
            if let Some(selftest) = app.selftest.as_mut() {
                report_summary("project_switch_to_frame", &mut selftest.key_times);
            }
            report_projects(app, "projects_at_end");
            let show = std::env::var("KRANG_SELFTEST_SHOW").as_deref() == Ok("switcher");
            let shown = if show {
                Task::done(Message::Shortcut(Shortcut::Projects))
            } else {
                Task::none()
            };
            Task::batch([shown, after(Duration::from_secs(seconds()), Step::Finish)])
        }
    }
}

fn first_chat(app: &App) -> Option<u64> {
    find_pane(app, |pane| matches!(pane.body, Body::Chat(_)))
}

fn say(id: u64, prompt: &str) -> Task<Message> {
    let paste = Action::Edit(Edit::Paste(std::sync::Arc::new(prompt.to_string())));
    Task::batch([
        Task::done(Message::Chat(id, ChatMessage::Draft(paste))),
        Task::done(Message::Chat(id, ChatMessage::Send)),
    ])
}

/// Reads where the first chat's transcript is scrolled to.
fn measure(app: &App, name: &'static str) -> Task<Message> {
    let Some(id) = first_chat(app) else {
        return Task::none();
    };
    iced::advanced::widget::operate(Locate::new(ChatPane::transcript_id(id)))
        .map(move |place| Message::SelfTest(Step::Measured(name, place)))
}

/// How many short replies fill a chat past a pane of the default window.
const CHAT_SCROLL_REPLIES: u32 = 4;

fn chat_scroll(app: &mut App, number: u32) -> Task<Message> {
    let next = |delay: u64| after(Duration::from_millis(delay), Step::Show(number + 1));
    if std::env::var("KRANG_SELFTEST_SHOW").as_deref() == Ok("restored") {
        return match number {
            0 => Task::batch([measure(app, "restored"), next(500)]),
            _ => Task::done(Message::SelfTest(Step::Finish)),
        };
    }
    if number == 0 {
        return Task::batch([
            app.new_tab(NewPane::Chat(crate::chat::Agent::Claude)),
            next(300),
        ]);
    }
    let Some(id) = first_chat(app) else {
        return Task::done(Message::SelfTest(Step::Finish));
    };
    let streaming = CHAT_SCROLL_REPLIES + 1;
    match number - 1 {
        sent if sent < CHAT_SCROLL_REPLIES => Task::batch([
            say(
                id,
                &format!("Question {}: what does the import do?", sent + 1),
            ),
            next(1200),
        ]),
        // The fake agent streams a reply to this for ten seconds.
        sent if sent == CHAT_SCROLL_REPLIES => {
            Task::batch([say(id, "Take it slow and explain."), next(3000)])
        }
        step if step == streaming => Task::batch([measure(app, "streaming"), next(200)]),
        step if step == streaming + 1 => {
            Task::batch([Task::done(Message::Chat(id, ChatMessage::Stop)), next(500)])
        }
        step if step == streaming + 2 => Task::batch([measure(app, "settled"), next(300)]),
        _ => Task::done(Message::SelfTest(Step::Finish)),
    }
}

/// What the session test says to the agent.
const SESSION_PROMPT: &str = "Why does the import drop rows with a blank date?";

fn session(app: &mut App, number: u32) -> Task<Message> {
    let next = |delay: u64| after(Duration::from_millis(delay), Step::Show(number + 1));
    // The first chat on Claude Code, the agent the fake one answers as.
    let claude = |pane: &Pane| matches!(&pane.body, Body::Chat(chat) if chat.agent == crate::chat::Agent::Claude);
    let found = find_pane(app, claude).and_then(|id| match app.panes.get(&id) {
        Some(Pane {
            body: Body::Chat(chat),
            ..
        }) => Some((id, chat)),
        _ => None,
    });
    let Some((id, chat)) = found else {
        if number > 0 {
            return Task::done(Message::SelfTest(Step::Finish));
        }
        report("session_restored_items", 0);
        report("session_resume_id_kept", false);
        return Task::batch([
            app.new_tab(NewPane::Chat(crate::chat::Agent::Claude)),
            next(300),
        ]);
    };
    let items = chat.transcript.items.len();
    let running = chat.is_running();
    let status = chat.transcript.status;
    let session_id = chat.transcript.session_id.clone();
    let Some(selftest) = app.selftest.as_mut() else {
        return Task::none();
    };
    let Some((since, before)) = selftest.sent else {
        if number == 0 {
            report("session_restored_items", items);
            report("session_resume_id_kept", session_id.is_some());
            return next(300);
        }
        selftest.sent = Some((Instant::now(), items));
        return Task::batch([say(id, SESSION_PROMPT), next(1)]);
    };
    // The message itself is one item. Anything past it came from the agent.
    if !selftest.first_event && items > before + 1 {
        selftest.first_event = true;
        report(
            "session_send_to_first_event_ms",
            format!("{:.1}", millis(since.elapsed())),
        );
    }
    let timed_out = since.elapsed() > Duration::from_secs(seconds());
    if (items > before && !running) || timed_out {
        report(
            "session_send_to_done_ms",
            format!("{:.1}", millis(since.elapsed())),
        );
        report("session_turn_status", format!("{status:?}").to_lowercase());
        report("session_timed_out", timed_out);
        report("session_items", items);
        report("session_id", session_id.as_deref().unwrap_or("-"));
        return Task::done(Message::SelfTest(Step::Finish));
    }
    after(Duration::from_millis(1), Step::Show(number))
}

/// A screenshot as an uncompressed BMP file: 24 bits a pixel, rows from
/// the bottom up, each padded to four bytes. No picture library is needed
/// to write it, and `sips` turns it into a PNG.
fn bitmap(shot: &iced::window::Screenshot) -> Vec<u8> {
    let (width, height) = (shot.size.width as usize, shot.size.height as usize);
    let row = (width * 3).div_ceil(4) * 4;
    let pixels = row * height;
    let mut file = Vec::with_capacity(54 + pixels);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&(54 + pixels as u32).to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&54_u32.to_le_bytes());
    file.extend_from_slice(&40_u32.to_le_bytes());
    file.extend_from_slice(&(width as i32).to_le_bytes());
    file.extend_from_slice(&(height as i32).to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&24_u16.to_le_bytes());
    file.extend_from_slice(&[0; 4]);
    file.extend_from_slice(&(pixels as u32).to_le_bytes());
    // 72 dots an inch, and no colour table.
    file.extend_from_slice(&2835_u32.to_le_bytes());
    file.extend_from_slice(&2835_u32.to_le_bytes());
    file.extend_from_slice(&[0; 8]);
    for line in (0..height).rev() {
        let start = line * width * 4;
        let Some(rgba) = shot.rgba.get(start..start + width * 4) else {
            break;
        };
        for [red, green, blue, _] in rgba.as_chunks::<4>().0 {
            file.extend_from_slice(&[*blue, *green, *red]);
        }
        file.resize(file.len() + row - width * 3, 0);
    }
    file
}

fn finish(app: &mut App) -> Task<Message> {
    let Some(selftest) = app.selftest.as_mut() else {
        return iced::exit();
    };
    match selftest.plan {
        Plan::Flood => {
            let unanswered = selftest.pings.len();
            report_summary("quiet_terminal_echo", &mut selftest.ping_times);
            report("quiet_terminal_unanswered", unanswered);
        }
        Plan::TerminalLatency => {
            report_summary("terminal_echo", &mut selftest.echo_times);
            report_summary("terminal_key_to_frame", &mut selftest.key_times);
        }
        Plan::Editor => {
            report_summary("editor_update", &mut selftest.edit_times);
            report_summary("editor_key_to_frame", &mut selftest.key_times);
            let editor = app.panes.values().find_map(|pane| match &pane.body {
                Body::Editor(editor) => Some(editor),
                _ => None,
            });
            if let Some(index) = editor
                .and_then(|editor| app.vaults.get(&editor.root))
                .and_then(Option::as_ref)
            {
                report("vault_notes", index.len());
                for query in [
                    "meeting",
                    "zebra-unique-term",
                    "#project",
                    "the quick brown",
                ] {
                    let started = Instant::now();
                    let hits = index.search(query, 300).len();
                    report(
                        &format!("search_ms[{}]", query.replace(' ', "_")),
                        format!("{:.2} ({hits} hits)", millis(started.elapsed())),
                    );
                }
            }
        }
        _ => {}
    }
    app.stop_hubs();
    app.save();
    if let Some(tool) = &app.tool {
        tool.close();
    }
    iced::exit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_variable_answers_a_permission_request_outside_a_self_test() {
        // A normal run has no plan, so the variable is never an answer.
        for told in ["allow", "deny", "yes", "always", ""] {
            assert_eq!(scripted_permit(None, Some(told)), None);
        }
        assert_eq!(scripted_permit(None, None), None);
        // In a self-test only the two exact words answer.
        assert_eq!(
            scripted_permit(Some(Plan::Showcase), Some("allow")),
            Some(true)
        );
        assert_eq!(
            scripted_permit(Some(Plan::Showcase), Some("deny")),
            Some(false)
        );
        for told in [Some("always"), Some("Allow"), Some(""), None] {
            assert_eq!(scripted_permit(Some(Plan::Showcase), told), None);
        }
        // The plan comes from `KRANG_SELFTEST` alone, and a name that is
        // not a scenario is no plan.
        let source = include_str!("selftest.rs");
        let reads = source
            .matches("std::env::var(\"KRANG_SELFTEST_PERMIT\")")
            .count();
        assert_eq!(reads, 1, "one place reads the variable");
        let app_sources = [
            include_str!("mod.rs"),
            include_str!("chat.rs"),
            include_str!("tool.rs"),
            include_str!("running.rs"),
            include_str!("tour/doors.rs"),
            include_str!("tour/stage.rs"),
            include_str!("../chat/permit.rs"),
            include_str!("../kd/mcp.rs"),
            include_str!("../kd/server.rs"),
            include_str!("../kd/protocol.rs"),
        ];
        for source in app_sources {
            assert!(!source.contains("KRANG_SELFTEST_PERMIT"));
        }
    }

    #[test]
    fn summary_reports_median_p99_and_max() {
        let mut times: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
        let (median, p99, max) = summary(&mut times);
        assert_eq!(
            (median.round(), p99.round(), max.round()),
            (51.0, 99.0, 100.0)
        );
        assert_eq!(summary(&mut []), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_screenshot_becomes_a_bitmap_with_rows_from_the_bottom() {
        // Three pixels wide, so each row of nine bytes is padded to twelve.
        let shot = iced::window::Screenshot::new(
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, // red, green, blue
                1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255,
            ],
            iced::Size::new(3, 2),
            1.0,
        );
        let file = bitmap(&shot);
        assert_eq!(file.len(), 54 + 24);
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file[18..22], 3_i32.to_le_bytes());
        assert_eq!(file[22..26], 2_i32.to_le_bytes());
        // The last row comes first, as blue, green, red.
        assert_eq!(file[54..66], [3, 2, 1, 6, 5, 4, 9, 8, 7, 0, 0, 0]);
        assert_eq!(file[66..78], [0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0, 0]);
    }

    /// Builds the real window state from a layout, lays the whole window
    /// out with iced's test simulator, clicks a button in the rail and
    /// gives the click to the real `update`. Starting the app opens the
    /// `kd` socket in the state folder, so this runs only when asked, with
    /// a throwaway folder:
    ///
    ///   KRANG_STATE_DIR=$(mktemp -d) cargo test -- --ignored whole_window
    #[test]
    #[ignore = "opens the kd socket: run it with KRANG_STATE_DIR set to a throwaway folder"]
    fn the_whole_window_lays_out_and_a_click_opens_the_palette() {
        assert!(
            std::env::var_os("KRANG_STATE_DIR").is_some(),
            "set KRANG_STATE_DIR to a throwaway folder"
        );
        let layout = std::env::temp_dir().join(format!("krang-window-{}.toml", std::process::id()));
        let source = "title = \"demo-api\"\n[[panes]]\nid = \"work\"\ntype = \"work\"\n\
                      directory = \"/Users/demo/src/demo-api\"\n";
        assert!(std::fs::write(&layout, source).is_ok());
        let (mut app, _unrun) = App::boot(super::super::Options {
            layouts: vec![layout.clone()],
            fresh: true,
            selftest: None,
            ..Default::default()
        });
        let _ = std::fs::remove_file(&layout);

        let mut ui = iced_test::simulator(app.view());
        for words in ["demo-api", "Work", "New chat", "Every project", "Refresh"] {
            assert!(ui.find(words).is_ok(), "the window does not show {words}");
        }
        assert!(ui.find("Close the tab").is_err());
        assert!(ui.click("Add pane").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            sent.as_slice(),
            [Message::Shortcut(Shortcut::Palette)]
        ));
        for message in sent {
            let _ = app.update(message);
        }
        let mut ui = iced_test::simulator(app.view());
        assert!(ui.find("Close the tab").is_ok(), "the palette did not open");
        if let Some(tool) = &app.tool {
            tool.close();
        }
    }

    /// The sessions list in the real window, with a made-up chat in every
    /// state. Run it as the test above is run:
    ///
    ///   KRANG_STATE_DIR=$(mktemp -d) cargo test -- --ignored sessions_list
    #[test]
    #[ignore = "opens the kd socket: run it with KRANG_STATE_DIR set to a throwaway folder"]
    fn the_sessions_list_goes_to_a_chat_and_reading_it_clears_ready() {
        use crate::chat::state::State;
        assert!(
            std::env::var_os("KRANG_STATE_DIR").is_some(),
            "set KRANG_STATE_DIR to a throwaway folder"
        );
        let (mut app, _unrun) = App::boot(super::super::Options {
            layouts: Vec::new(),
            fresh: true,
            selftest: None,
            ..Default::default()
        });
        app.persist = false;
        let _ = super::super::sessions::scene(&mut app);
        let _ = app.update(Message::WindowFocus(true));
        let states: Vec<State> = app.live.rows.iter().map(|row| row.state).collect();
        let mut sorted = states.clone();
        sorted.sort();
        assert_eq!(states, sorted, "the rows are not in priority order");
        assert_eq!(app.live.headline(), Some((State::NeedsInput, 1)));
        let ready = app.live.rows.iter().find(|row| row.state == State::Ready);
        let Some(ready) = ready.map(|row| row.pane) else {
            panic!("no chat is ready");
        };

        // The list is on show, with the hidden chat's title held back.
        let mut ui = iced_test::simulator(app.view());
        for words in ["Sessions", "1 needs you", "2 running", "Title hidden"] {
            assert!(ui.find(words).is_ok(), "the window does not show {words}");
        }
        let held = app.live.rows.iter().find(|row| row.local_only);
        assert_eq!(held.map(|row| row.title.as_str()), Some("Title hidden"));
        assert_eq!(held.map(|row| row.last_line.is_none()), Some(true));
        assert!(
            ui.click("The columns are renamed and the tests pass.")
                .is_ok()
        );
        for message in ui.into_messages().collect::<Vec<_>>() {
            let _ = app.update(message);
        }
        // The click went to the chat, and looking at it made it idle.
        assert_eq!(app.focused_id(), Some(ready));
        let row = app.live.rows.iter().find(|row| row.pane == ready);
        assert_eq!(row.map(|row| row.state), Some(State::Idle));

        // The shortcut goes to the chat that asked a question, then on.
        let _ = app.update(Message::Shortcut(Shortcut::UrgentChat));
        let asked = app.focused_id();
        let row = app.live.rows.iter().find(|row| Some(row.pane) == asked);
        assert_eq!(row.map(|row| row.state), Some(State::NeedsInput));
        let _ = app.update(Message::Shortcut(Shortcut::UrgentChat));
        assert_ne!(app.focused_id(), asked);
        let _ = app.update(Message::Shortcut(Shortcut::Sessions));
        assert_eq!(
            app.pinned_of(app.tab()),
            Some(super::super::Pinned::Dashboard)
        );

        for id in app.panes.keys().copied().collect::<Vec<_>>() {
            app.drop_pane(id);
        }
        if let Some(tool) = &app.tool {
            tool.close();
        }
    }

    /// Notes through the real window's `kd` handler, between the made-up
    /// chats. No agent is started: Send is clicked but not carried out.
    ///
    ///   KRANG_STATE_DIR=$(mktemp -d) cargo test -- --ignored a_note_from
    #[test]
    #[ignore = "opens the kd socket: run it with KRANG_STATE_DIR set to a throwaway folder"]
    fn a_note_from_one_chat_waits_in_another_until_the_person_sends_it() {
        use crate::chat::Agent;
        use crate::kd::protocol::{Command, pane_name};
        assert!(std::env::var_os("KRANG_STATE_DIR").is_some());
        let (mut app, _unrun) = App::boot(super::super::Options {
            layouts: Vec::new(),
            fresh: true,
            selftest: None,
            ..Default::default()
        });
        app.persist = false;
        let _ = super::super::sessions::scene(&mut app);
        let _ = app.update(Message::WindowFocus(true));
        let pane_of = |app: &App, agent: Agent| {
            let row = app.live.rows.iter().find(|row| row.agent == agent);
            row.map_or(0, |row| row.pane)
        };
        let (codex, qwen, held) = (
            pane_of(&app, Agent::Codex),
            pane_of(&app, Agent::Qwen),
            pane_of(&app, Agent::Local),
        );
        let note = |to: u64, text: &str| Command::Note {
            to: pane_name(to),
            text: text.to_string(),
        };

        // What a calling agent is told about the others.
        let (listed, _) = app.run_tool(codex, Command::Sessions);
        let listed = listed.data.map(|data| data.to_string()).unwrap_or_default();
        assert!(listed.contains("Stream the export in pages"), "{listed}");
        for hidden in ["payroll", "tide table", "/src/", "Reading the export"] {
            assert!(!listed.contains(hidden), "{hidden} is in {listed}");
        }

        // Every refusal comes back with its reason, and leaves no card.
        let long = "a".repeat(501);
        for (to, text, why) in [
            (held, "what are the totals?", "local only"),
            (9999, "hello", "another window"),
            (codex, "hello", "for itself"),
            (qwen, long.as_str(), "at most 500"),
        ] {
            let (answer, _) = app.run_tool(codex, note(to, text));
            let said = answer.error.unwrap_or_default();
            assert!(!answer.ok && said.contains(why), "{why}: {said}");
        }
        let (answer, _) = app.run_tool(held, note(codex, "the totals differ"));
        assert!(answer.error.is_some_and(|said| said.contains("local only")));
        if let Some(Body::Chat(chat)) = app.panes.get_mut(&qwen).map(|pane| &mut pane.body) {
            chat.refuses_notes = true;
        }
        let (answer, _) = app.run_tool(codex, note(qwen, "hello"));
        assert!(
            answer
                .error
                .is_some_and(|said| said.contains("takes no notes"))
        );

        // A note that passes waits as a card and starts nothing.
        let claude = app.live.rows.first().map_or(0, |row| row.pane);
        let said = |app: &App| match app.panes.get(&claude).map(|pane| &pane.body) {
            Some(Body::Chat(chat)) => (chat.transcript.items.len(), chat.is_running()),
            _ => (0, true),
        };
        let before = said(&app);
        let (answer, _) = app.run_tool(codex, note(claude, "The reader is ported."));
        assert!(answer.ok, "{:?}", answer.error);
        assert_eq!(said(&app), before, "the receiving agent was told");
        let _ = app.update(Message::Sessions(
            super::super::sessions::SessionsMessage::Jump(claude),
        ));
        let mut ui = iced_test::simulator(app.view());
        assert!(ui.find("From Port the importer to streams, Codex:").is_ok());
        assert!(ui.find("The reader is ported.").is_ok());
        assert!(ui.click("Send to this agent").is_ok());
        let sent: Vec<Message> = ui.into_messages().collect();
        let pressed = |message: &Message| matches!(message, Message::Chat(id, ChatMessage::NoteSend(1)) if *id == claude);
        assert!(sent.iter().any(pressed), "{sent:?}");
        // The person's own note passes where an agent's is refused, and
        // one that is too long says so and stays in the form.
        use super::super::sessions::SessionsMessage;
        // A notice starts a timer, which needs a runtime to be made in.
        let timers = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build();
        let _timers = timers.as_ref().map(tokio::runtime::Runtime::enter);
        for (to, text, waits) in [(qwen, "Use ISO dates.", true), (held, long.as_str(), false)] {
            let _ = app.update(Message::Sessions(SessionsMessage::Compose(to)));
            let _ = app.update(Message::Sessions(SessionsMessage::Draft(text.to_string())));
            let _ = app.update(Message::Sessions(SessionsMessage::Leave));
            assert_eq!(app.live.draft.is_none(), waits, "{text}");
            let notice = app.notice.as_ref().map(|(_, said)| said.clone());
            let notice = notice.unwrap_or_default();
            assert_eq!(notice.contains("waits in that chat"), waits, "{notice}");
        }
        // Dismiss is carried out: the card goes and no turn starts.
        let _ = app.update(Message::Chat(claude, ChatMessage::NoteDismiss(1)));
        assert_eq!(said(&app), (before.0 + 1, false));
        assert!(iced_test::simulator(app.view()).find("Dismiss").is_err());

        for id in app.panes.keys().copied().collect::<Vec<_>>() {
            app.drop_pane(id);
        }
        if let Some(tool) = &app.tool {
            tool.close();
        }
    }
}
