//! The calendars the person named in `settings.toml`, fetching each one's
//! `.ics` feed, and the last good copy kept for when there is no network.
//!
//! ```toml
//! [[calendars]]
//! name = "Work"
//! url = "https://calendar.example.com/private-abc123/basic.ics"
//! ```
//!
//! The link is a secret: whoever holds it can read the calendar. It is
//! never logged, shown, or put in an error. Errors name the calendar. The
//! link goes to `curl` on its standard input, so it is not in the list of
//! running programs either.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::ics::{self, Feed};
use super::zone::Zone;
use crate::shell::store;

/// A private link. It does not print.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("[link hidden]")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    pub name: String,
    link: Secret,
}

/// The calendars `settings.toml` names. A calendar with no name, a name
/// used twice or a link that is not `https://` is an error, and the error
/// never holds the link.
pub fn configured(text: &str) -> Result<Vec<Calendar>, String> {
    // The parser's own message can quote the line it stopped at, and that
    // line may be the link. Only the line's number is passed on.
    let table: toml::Table = toml::from_str(text).map_err(|error| {
        let line = error
            .span()
            .map(|span| text[..span.start.min(text.len())].lines().count());
        match line {
            Some(line) => format!("settings.toml is not valid TOML near line {}", line.max(1)),
            None => String::from("settings.toml is not valid TOML"),
        }
    })?;
    let listed = match table.get("calendars") {
        None => return Ok(Vec::new()),
        Some(toml::Value::Array(listed)) => listed,
        Some(_) => {
            return Err(String::from(
                "calendars is not a list of [[calendars]] tables",
            ));
        }
    };
    let mut calendars: Vec<Calendar> = Vec::new();
    for (index, entry) in listed.iter().enumerate() {
        let text = |key: &str| entry.get(key).and_then(toml::Value::as_str).map(str::trim);
        let place = format!("[[calendars]] entry {}", index + 1);
        let name = text("name").filter(|name| !name.is_empty());
        let name = name.ok_or(format!("{place} has no name"))?;
        let link = text("url").ok_or(format!("{place} ({name}) has no url"))?;
        // A webcal link is the same feed over https.
        let link = match link.strip_prefix("webcal://") {
            Some(rest) => format!("https://{rest}"),
            None => link.to_string(),
        };
        let plain = link
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && c != '"' && c != '\\');
        if !plain || !(link.starts_with("https://") || link.starts_with("file:///")) {
            return Err(format!(
                "{place} ({name}) has a url that is not an https:// link"
            ));
        }
        if calendars
            .iter()
            .any(|known| store::slug(&known.name) == store::slug(name))
        {
            return Err(format!("{place} uses the name {name} a second time"));
        }
        calendars.push(Calendar {
            name: name.to_string(),
            link: Secret(link),
        });
    }
    Ok(calendars)
}

/// The calendars in the settings file of a state folder, or why the file
/// was not used. A missing file is no calendars.
pub fn load(dir: &Path) -> Result<Vec<Calendar>, String> {
    let file = dir.join(crate::chat::harness::SETTINGS_FILE);
    match std::fs::read_to_string(file) {
        Ok(text) => configured(&text),
        Err(_) => Ok(Vec::new()),
    }
}

fn cache_file(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let file = format!("{}.{extension}", store::slug(name));
    dir.join("calendars").join(file)
}

/// A calendar's events from its last good copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cached {
    pub name: String,
    pub feed: Feed,
    /// When the copy was fetched, in seconds since 1970. None is never.
    pub fetched: Option<u64>,
}

pub fn cached(dir: &Path, calendar: &Calendar) -> Cached {
    let read = |extension| std::fs::read_to_string(cache_file(dir, &calendar.name, extension)).ok();
    let text = read("ics");
    Cached {
        name: calendar.name.clone(),
        fetched: text
            .as_ref()
            .and_then(|_| read("fetched")?.trim().parse().ok()),
        feed: ics::read(&text.unwrap_or_default()),
    }
}

/// When a calendar's last good copy was fetched. None is never.
pub fn fetched_at(dir: &Path, calendar: &Calendar) -> Option<u64> {
    let file = cache_file(dir, &calendar.name, "ics");
    let at = std::fs::read_to_string(file.with_extension("fetched")).ok()?;
    file.exists().then(|| at.trim().parse().ok())?
}

/// What the viewer does not read in full, counted over every calendar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gaps {
    /// Repeating events with a rule that is not read.
    pub rules: usize,
    /// Events in a zone that is not converted.
    pub zones: usize,
    /// Events whose start could not be read.
    pub starts: usize,
}

