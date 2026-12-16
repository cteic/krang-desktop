//! The app's end of the `kd` pane tool: the socket, the secret each
//! terminal pane gets, and the hand-over of a request to the window.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::UnboundedSender;

use crate::chat::KdLink;
use crate::kd::protocol::{
    Command, ENV_CLI, ENV_PANE, ENV_SOCKET, ENV_TOKEN, PERMIT_ANSWER_WITHIN, PERMIT_LONGEST,
    Request, Response, Verdict, pane_name,
};
use crate::kd::server::{self, Scope, Tokens};
use crate::kd::shell_env;

/// How long the socket's thread waits for the window to answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// How often a wait looks whether the break is over.
const LOOK_AGAIN: Duration = Duration::from_millis(250);

/// A request that carried its pane's secret, and where the answer goes.
#[derive(Clone)]
pub struct ToolCall {
    pub request: Request,
    reply: Arc<Mutex<Option<SyncSender<Response>>>>,
    /// The time to answer a permit request ran out, and the agent has
    /// been told no. This is not a request: there is nothing to answer.
    pub lapsed: bool,
}

impl std::fmt::Debug for ToolCall {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The secret stays out of logs.
        formatter
            .debug_struct("ToolCall")
            .field("pane", &self.request.pane)
            .field("command", &self.request.command)
            .finish_non_exhaustive()
    }
}

impl ToolCall {
    /// Sends the answer, once. False when the wait for it had ended, or it
    /// was answered before.
    pub fn answer(&self, response: Response) -> bool {
        // The send is inside the lock, so `wait` sees either the sender or
        // the answer, never neither.
        self.reply.lock().is_ok_and(|mut reply| {
            reply
                .take()
                .is_some_and(|reply| reply.try_send(response).is_ok())
        })
    }

    /// Whether this is the same request, not one that reads the same.
    pub fn same(&self, other: &ToolCall) -> bool {
        Arc::ptr_eq(&self.reply, &other.reply)
    }

    /// Waits for the window's answer. None when the time ran out: from
    /// then on `answer` returns false, so a late yes is never taken for
    /// one that arrived.
    fn wait(&self, answer: &Receiver<Response>, within: Duration) -> Option<Response> {
        if let Ok(response) = answer.recv_timeout(within) {
            return Some(response);
        }
        drop(self.reply.lock().ok().and_then(|mut reply| reply.take()));
        answer.try_recv().ok()
    }

    /// [`ToolCall::wait`] on a clock that stands still while a break covers
    /// the window, up to the longest the agent itself waits.
    fn wait_for_person(
        &self,
        answer: &Receiver<Response>,
        patience: Patience,
        cover: &Cover,
    ) -> Option<Response> {
        let (asked, (before, _)) = (Instant::now(), cover.read());
        loop {
            let (covered, up) = cover.read();
            let allowed = patience.within + covered.saturating_sub(before);
            let left = allowed
                .min(patience.longest)
                .saturating_sub(asked.elapsed());
            if left.is_zero() {
                return self.wait(answer, Duration::ZERO);
            }
            // With the cover up the time left stays the same, so a short
            // time left is not asked about more than four times a second.
            let floor = if up { LOOK_AGAIN } else { Duration::ZERO };
            let end = patience.longest.saturating_sub(asked.elapsed());
            if let Ok(response) = answer.recv_timeout(left.max(floor).min(end)) {
                return Some(response);
            }
        }
    }
}

#[cfg(test)]
impl ToolCall {
    /// A permit request from `pane`, and where its answer arrives.
    pub fn for_test(pane: u64) -> (Self, Receiver<Response>) {
        Self::for_test_of(
            pane,
            Command::Permit {
                tool: String::from("Bash"),
                input: serde_json::json!({}),
                id: String::new(),
            },
        )
    }

    /// Any request from `pane`, and where its answer arrives.
    pub fn for_test_of(pane: u64, command: Command) -> (Self, Receiver<Response>) {
        let (reply, answer) = sync_channel(1);
        let request = Request {
            v: crate::kd::protocol::VERSION,
            pane,
            token: String::new(),
            command,
        };
        let call = Self {
            request,
            reply: Arc::new(Mutex::new(Some(reply))),
            lapsed: false,
        };
        (call, answer)
    }
}

impl crate::chat::permit::Reply for ToolCall {
    fn send(&self, verdict: &Verdict) -> bool {
        self.answer(verdict.response())
    }
}

/// How long a break has covered the window. Nobody can answer a request
/// then, so that time does not count against the person.
#[derive(Clone, Default)]
pub struct Cover(Arc<Mutex<Covered>>);

#[derive(Default)]
struct Covered {
    before: Duration,
    since: Option<Instant>,
}

impl Cover {
    /// Notes whether the cover is up now.
    pub fn set(&self, up: bool) {
        let Ok(mut covered) = self.0.lock() else {
            return;
        };
        match (covered.since, up) {
            (None, true) => covered.since = Some(Instant::now()),
            (Some(since), false) => {
                covered.before += since.elapsed();
                covered.since = None;
            }
            _ => {}
        }
    }

