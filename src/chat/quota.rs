//! What a CLI itself says about the plan's allowance and its models.
//!
//! Nothing here is worked out or estimated. A field holds what the CLI
//! printed, in the CLI's own unit, or it is empty. Read from `agy` 1.5.31
//! and `claude` 2.1.347 on 15 December 2026. `codex exec` prints no
//! allowance in its stream, but Codex writes one in its own session
//! records, see [`codex_limits`].

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::Agent;
use super::event::str_at;

/// One limit as a CLI reported it. Antigravity reports the share that is
/// left and a reset time as text. Claude Code reports a `utilization`
/// number and a reset time in seconds since 1970. Neither is converted to
/// the other.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Limit {
    /// The group of models the limit covers, when the CLI names one.
    pub group: String,
    /// The CLI's name for the limit, such as "Weekly Limit Remaining".
    pub name: String,
    /// The CLI's name for the window, such as "weekly", "5h" or "five_hour".
    pub window: String,
    /// Antigravity's `remaining_fraction`, from 0 to 1.
    pub remaining_fraction: Option<f64>,
    /// Claude Code's `utilization`. The stream does not say its unit.
    pub utilization: Option<f64>,
    /// Codex's `used_percent`, from 0 to 100.
    pub used_percent: Option<f64>,
    /// Antigravity's `reset_time`, as printed. Absent on an unused limit.
    pub reset_time: Option<String>,
    /// Claude Code's `resetsAt` or Codex's `resets_at`, in seconds since
    /// 1970.
    pub resets_at: Option<i64>,
    /// Claude Code's `status`, such as "allowed".
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Quota {
    pub limits: Vec<Limit>,
}

/// A model a CLI offers: the id its `--model` flag takes, and its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub label: String,
}

/// Reads what `agy usage --json` printed. None when it is not that.
pub fn parse_agy_usage(json: &str) -> Option<Quota> {
    let value: Value = serde_json::from_str(json.trim()).ok()?;
    let groups = value.pointer("/command/data/groups")?.as_array()?;
    let mut limits = Vec::new();
    for group in groups {
        let buckets = group.get("buckets").and_then(Value::as_array);
        for bucket in buckets.into_iter().flatten() {
            let text = |key: &str| str_at(bucket, key).unwrap_or_default().to_string();
            limits.push(Limit {
                group: str_at(group, "name").unwrap_or_default().to_string(),
                name: text("name"),
                window: text("window"),
                remaining_fraction: bucket.get("remaining_fraction").and_then(Value::as_f64),
                reset_time: str_at(bucket, "reset_time").map(String::from),
                ..Limit::default()
            });
        }
    }
    Some(Quota { limits })
}

/// Reads what `agy models` printed: one model a line, its id, a tab, then
/// its label. A line with no tab is not a model.
pub fn parse_agy_models(text: &str) -> Vec<Model> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(id, label)| Model {
            id: id.trim().to_string(),
            label: label.trim().to_string(),
        })
        .filter(|model| !model.id.is_empty())
        .collect()
}

/// Reads a `rate_limit_event` line from Claude Code's stream. One arrives
/// after each reply of a turn. None for any other line.
pub fn parse_claude_rate_limit(line: &str) -> Option<Quota> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    if str_at(&value, "type") != Some("rate_limit_event") {
        return None;
    }
    let windows = value
        .pointer("/rate_limit_info/unifiedWindows")?
        .as_object()?;
    let limits = windows
        .iter()
        .map(|(window, info)| Limit {
            window: window.clone(),
            utilization: info.get("utilization").and_then(Value::as_f64),
            resets_at: info.get("resetsAt").and_then(Value::as_i64),
            status: str_at(info, "status").map(String::from),
            ..Limit::default()
        })
        .collect();
    Some(Quota { limits })
}