/// The calendars as the pane shows them.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub calendars: Vec<Calendar>,
    /// Why `settings.toml` was not used for calendars, when it was not.
    pub refused: Option<String>,
    /// The last good copy of each calendar.
    pub feeds: Vec<Cached>,
    pub gaps: Gaps,
}

/// Reads the settings and each calendar's last good copy. A large calendar
/// takes a while, so call it off the window's thread.
pub fn open(dir: &Path, zone: &Zone) -> Loaded {
    let (calendars, refused) = match load(dir) {
        Ok(calendars) => (calendars, None),
        Err(refused) => (Vec::new(), Some(refused)),
    };
    let feeds: Vec<Cached> = calendars
        .iter()
        .map(|calendar| cached(dir, calendar))
        .collect();
    let count = |of: &dyn Fn(&Cached) -> usize| feeds.iter().map(of).sum::<usize>();
    let gaps = Gaps {
        rules: count(&|cached| cached.feed.unread_rules()),
        zones: count(&|cached| cached.feed.unconverted(zone)),
        starts: count(&|cached| cached.feed.unread),
    };
    Loaded {
        calendars,
        refused,
        feeds,
        gaps,
    }
}

const CURL: &str = "/usr/bin/curl";
/// The longest one fetch may take, in seconds.
const TIMEOUT: &str = "20";
const LARGEST: &str = "20000000";

/// A plain reason for one of curl's exit codes. curl's own words are not
/// used because they can hold the host or the link.
fn reason(code: Option<i32>) -> String {
    String::from(match code {
        // A redirect to an address that is not https is not followed.
        Some(1) => "the link led to an address that is not https",
        Some(6) => "the host was not found",
        Some(7) => "could not connect",
        Some(22) => "the server refused the link",
        Some(28) => "timed out",
        Some(35 | 51 | 58 | 59 | 60 | 77) => "no secure connection could be made",
        Some(37) => "the file could not be read",
        Some(47) => "too many redirects",
        Some(63) => "the feed is too large",
        Some(code) => return format!("curl stopped with code {code}"),
        None => "the fetch was stopped",
    })
}

