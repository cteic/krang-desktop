//! Times a first and a second read of the other apps' records on this Mac.
//! It prints counts and times only, and leaves its cache in the folder it
//! is given, which must not be the app's own state folder.
//!
//!     cargo run --release --example outside_time -- "$(mktemp -d)"

use krang_desktop::shell::ledger::now_seconds;
use krang_desktop::shell::spend::{Clock, outside};

fn main() {
    let state = std::env::args().nth(1).expect("a folder for the cache");
    let state = std::path::PathBuf::from(state);
    let home = dirs::home_dir().expect("a home folder");
    let clock = Clock {
        now: now_seconds(),
        offset: 0,
    };
    for round in ["first", "second"] {
        let began = std::time::Instant::now();
        let read = outside::read(&home, &state, clock);
        println!(
            "{round} read: {} ms, {} files, {} opened, {} unread, {} lines skipped",
            began.elapsed().as_millis(),
            read.files,
            read.opened,
            read.unread,
            read.skipped
        );
    }
}