/// A window's length in words. Codex writes it in minutes.
fn window_words(minutes: u64) -> String {
    let (count, unit) = match minutes {
        minutes if minutes > 0 && minutes % 1440 == 0 => (minutes / 1440, "day"),
        minutes if minutes > 0 && minutes % 60 == 0 => (minutes / 60, "hour"),
        minutes => (minutes, "minute"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural}")
}

/// Reads the `rate_limits` of a `token_count` event in a Codex session
/// record. None when it names no limit.
pub fn codex_limits(rate_limits: &Value) -> Option<Quota> {
    let limit = |name: &str| {
        let window = rate_limits.get(name)?;
        Some(Limit {
            group: str_at(rate_limits, "limit_id")
                .unwrap_or_default()
                .to_string(),
            name: name.to_string(),
            window: window
                .get("window_minutes")
                .and_then(Value::as_u64)
                .map(window_words)
                .unwrap_or_default(),
            used_percent: Some(window.get("used_percent")?.as_f64()?),
            resets_at: window.get("resets_at").and_then(Value::as_i64),
            ..Limit::default()
        })
    };
    let limits: Vec<Limit> = ["primary", "secondary"]
        .into_iter()
        .filter_map(limit)
        .collect();
    (!limits.is_empty()).then_some(Quota { limits })
}

/// Runs a program and gives what it printed, or says why not. It waits
/// no longer than `timeout`, then stops the program.
fn run(program: &Path, args: &[&str], path: &str, timeout: Duration) -> Result<String, String> {
    let name = program.display();
    let mut command = Command::new(program);
    // Asking for an allowance is never billed to a key.
    super::billing::strip(&mut command);
    let mut child = command
        .args(args)
        .env("PATH", path)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("start {name}: {error}"))?;
    let stdout = child.stdout.take();
    let reader = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stdout) = stdout {
            let _ = stdout.read_to_string(&mut text);
        }
        text
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(reader.join().unwrap_or_default()),
            Ok(Some(status)) => {
                return Err(format!("{name} {} ended with {status}", args.join(" ")));
            }
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{name} {} did not answer in {} s",
                    args.join(" "),
                    timeout.as_secs()
                ));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => return Err(format!("wait for {name}: {error}")),
        }
    }
}

fn run_agy(args: &[&str], timeout: Duration) -> Result<String, String> {
    let home = dirs::home_dir();
    let path = super::runner::agent_path(home.as_deref(), std::env::var("PATH").ok().as_deref());
    let program = super::runner::find_agent(Agent::Antigravity, &path)
        .ok_or_else(|| super::harness::missing(Agent::Antigravity))?;
    run(&program, args, &path, timeout)
}

/// Asks the Antigravity CLI for the account's limits. This blocks for up
/// to `timeout`, so call it away from the window's own thread. It asks
/// Google's service and spends no model turn.
pub fn agy_usage(timeout: Duration) -> Result<Quota, String> {
    let printed = run_agy(&["usage", "--json"], timeout)?;
    parse_agy_usage(&printed).ok_or_else(|| String::from("`agy usage --json` printed no limits"))
}

/// Asks the Antigravity CLI which models it offers. Blocks like
/// [`agy_usage`].
pub fn agy_models(timeout: Duration) -> Result<Vec<Model>, String> {
    Ok(parse_agy_models(&run_agy(&["models"], timeout)?))
}

