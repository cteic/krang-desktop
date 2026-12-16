//! Who pays for an agent's turns: the person's own login, or an API key.
//!
//! The login is the default for every agent. In that mode the agent starts
//! without any variable that would switch it to paid API billing, so a key
//! exported for other work never bills a chat without the person knowing.
//! In key mode the key saved in the Keychain goes into that agent's own
//! environment for that run, and nowhere else. See `docs/billing.md`.

mod secret;

pub use secret::{HIDDEN, Secret, scrub};
