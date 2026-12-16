//! The "Check key" button: one request to the provider's list of models,
//! which costs nothing and sends no prompt. It runs only on a press.
//!
//! The request goes through `curl`, with the key in a header that `curl`
//! reads from its standard input, so the key never shows in a process list.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::billing::{Provider, Secret};

pub const CURL: &str = "/usr/bin/curl";

/// What the provider said about a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Valid,
    Wrong,
    NoNetwork,
    /// Any other answer, with its HTTP status or what went wrong.
    Unclear(String),
}

impl Verdict {
    pub fn words(&self) -> String {
        match self {
            Verdict::Valid => String::from("The key works."),
            Verdict::Wrong => {
                String::from("The provider refused this key. Check it, or paste it again.")
            }
            Verdict::NoNetwork => {
                String::from("No answer: the network or the provider could not be reached.")
            }
            Verdict::Unclear(what) => format!("No clear answer: {what}."),
        }
    }
}

/// The address of the free list of models, and the headers that carry the
/// key, one per line.
pub fn request(provider: Provider, key: &Secret) -> (&'static str, String) {
    let key = key.expose();
    match provider {
        Provider::Anthropic => (
            "https://api.anthropic.com/v1/models",
            format!("x-api-key: {key}\nanthropic-version: 2023-06-01\n"),
        ),
        Provider::OpenAi => (
            "https://api.openai.com/v1/models",
            format!("Authorization: Bearer {key}\n"),
        ),
        Provider::Google => (
            "https://generativelanguage.googleapis.com/v1beta/models",
            format!("x-goog-api-key: {key}\n"),
        ),
        Provider::DeepSeek => (
            "https://api.deepseek.com/models",
            format!("Authorization: Bearer {key}\n"),
        ),
    }
}

/// What an HTTP status means for a key.
pub fn verdict(provider: Provider, status: &str) -> Verdict {
    match (provider, status.trim()) {
        (_, "200") => Verdict::Valid,
        (_, "401" | "403") | (Provider::Google, "400") => Verdict::Wrong,
        (_, "000" | "") => Verdict::NoNetwork,
        (_, other) => Verdict::Unclear(format!("the provider answered with status {other}")),
    }
}

/// Asks with the given `curl`, for the tests.
pub fn check_with(curl: &Path, provider: Provider, key: &Secret) -> Verdict {
    let (url, headers) = request(provider, key);
    let child = Command::new(curl)
        .args(["-sS", "-o", "/dev/null", "-w", "%{http_code}"])
        .args(["--max-time", "15", "-H", "@-", url])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => return Verdict::Unclear(format!("curl did not start: {error}")),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(headers.as_bytes());
    }
    drop(headers);
    let Ok(output) = child.wait_with_output() else {
        return Verdict::Unclear(String::from("curl did not finish"));
    };
    let status = String::from_utf8_lossy(&output.stdout).into_owned();
    match output.status.code() {
        Some(0) => verdict(provider, &status),
        // Could not resolve, could not connect, timed out, TLS failed.
        Some(5 | 6 | 7 | 28 | 35) => Verdict::NoNetwork,
        _ if status.trim() == "000" => Verdict::NoNetwork,
        Some(code) => Verdict::Unclear(format!("curl ended with code {code}")),
        None => Verdict::Unclear(String::from("curl was stopped")),
    }
}

pub fn check(provider: Provider, key: &Secret) -> Verdict {
    check_with(Path::new(CURL), provider, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_read_as_plain_answers() {
        assert_eq!(verdict(Provider::Anthropic, "200"), Verdict::Valid);
        assert_eq!(verdict(Provider::OpenAi, "401"), Verdict::Wrong);
        assert_eq!(verdict(Provider::DeepSeek, "401"), Verdict::Wrong);
        assert_eq!(verdict(Provider::Google, "400"), Verdict::Wrong);
        assert!(matches!(
            verdict(Provider::Anthropic, "400"),
            Verdict::Unclear(_)
        ));
        assert_eq!(verdict(Provider::Anthropic, "000"), Verdict::NoNetwork);
        for verdict in [Verdict::Valid, Verdict::Wrong, Verdict::NoNetwork] {
            assert!(!verdict.words().contains('\u{2014}'));
        }
    }

    #[test]
    fn the_key_goes_on_standard_input_never_in_the_arguments() {
        let dir = std::env::temp_dir().join(format!("krang-keycheck-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let curl = dir.join("curl");
        let script = format!(
            "#!/bin/sh\necho \"$@\" > {0}/args\ncat > {0}/stdin\nprintf 401\n",
            dir.display()
        );
        std::fs::write(&curl, script).unwrap();
        std::fs::set_permissions(&curl, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let key = Secret::new("sk-test-0000-check-made-up").unwrap();
        assert_eq!(check_with(&curl, Provider::Anthropic, &key), Verdict::Wrong);
        let args = std::fs::read_to_string(dir.join("args")).unwrap();
        let stdin = std::fs::read_to_string(dir.join("stdin")).unwrap();
        assert!(!args.contains("sk-test"), "{args}");
        assert!(args.contains("https://api.anthropic.com/v1/models"));
        assert!(stdin.contains("x-api-key: sk-test-0000-check-made-up"));
        // No network: curl ends with code 7 and prints 000.
        std::fs::write(&curl, "#!/bin/sh\ncat >/dev/null\nprintf 000\nexit 7\n").unwrap();
        assert_eq!(
            check_with(&curl, Provider::DeepSeek, &key),
            Verdict::NoNetwork
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn each_provider_is_asked_at_its_list_of_models() {
        let key = Secret::new("sk-test-0000").unwrap();
        let urls = [
            Provider::Anthropic,
            Provider::OpenAi,
            Provider::Google,
            Provider::DeepSeek,
        ]
        .map(|provider| request(provider, &key).0);
        assert!(
            urls.iter()
                .all(|url| url.starts_with("https://") && url.ends_with("models"))
        );
        assert!(
            request(Provider::DeepSeek, &key)
                .1
                .starts_with("Authorization: Bearer")
        );
    }
}