/// The limits an agent's CLI will print on request. Only Antigravity has
/// a command for it. Claude Code reports limits inside a turn's stream,
/// see [`parse_claude_rate_limit`]. Codex writes them in its session
/// records, which the usage page reads. The others report none.
pub fn ask(agent: Agent, timeout: Duration) -> Result<Option<Quota>, String> {
    match agent {
        Agent::Antigravity => agy_usage(timeout).map(Some),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape `agy usage --json` printed, with made-up amounts and
    /// times and the long descriptions cut.
    const AGY_USAGE: &str = r#"{"conversation_id":"","status":"SUCCESS","response":"Gemini Models\tWeekly Limit Remaining\t75%\t2026-01-08T07:00:00Z\n","duration_seconds":0,"num_turns":0,"usage":{"input_tokens":0,"output_tokens":0,"thinking_tokens":0,"cache_read_tokens":0,"total_tokens":0},"command":{"name":"usage","data":{"description":"Within each group, models share a weekly limit and a 5-hour limit.","groups":[{"name":"Gemini Models","description":"Models within this group: Gemini 4 Neon","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","description":"You have used some of your weekly limit, it will fully refresh in 6 days, 20 hours.","window":"weekly","remaining_fraction":0.75,"reset_time":"2026-01-08T07:00:00Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","description":"You have used some of your 5-hour limit, it will fully refresh in 1 hour, 33 minutes.","window":"5h","remaining_fraction":0.5,"reset_time":"2026-01-01T12:00:00Z"}]},{"name":"Claude and GPT models","description":"Models within this group: Claude Opus 5.5, Claude Sonnet 5.5","buckets":[{"id":"3p-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":1},{"id":"3p-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":1}]}]}}}"#;

    #[test]
    fn agy_usage_is_read_as_printed() {
        let quota = parse_agy_usage(AGY_USAGE).unwrap_or_default();
        assert_eq!(quota.limits.len(), 4);
        assert_eq!(
            quota.limits[1],
            Limit {
                group: "Gemini Models".into(),
                name: "Five Hour Limit Remaining".into(),
                window: "5h".into(),
                remaining_fraction: Some(0.5),
                reset_time: Some("2026-01-01T12:00:00Z".into()),
                ..Limit::default()
            }
        );
        // An unused limit has no reset time, and none is made up.
        assert_eq!(quota.limits[3].group, "Claude and GPT models");
        assert_eq!(quota.limits[3].remaining_fraction, Some(1.0));
        assert_eq!(quota.limits[3].reset_time, None);
        assert_eq!(parse_agy_usage("Fetching usage..."), None);
        assert_eq!(parse_agy_usage(r#"{"status":"ERROR"}"#), None);
    }

    #[test]
    fn agy_models_are_an_id_and_a_label_a_line() {
        // Four of the twenty lines `agy models` printed.
        let printed = "gemini-4-neon-high\tGemini 4 Neon (High)\ngemini-pro-orchestrator\tOrchestrator (Carbon)\nclaude-opus-5-5-low\tClaude Opus 5.5 (Low)\nclaude-sonnet-5-5-high\tClaude Sonnet 5.5 (High)\n";
        let models = parse_agy_models(printed);
        let ids: Vec<&str> = models.iter().map(|model| model.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "gemini-4-neon-high",
                "gemini-pro-orchestrator",
                "claude-opus-5-5-low",
                "claude-sonnet-5-5-high"
            ]
        );
        assert_eq!(models[1].label, "Orchestrator (Carbon)");
        // The CLI writes this line to standard error. It is not a model.
        assert!(parse_agy_models("Fetching available models...\n").is_empty());
    }

    #[test]
    fn a_claude_rate_limit_line_is_read_as_printed() {
        // The shape of a real line, with made-up amounts, times and ids.
        let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1767268800,"rateLimitType":"five_hour","overageStatus":"rejected","isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.25,"resetsAt":1767268800,"status":"allowed"},"seven_day":{"utilization":0.5,"resetsAt":1767855600,"status":"allowed"}}},"uuid":"u-1","session_id":"s-1"}"#;
        let quota = parse_claude_rate_limit(line).unwrap_or_default();
        assert_eq!(
            quota.limits,
            [
                Limit {
                    window: "five_hour".into(),
                    utilization: Some(0.25),
                    resets_at: Some(1_767_268_800),
                    status: Some("allowed".into()),
                    ..Limit::default()
                },
                Limit {
                    window: "seven_day".into(),
                    utilization: Some(0.5),
                    resets_at: Some(1_767_855_600),
                    status: Some("allowed".into()),
                    ..Limit::default()
                },
            ]
        );
        assert_eq!(parse_claude_rate_limit(r#"{"type":"result"}"#), None);
        assert_eq!(parse_claude_rate_limit("not json"), None);
    }

    #[test]
    fn codex_limits_are_read_from_its_record() {
        // The shape of a real record, with made-up amounts and times.
        let record = r#"{"limit_id":"codex","limit_name":null,"primary":{"used_percent":12.5,"window_minutes":300,"resets_at":1767268800},"secondary":{"used_percent":40.0,"window_minutes":10080,"resets_at":1767855600},"plan_type":"plus"}"#;
        let read = |text: &str| codex_limits(&serde_json::from_str(text).unwrap_or_default());
        let limits = read(record).unwrap_or_default().limits;
        assert_eq!(
            limits[0],
            Limit {
                group: "codex".into(),
                name: "primary".into(),
                window: "5 hours".into(),
                used_percent: Some(12.5),
                resets_at: Some(1_767_268_800),
                ..Limit::default()
            }
        );
        assert_eq!((limits.len(), limits[1].window.as_str()), (2, "7 days"));
        // A null limit is no limit, and no figure is made up for it.
        assert_eq!(
            read(r#"{"limit_id":"codex","primary":null,"secondary":null}"#),
            None
        );
        assert_eq!(read("null"), None);
        assert_eq!(window_words(1440), "1 day");
        assert_eq!(window_words(90), "90 minutes");
    }

    #[test]
    fn a_command_is_read_or_stopped_at_the_timeout() {
        let sh = Path::new("/bin/sh");
        let path = "/usr/bin:/bin";
        let said = run(
            sh,
            &["-c", "printf 'a\\tb\\n'"],
            path,
            Duration::from_secs(5),
        );
        assert_eq!(said.as_deref(), Ok("a\tb\n"));
        let failed = run(sh, &["-c", "exit 3"], path, Duration::from_secs(5));
        assert!(failed.is_err_and(|error| error.contains("ended with")));
        let started = Instant::now();
        let slow = run(
            sh,
            &["-c", "exec sleep 30"],
            path,
            Duration::from_millis(200),
        );
        assert!(slow.is_err_and(|error| error.contains("did not answer")));
        assert!(started.elapsed() < Duration::from_secs(5));
        // Codex has no command that prints an allowance.
        assert_eq!(ask(Agent::Codex, Duration::from_secs(1)), Ok(None));
    }
}