/// Fetches a calendar's feed with the system's curl. This waits for the
/// network, so call it off the window's thread.
pub fn fetch(calendar: &Calendar) -> Result<String, String> {
    let mut curl = Command::new(CURL);
    // -q first: the person's own curl settings are not used.
    curl.args(["-q", "--fail", "--silent", "--location", "--globoff"])
        .args(["--max-time", TIMEOUT, "--max-filesize", LARGEST])
        .args(["--proto", "=https,file", "--proto-redir", "=https"])
        .args(["--config", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = curl
        .spawn()
        .map_err(|_| format!("{CURL} could not be started"))?;
    if let Some(mut input) = child.stdin.take() {
        // A failed write shows as curl's own failure below.
        let _ = writeln!(input, "url = \"{}\"", calendar.link.0);
    }
    let output = child
        .wait_with_output()
        .map_err(|_| String::from("the fetch was stopped"))?;
    if !output.status.success() {
        return Err(reason(output.status.code()));
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    checked(&text).map(|()| text)
}

/// Whether a feed may replace the last good copy. It is read in full
/// first, so one that cannot be read never takes a good copy's place.
fn checked(text: &str) -> Result<(), String> {
    if !text.contains("BEGIN:VCALENDAR") {
        return Err(String::from("the link did not give a calendar"));
    }
    if !text.contains("END:VCALENDAR") {
        return Err(String::from("the calendar was cut short"));
    }
    let feed = ics::read(text);
    if feed.events.is_empty() && feed.unread > 0 {
        return Err(String::from("none of its events could be read"));
    }
    Ok(())
}

fn write_private(file: &Path, text: &str) -> std::io::Result<()> {
    let temporary = file.with_extension("tmp");
    std::fs::write(&temporary, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(temporary, file)
}

/// Fetches every calendar and keeps each good copy with `now` as the time
/// it was fetched. A calendar that fails keeps its last good copy. Each
/// line returned names a calendar that failed and why.
pub fn refresh(dir: &Path, calendars: &[Calendar], now: u64) -> Vec<String> {
    let mut failures = Vec::new();
    for calendar in calendars {
        let kept = fetch(calendar).and_then(|text| {
            let file = cache_file(dir, &calendar.name, "ics");
            let keep = || {
                std::fs::create_dir_all(dir.join("calendars"))?;
                write_private(&file, &text)?;
                write_private(&file.with_extension("fetched"), &now.to_string())
            };
            keep().map_err(|error| format!("its copy could not be kept ({})", error.kind()))
        });
        failures.extend(kept.err().map(|why| format!("{}: {why}", calendar.name)));
    }
    failures
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "https://calendar.example.com/private-abc123/basic.ics";

    #[test]
    fn calendars_are_read_and_the_link_never_prints() {
        let text = format!(
            "[agents]\nclaude = \"claude\"\n\n[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\"\n\n\
[[calendars]]\nname = \"Home\"\nurl = \"webcal://calendar.example.com/home.ics\"\n"
        );
        let calendars = configured(&text).unwrap();
        let names: Vec<&str> = calendars.iter().map(|known| known.name.as_str()).collect();
        assert_eq!(names, ["Work", "Home"]);
        assert_eq!(calendars[0].link.0, LINK);
        assert_eq!(calendars[1].link.0, "https://calendar.example.com/home.ics");
        let printed = format!("{calendars:?}");
        assert!(!printed.contains("example.com"), "{printed}");
        assert_eq!(
            configured("[agents]\nclaude = \"claude\"\n"),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_refused_settings_file_never_quotes_the_link() {
        let wrong = [
            // The closing quote is missing: the parser stops on this line.
            format!("[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\n"),
            format!("calendars = \"{LINK}\"\n"),
            format!("[[calendars]]\nurl = \"{LINK}\"\n"),
            format!(
                "[[calendars]]\nname = \"Work\"\nurl = \"http://{}\"\n",
                &LINK[8..]
            ),
            format!("[[calendars]]\nname = \"Work\"\nurl = \"{LINK} x\"\n"),
            format!(
                "[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\"\n[[calendars]]\nname = \"work\"\nurl = \"{LINK}\"\n"
            ),
            String::from("[[calendars]]\nname = \"Work\"\n"),
        ];
        for text in wrong {
            let refused = configured(&text).unwrap_err();
            assert!(
                !refused.contains("example") && !refused.contains("abc123"),
                "{refused}"
            );
        }
        let refused = configured(&format!("[[calendars]]\nname = \"Work\"\nurl = \"{LINK}\n"));
        assert_eq!(
            refused.unwrap_err(),
            "settings.toml is not valid TOML near line 3"
        );
    }

    #[test]
    fn a_feed_is_fetched_from_a_local_file_kept_and_read_offline() {
        let dir = std::env::temp_dir().join(format!("krang-feeds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let source = dir.join("made-up.ics");
        let event = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:Stand-up\nDTSTART:20260302T093000Z\nEND:VEVENT\nEND:VCALENDAR\n";
        std::fs::write(&source, event).unwrap();
        let settings = format!(
            "[[calendars]]\nname = \"Work\"\nurl = \"file://{0}\"\n[[calendars]]\nname = \"Gone\"\nurl = \"file://{0}.missing\"\n",
            source.display()
        );
        let calendars = configured(&settings).unwrap();
        assert_eq!(cached(&dir, &calendars[0]).fetched, None);

        let failures = refresh(&dir, &calendars, 1_772_442_000);
        assert_eq!(failures, ["Gone: the file could not be read"]);
        let kept = cached(&dir, &calendars[0]);
        assert_eq!(kept.fetched, Some(1_772_442_000));
        assert_eq!(kept.feed.events[0].title, "Stand-up");

        // The source goes away and stops being a calendar: the last good
        // copy stays, with the time it was fetched.
        std::fs::write(&source, "<html>Sign in</html>").unwrap();
        let failures = refresh(&dir, &calendars[..1], 1_772_445_600);
        assert_eq!(failures, ["Work: the link did not give a calendar"]);
        assert_eq!(cached(&dir, &calendars[0]), kept);
        // So does a feed that is cut short, or that holds no event with a
        // start this app can read.
        for (bad, why) in [
            (&event[..event.len() - 20], "the calendar was cut short"),
            (
                "BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:202\u{e9}0302\nEND:VEVENT\nEND:VCALENDAR\n",
                "none of its events could be read",
            ),
        ] {
            std::fs::write(&source, bad).unwrap();
            let failures = refresh(&dir, &calendars[..1], 1_772_445_600);
            assert_eq!(failures, [format!("Work: {why}")]);
            assert_eq!(cached(&dir, &calendars[0]), kept);
        }
        // A calendar with nothing in it is a good one.
        assert_eq!(checked("BEGIN:VCALENDAR\nEND:VCALENDAR\n"), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
