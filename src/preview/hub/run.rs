//! Starting the hub for one simulator, and knowing it is safe to show.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Child;

use super::{Setup, command, stop};

/// How long the hub may take to print its link and to answer.
const READY_WITHIN: Duration = Duration::from_secs(60);

/// The page's address. It holds the token, so it is never printed: not in
/// a log, an error, a saved layout or `kd` output.
#[derive(Clone, PartialEq, Eq)]
pub struct Address(String);

impl std::fmt::Debug for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Address(hidden)")
    }
}

/// A hub that runs and answers, on this Mac only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hub {
    /// Its process group, which its helpers share.
    pub group: i32,
    pub port: u16,
    page: Address,
}

impl Hub {
    /// The one place its page may go.
    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// The page with its token, for the web view only.
    pub fn page(&self) -> &str {
        &self.page.0
    }

    /// A made-up hub, for tests of what holds one.
    #[cfg(test)]
    pub fn made_up(group: i32, port: u16, token: &str) -> Self {
        Self {
            group,
            port,
            page: Address(format!("http://127.0.0.1:{port}/?token={token}")),
        }
    }
}

/// What the hub is started with. Always the token, always this Mac only,
/// always H.264: WebRTC opened ports on the local network.
pub fn args(program: &Path, port: u16, udid: &str) -> Vec<String> {
    let mut args = vec![program.to_string_lossy().into_owned()];
    args.extend(
        [
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--platform",
            "ios",
            "--single-device",
            udid,
            "--require-token",
            "--hide-sidebar",
            "--hide-boot-device",
            "--transport",
            "h264",
        ]
        .map(String::from),
    );
    args
}

/// A port no one listens on now. Another program could take it before the
/// hub does: the hub then fails to start and says so.
pub fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| format!("No free port on this Mac: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("No free port on this Mac: {error}"))?
        .port();
    Ok(port)
}

/// The page from the hub's `Local:` line, at 127.0.0.1 where it listens.
pub fn link(line: &str, port: u16) -> Option<String> {
    let (_, rest) = ["localhost", "127.0.0.1"]
        .iter()
        .find_map(|host| line.split_once(&format!("http://{host}:{port}/?token=")))?;
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (token.len() >= 16).then(|| format!("http://127.0.0.1:{port}/?token={token}"))
}

/// The addresses in `lsof -F n` output that take connections from beyond
/// this Mac. A connection to somewhere has an arrow and is left out.
pub fn outside(lsof: &str) -> Vec<String> {
    lsof.lines()
        .filter_map(|line| line.strip_prefix('n'))
        .filter(|name| !name.contains("->"))
        .filter(|name| !(name.starts_with("127.") || name.starts_with("[::1]:")))
        .map(String::from)
        .collect()
}

/// What the group listens on, as `lsof` prints it.
async fn listening(setup: &Setup, group: i32) -> Result<String, String> {
    if group <= 1 {
        return Err(String::from("The hub has no group of its own."));
    }
    let lsof = Path::new("/usr/sbin/lsof");
    let said = command(setup, lsof)
        .args(["-nP", "-a", "-g", &group.to_string(), "-i", "-Fn"])
        .output();
    let said = tokio::time::timeout(Duration::from_secs(20), said)
        .await
        .map_err(|_| String::from("lsof gave no answer"))?
        .map_err(|error| format!("lsof did not start: {error}"))?;
    // lsof ends with 1 when the group has no socket at all.
    Ok(String::from_utf8_lossy(&said.stdout).into_owned())
}

/// Whether `/healthz` answers 200.
fn healthy(port: u16) -> bool {
    let ask = || -> std::io::Result<bool> {
        let mut stream = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, port).into(),
            Duration::from_secs(2),
        )?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(b"GET /healthz HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")?;
        let mut head = [0; 12];
        stream.read_exact(&mut head)?;
        Ok(head.ends_with(b" 200"))
    };
    ask().unwrap_or(false)
}

async fn wait_healthy(port: u16, child: &mut Child) -> Result<(), String> {
    let end = Instant::now() + READY_WITHIN;
    while Instant::now() < end {
        if tokio::task::spawn_blocking(move || healthy(port))
            .await
            .unwrap_or(false)
        {
            return Ok(());
        }
        if child.try_wait().ok().flatten().is_some() {
            return Err(String::from("The hub stopped before it answered."));
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err(String::from("The hub did not answer within a minute."))
}

/// Reads the hub's output until its link. The rest is read and dropped, so
/// the hub never waits on a full pipe.
async fn wait_link(port: u16, child: &mut Child) -> Result<String, String> {
    let out = child
        .stdout
        .take()
        .ok_or("The hub's output was not kept.")?;
    let mut lines = BufReader::new(out).lines();
    let found = tokio::time::timeout(READY_WITHIN, async {
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(page) = link(&line, port) {
                return Some(page);
            }
        }
        None
    })
    .await;
    tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} });
    match found {
        Ok(Some(page)) => Ok(page),
        Ok(None) => Err(String::from("The hub stopped before it was ready.")),
        Err(_) => Err(String::from("The hub gave no link within a minute.")),
    }
}

/// Starts the hub for one simulator. The person pressed for it, or it ran
/// before and its simulator came back. Returns once it answers, on this Mac
/// only. The child is the caller's to wait on: it ends when the hub does.
/// `spawned` hears the group as soon as there is one, to note it for the
/// next start in case this app does not quit cleanly.
pub async fn start(
    setup: &Setup,
    udid: &str,
    spawned: impl FnOnce(i32),
) -> Result<(Hub, Child), String> {
    let node = setup.node.as_ref().ok_or("Node.js was not found.")?;
    if !setup.installed() {
        return Err(String::from("The hub is not installed."));
    }
    let private = setup.private_dir();
    for dir in ["hub", "sim"] {
        std::fs::create_dir_all(private.join(dir))
            .map_err(|error| format!("The hub's folder was not made: {error}"))?;
    }
    let port = free_port()?;
    let mut child = command(setup, node)
        .args(args(&setup.program(), port, udid))
        .env("EXPO_DEVICE_HUB_STATE_DIR", private.join("hub"))
        .env("SERVE_SIM_STATE_DIR", private.join("sim"))
        .current_dir(&setup.folder)
        .stderr(std::process::Stdio::null())
        // The group's own lead, so one signal reaches its helpers too.
        .process_group(0)
        // Stopped with SIGTERM and a wait, never by being dropped.
        .kill_on_drop(false)
        .spawn()
        .map_err(|error| format!("Node.js did not start: {error}"))?;
    let group = child
        .id()
        .and_then(|id| i32::try_from(id).ok())
        .unwrap_or(0);
    spawned(group);
    let ready = async {
        let page = wait_link(port, &mut child).await?;
        wait_healthy(port, &mut child).await?;
        let wide = outside(&listening(setup, group).await?);
        if !wide.is_empty() {
            return Err(String::from(
                "The hub listened beyond this Mac, so it was stopped.",
            ));
        }
        Ok(page)
    };
    match ready.await {
        Ok(page) => Ok((
            Hub {
                group,
                port,
                page: Address(page),
            },
            child,
        )),
        Err(why) => {
            stop::stop(group);
            Err(why)
        }
    }
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