    /// The covered time so far, and whether the cover is up.
    fn read(&self) -> (Duration, bool) {
        self.0.lock().map_or((Duration::ZERO, false), |covered| {
            let now = covered
                .since
                .map_or(Duration::ZERO, |since| since.elapsed());
            (covered.before + now, covered.since.is_some())
        })
    }
}

/// How long the person has to answer a permit request.
#[derive(Clone, Copy)]
struct Patience {
    /// With the window in front of them.
    within: Duration,
    /// With the covered time added on. The agent gives up after this.
    longest: Duration,
}

/// Hands a request to the window and waits for the answer. A permit
/// request, or a command to run in a terminal, waits for a person. When nobody answers in time the answer is
/// no, and the window is told so the pane stops showing the request.
fn ask_window(
    calls: &UnboundedSender<ToolCall>,
    request: Request,
    patience: Patience,
    cover: &Cover,
) -> Response {
    let permit = matches!(request.command, Command::Permit { .. });
    let waits = request.command.waits_for_person();
    let (reply, answer) = sync_channel(1);
    let call = ToolCall {
        request,
        reply: Arc::new(Mutex::new(Some(reply))),
        lapsed: false,
    };
    if calls.send(call.clone()).is_err() {
        return Response::err("the app is closing");
    }
    let answered = if waits {
        call.wait_for_person(&answer, patience, cover)
    } else {
        call.wait(&answer, ANSWER_WITHIN)
    };
    match answered {
        Some(response) => response,
        None if waits => {
            let _ = calls.send(ToolCall {
                lapsed: true,
                ..call
            });
            if permit {
                Verdict::deny(crate::chat::permit::TOO_LATE).response()
            } else {
                Response::err(crate::chat::permit::TOO_LATE)
            }
        }
        None => Response::err("the app did not answer in time"),
    }
}

pub struct Tool {
    socket: PathBuf,
    /// The `kd` link, and the directory it is in.
    cli: Option<PathBuf>,
    /// The zsh startup files are in the link's directory.
    wrapped: bool,
    tokens: Tokens,
    cover: Cover,
}

impl Tool {
    /// Opens the socket and starts answering on a thread of its own. The
    /// thread blocks in `accept`, so it costs nothing while nobody asks.
    pub fn start(
        state_dir: Option<&Path>,
        calls: UnboundedSender<ToolCall>,
    ) -> Result<Self, String> {
        let dir = server::socket_dir(state_dir);
        let (listener, socket) = server::bind(&dir).map_err(|error| error.to_string())?;
        let tokens = Tokens::default();
        let cli = std::env::current_exe()
            .ok()
            .and_then(|program| server::link_tool(&server::tool_dir(&dir), &program).ok());
        // A profile may replace PATH outright, which would drop `kd`. zsh
        // reads these files instead and gets the tool back on PATH after.
        let wrapped = cli
            .as_deref()
            .and_then(Path::parent)
            .is_some_and(|bin| shell_env::write_zsh_dir(bin).is_ok());
        let serving = tokens.clone();
        let cover = Cover::default();
        let covering = cover.clone();
        let patience = Patience {
            within: PERMIT_ANSWER_WITHIN,
            longest: PERMIT_LONGEST,
        };
        std::thread::Builder::new()
            .name(String::from("kd-socket"))
            .spawn(move || {
                server::serve(listener, serving, move |request| {
                    ask_window(&calls, request, patience, &covering)
                });
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            socket,
            cli,
            wrapped,
            tokens,
            cover,
        })
    }

    /// What a terminal pane's shell gets, so `kd` in it reaches this app as
    /// that pane. Each call makes the pane a new secret.
    pub fn env(&self, pane: u64) -> Vec<(String, String)> {
        let Ok(token) = self.tokens.issue(pane) else {
            return Vec::new();
        };
        let mut env = vec![
            (
                String::from(ENV_SOCKET),
                self.socket.to_string_lossy().into_owned(),
            ),
            (String::from(ENV_PANE), pane_name(pane)),
            (String::from(ENV_TOKEN), token),
        ];
        if let Some(cli) = &self.cli {
            env.push((String::from(ENV_CLI), cli.to_string_lossy().into_owned()));
            if let Some(bin) = cli.parent() {
                let path = match std::env::var("PATH") {
                    Ok(path) if !path.is_empty() => format!("{}:{path}", bin.display()),
                    _ => format!("{}:/usr/bin:/bin", bin.display()),
                };
                env.push((String::from("PATH"), path));
                let zsh = std::env::var("SHELL").map_or(cfg!(target_os = "macos"), |shell| {
                    shell.is_empty() || shell_env::is_zsh(&shell)
                });
                if self.wrapped && zsh {
                    env.extend(shell_env::zsh_env(
                        bin,
                        bin,
                        std::env::var("ZDOTDIR").ok().as_deref(),
                        std::env::var("HOME").ok().as_deref(),
                    ));
                }
            }
        }
        env
    }

