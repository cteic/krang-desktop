//! A tour plays a script on the window, for recording a demo. `script` has
//! its cues, and `doors` what it may start and answer.

pub use doors::{answer, heard};

mod doors;
mod hand;
mod script;
#[cfg(test)]
mod tests;
