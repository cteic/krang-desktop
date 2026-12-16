//! Measures the preview's live picture on one device, named by its id:
//!
//!   cargo run --release --example preview_rate -- ios <id> 20
//!   cargo run --release --example preview_rate -- android emulator-5580 20
//!
//! It prints how many pictures came and the processor time spent on them,
//! by this program and by the tools it ran. It keeps no picture.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::futures::StreamExt;
use krang_desktop::preview::tools::Tools;
use krang_desktop::preview::watch::{self, Seen, Watch};
use krang_desktop::preview::{Device, Platform, Power, picture};

/// Seconds of processor time, by this program or by the ones it ran.
fn spent(who: i32) -> f64 {
    let mut usage = unsafe { std::mem::zeroed::<libc::rusage>() };
    unsafe { libc::getrusage(who, &mut usage) };
    let seconds = |time: libc::timeval| time.tv_sec as f64 + time.tv_usec as f64 / 1e6;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [platform, id, seconds] = args.as_slice() else {
        eprintln!("usage: preview_rate ios|android <device id> <seconds>");
        std::process::exit(2);
    };
    let length = Duration::from_secs(seconds.parse().unwrap_or(20));
    let watch = Watch {
        pane: 0,
        tools: Tools::find().await,
        device: Device {
            platform: match platform.as_str() {
                "android" => Platform::Android,
                _ => Platform::Ios,
            },
            id: id.clone(),
            name: id.clone(),
            system: String::new(),
            power: Power::On,
        },
        state_dir: std::env::temp_dir().join("krang-preview-rate"),
        tall: 1400,
        front: true,
        turn: 0,
        poke: Arc::default(),
    };
    let (began, own, tools) = (
        Instant::now(),
        spent(libc::RUSAGE_SELF),
        spent(libc::RUSAGE_CHILDREN),
    );
    let mut seen = Box::pin(watch::stream(&watch));
    let mut pictures = 0;
    while let Ok(Some(next)) =
        tokio::time::timeout(length.saturating_sub(began.elapsed()), seen.next()).await
    {
        match next {
            Seen::Picture(_) => pictures += 1,
            Seen::Lost(why) => eprintln!("lost: {why}"),
        }
    }
    let took = began.elapsed().as_secs_f64();
    println!(
        "{pictures} new pictures in {took:.1} s: {:.2} a second. Processor: {:.0}% of a core here, {:.0}% in the tools",
        f64::from(pictures) / took,
        (spent(libc::RUSAGE_SELF) - own) / took * 100.0,
        (spent(libc::RUSAGE_CHILDREN) - tools) / took * 100.0,
    );
    drop(seen);
    picture::sweep(&watch.state_dir);
}
