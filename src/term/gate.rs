//! How often one terminal may call the person.

use std::time::{Duration, Instant};

/// How often one terminal may ask for the person, so a program that
/// prints a bell in a loop cannot sound or post again and again. A few
/// calls may come together; after that, one each [`Gate::EVERY`].
#[derive(Debug, Clone)]
pub struct Gate {
    tokens: f32,
    last: Option<Instant>,
}

impl Default for Gate {
    fn default() -> Self {
        Self {
            tokens: Self::BURST,
            last: None,
        }
    }
}

impl Gate {
    pub const BURST: f32 = 2.0;
    pub const EVERY: Duration = Duration::from_secs(30);

    /// Whether a call that came `now` may sound or post.
    pub fn allow(&mut self, now: Instant) -> bool {
        if let Some(last) = self.last {
            let gained =
                now.saturating_duration_since(last).as_secs_f32() / Self::EVERY.as_secs_f32();
            self.tokens = (self.tokens + gained).min(Self::BURST);
        }
        self.last = Some(now);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_cannot_ask_more_than_the_gate_allows() {
        let mut gate = Gate::default();
        let start = Instant::now();
        let allowed = (0..10_000)
            .filter(|step| gate.allow(start + Duration::from_millis(*step)))
            .count();
        assert_eq!(allowed, 2);
        // Ten seconds of calls later, still nothing more.
        assert!(!gate.allow(start + Duration::from_secs(10)));
        // After a quiet minute the burst is back, and spent again.
        assert!(gate.allow(start + Duration::from_secs(70)));
        assert!(gate.allow(start + Duration::from_secs(71)));
        assert!(!gate.allow(start + Duration::from_secs(72)));
    }
}