    /// What a chat pane's agent gets: the `kd mcp` server to start, and the
    /// variables that carry a fresh secret for that pane. A read-only chat's
    /// secret covers only the commands that show things. None when the tool
    /// has no link to run.
    pub fn agent_link(&self, pane: u64, safe: bool) -> Option<(KdLink, Vec<(String, String)>)> {
        let cli = self.cli.as_ref()?.to_string_lossy().into_owned();
        let scope = if safe { Scope::Safe } else { Scope::Full };
        let token = self.tokens.issue_scoped(pane, scope).ok()?;
        let env = vec![
            (
                String::from(ENV_SOCKET),
                self.socket.to_string_lossy().into_owned(),
            ),
            (String::from(ENV_PANE), pane_name(pane)),
            (String::from(ENV_TOKEN), token),
        ];
        Some((KdLink { cli, safe }, env))
    }

    #[cfg(test)]
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// Notes whether a break covers the window now.
    pub fn cover(&self, up: bool) {
        self.cover.set(up);
    }

    pub fn revoke(&self, pane: u64) {
        self.tokens.revoke(pane);
    }

    /// Removes the socket and the link. A process that crashes leaves
    /// them, and the next start sweeps them away.
    pub fn close(&self) {
        let _ = std::fs::remove_file(&self.socket);
        if let Some(cli) = &self.cli
            && let Some(bin) = cli.parent()
        {
            let _ = std::fs::remove_dir_all(bin);
        }
    }
}

impl Drop for Tool {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::permit::{Reply, TOO_LATE};
    use crate::kd::protocol::VERSION;

    fn request(command: Command) -> Request {
        Request {
            v: VERSION,
            pane: 3,
            token: String::from("secret"),
            command,
        }
    }

    fn permit() -> Command {
        Command::Permit {
            tool: String::from("Bash"),
            input: serde_json::json!({ "command": "rm -rf build" }),
            id: String::from("toolu_01"),
        }
    }

    fn within(milliseconds: u64) -> Patience {
        Patience {
            within: Duration::from_millis(milliseconds),
            longest: Duration::from_secs(20),
        }
    }

    #[test]
    fn the_time_a_break_covers_the_window_does_not_count_against_the_person() {
        let (calls, mut window) = tokio::sync::mpsc::unbounded_channel();
        let cover = Cover::default();
        cover.set(true);
        let asking = {
            let (calls, cover) = (calls.clone(), cover.clone());
            std::thread::spawn(move || ask_window(&calls, request(permit()), within(400), &cover))
        };
        // The break outlasts the time there is to answer.
        std::thread::sleep(Duration::from_millis(900));
        let call: ToolCall = window.try_recv().unwrap();
        assert!(window.try_recv().is_err(), "it expired under the cover");
        cover.set(false);
        assert!(call.send(&Verdict::Allow));
        assert_eq!(Verdict::read(&asking.join().unwrap()), Verdict::Allow);
        // The agent gives up at some point, cover or not.
        cover.set(true);
        let short = Patience {
            longest: Duration::from_millis(80),
            ..within(50)
        };
        let answer = ask_window(&calls, request(permit()), short, &cover);
        assert_eq!(Verdict::read(&answer), Verdict::deny(TOO_LATE));
        // With the break over the clock runs again.
        cover.set(false);
        let answer = ask_window(&calls, request(permit()), within(50), &cover);
        assert_eq!(Verdict::read(&answer), Verdict::deny(TOO_LATE));
    }

    #[test]
    fn a_permit_request_nobody_answers_is_a_no_and_the_window_is_told() {
        let (calls, mut window) = tokio::sync::mpsc::unbounded_channel();
        let answer = ask_window(&calls, request(permit()), within(50), &Cover::default());
        assert_eq!(Verdict::read(&answer), Verdict::deny(TOO_LATE));
        let (Ok(asked), Ok(lapsed)) = (window.try_recv(), window.try_recv()) else {
            panic!("the window was not told twice");
        };
        assert!(!asked.lapsed && lapsed.lapsed && lapsed.same(&asked));
        // A yes that comes after the time ran out does not arrive, and the
        // pane is told so.
        assert!(!asked.send(&Verdict::Allow));
        assert!(!lapsed.send(&Verdict::Allow));
    }

    #[test]
    fn the_windows_answer_reaches_the_asker_once() {
        for verdict in [Verdict::Allow, Verdict::deny("The person said no.")] {
            let (calls, mut window) = tokio::sync::mpsc::unbounded_channel();
            let sent = verdict.clone();
            let person = std::thread::spawn(move || {
                let call: ToolCall = window.blocking_recv()?;
                let first = call.send(&sent);
                // A second answer, whatever it says, goes nowhere.
                Some(first && !call.send(&Verdict::Allow) && !call.clone().send(&Verdict::Allow))
            });
            let answer = ask_window(&calls, request(permit()), within(5000), &Cover::default());
            assert_eq!(Verdict::read(&answer), verdict);
            assert_eq!(person.join().ok(), Some(Some(true)));
        }
        // Another command still gets the short wait and its own error.
        let (reply, answer) = sync_channel(1);
        let call = ToolCall {
            request: request(Command::Panes),
            reply: Arc::new(Mutex::new(Some(reply))),
            lapsed: false,
        };
        assert_eq!(call.wait(&answer, Duration::from_millis(20)), None);
    }
}
