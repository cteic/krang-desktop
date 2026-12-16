//! What a failed turn most likely means, and what the person can do next.
//!
//! An agent reports a failure as free text. This reads that text for the
//! few causes a person can act on. It never guesses a quota or a reset
//! time: it shows only what the agent itself said.

use super::Agent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The plan's allowance is used up until it resets.
    Limit,
    /// The agent is not signed in on this Mac.
    SignedOut,
    /// The provider is busy or unreachable.
    Busy,
    /// The model named is not one the agent can run.
    Model,
}

/// The cause a failure's text names, if it names one this file knows.
pub fn cause(text: &str) -> Option<Cause> {
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    if has(&[
        "usage limit",
        "rate limit",
        "quota",
        "limit reached",
        "resource_exhausted",
    ]) {
        Some(Cause::Limit)
    } else if has(&[
        "not logged in",
        "/login",
        "unauthorized",
        "401",
        "authenticate",
        "api key",
    ]) {
        Some(Cause::SignedOut)
    } else if has(&[
        "overloaded",
        "503",
        "529",
        "timed out",
        "timeout",
        "connection refused",
    ]) {
        Some(Cause::Busy)
    } else if has(&[
        "model not found",
        "unknown model",
        "invalid model",
        "pull the model",
        "issue with the selected model",
        "model is not supported",
    ]) {
        Some(Cause::Model)
    } else {
        None
    }
}

/// One line on what to do about a failure, under the agent's own words.
pub fn advice(agent: Agent, text: &str) -> Option<String> {
    let program = agent.program();
    Some(match cause(text)? {
        Cause::Limit => format!(
            "{} has reached a usage limit. Your work is kept. Wait for the reset the message names, or open a chat on another agent.",
            agent.label()
        ),
        Cause::SignedOut if agent.runs_locally() => String::from(
            "The local model server refused the request. Check that Ollama is running.",
        ),
        Cause::SignedOut => {
            format!(
                "Sign in with the agent's own program: run `{program}` in a terminal pane, then retry."
            )
        }
        Cause::Busy if agent.runs_locally() => String::from(
            "The local model server did not answer. Check that Ollama is running, then retry.",
        ),
        Cause::Busy => String::from("The provider did not answer. Retry in a moment."),
        Cause::Model => {
            String::from("The agent cannot run that model. Choose another model, then retry.")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_read_for_what_the_person_can_do() {
        assert_eq!(
            cause("You've hit your usage limit. Resets 3pm."),
            Some(Cause::Limit)
        );
        assert_eq!(
            cause("Invalid API key · Please run /login"),
            Some(Cause::SignedOut)
        );
        assert_eq!(cause("API Error: 529 Overloaded"), Some(Cause::Busy));
        assert_eq!(
            cause("model not found, try pulling it first"),
            Some(Cause::Model)
        );
        // The three below are what each CLI printed for an unknown model.
        for said in [
            "There's an issue with the selected model (no-such-model-x). It may not exist or you may not have access to it. Run --model to pick a different model.",
            "The 'no-such-model-x' model is not supported when using Codex with a ChatGPT account.",
            "invalid model selection (--model \"no-such-model-x\" --effort \"\"): model no-such-model-x is not recognized as a known model or custom model in settings",
        ] {
            assert_eq!(cause(said), Some(Cause::Model), "{said}");
        }
        assert_eq!(cause("The fake agent was asked to fail"), None);
        let limit = advice(Agent::Codex, "usage limit reached").unwrap();
        assert!(limit.contains("Codex") && limit.contains("another agent"));
        assert!(
            advice(Agent::Local, "connection refused")
                .unwrap()
                .contains("Ollama")
        );
        assert!(
            advice(Agent::Claude, "please run /login")
                .unwrap()
                .contains("`claude`")
        );
    }
}
