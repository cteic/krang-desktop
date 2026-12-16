//! The live picture: one picture after another, for as long as someone
//! looks. The window makes this stream while the pane is on show and drops
//! it when the pane is hidden, which ends the tool that was running too.

use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::futures::{SinkExt, Stream};
use tokio::sync::Notify;

use super::picture::{self, Picture};
use super::tools::Tools;
use super::{Device, Platform};

/// How many pictures in a row may fail before the stream gives up.
const TRIES: u32 = 4;

#[derive(Debug, Clone)]
pub enum Seen {
    Picture(Picture),
    /// No more pictures will come, and why.
    Lost(String),
}

/// What to watch, and how closely.
#[derive(Debug, Clone)]
pub struct Watch {
    pub pane: u64,
    pub tools: Tools,
    pub device: Device,
    pub state_dir: PathBuf,
    /// How many pixels high the picture is drawn.
    pub tall: u32,
    /// Whether the window is in front.
    pub front: bool,
    /// Goes up when the person asks to try again.
    pub turn: u32,
    /// The person touched the device, so look at once.
    pub poke: Arc<Notify>,
}

/// Two watches that hash alike are one stream, so a change here ends the
/// old stream and starts a new one.
impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.pane, &self.device.id, self.tall).hash(state);
        (self.front, self.turn).hash(state);
    }
}

/// How long to wait before the next picture, after `same` pictures in a
/// row that showed nothing new. The tools take about half a second for each
/// picture, and a simulator's costs a fifth of a second of one processor
/// core, so a still screen is asked less often.
pub fn pause(platform: Platform, same: u32, front: bool) -> Duration {
    let moving = match platform {
        Platform::Ios => 100,
        Platform::Android => 50,
    };
    Duration::from_millis(match (front, same) {
        (false, _) => 2000,
        (true, 0..=2) => moving,
        (true, 3..=9) => 700,
        (true, _) => 1500,
    })
}

pub fn stream(watch: &Watch) -> impl Stream<Item = Seen> + use<> {
    let watch = watch.clone();
    iced::stream::channel(1, async move |mut sender| {
        let name = format!("{}-{}", std::process::id(), watch.pane);
        let (mut mark, mut same, mut failed) = (None, 0, 0);
        loop {
            let taken = picture::take(&watch.tools, &watch.device, &watch.state_dir, &name).await;
            let tall = watch.tall;
            // Unpacking a picture takes a moment, so not on this thread.
            let ready = tokio::task::spawn_blocking(move || {
                let taken = taken?;
                match Some(taken.mark()) == mark {
                    true => Ok(None),
                    false => taken.ready(tall).map(Some),
                }
            });
            match ready.await.unwrap_or_else(|error| Err(error.to_string())) {
                Ok(Some(picture)) => {
                    (mark, same, failed) = (Some(picture.mark), 0, 0);
                    if sender.send(Seen::Picture(picture)).await.is_err() {
                        return;
                    }
                }
                Ok(None) => (same, failed) = (same + 1, 0),
                Err(why) => {
                    failed += 1;
                    if failed == TRIES {
                        let _ = sender.send(Seen::Lost(why)).await;
                        return;
                    }
                }
            }
            let pause = pause(watch.device.platform, same.max(failed * 3), watch.front);
            tokio::select! {
                () = tokio::time::sleep(pause) => {}
                () = watch.poke.notified() => same = 0,
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::Power;
    use iced::futures::StreamExt;

    fn watch(program: &str, id: &str) -> Watch {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts");
        Watch {
            pane: 1,
            tools: Tools {
                xcrun: Some(root.join(program)),
                developer: None,
                adb: None,
                emulator: None,
            },
            device: Device {
                platform: Platform::Ios,
                id: String::from(id),
                name: String::from("demo"),
                system: String::new(),
                power: Power::On,
            },
            state_dir: std::env::temp_dir().join(format!("krang-watch-{}", std::process::id())),
            tall: 200,
            front: true,
            turn: 0,
            poke: Arc::new(Notify::new()),
        }
    }

    #[test]
    fn a_still_screen_is_asked_less_often() {
        let waits: Vec<u128> = [0, 3, 10, 500]
            .map(|same| pause(Platform::Ios, same, true).as_millis())
            .to_vec();
        assert_eq!(waits, [100, 700, 1500, 1500]);
        assert_eq!(pause(Platform::Android, 0, false).as_millis(), 2000);
    }

    #[tokio::test]
    async fn an_unchanged_screen_is_sent_once() {
        let watch = watch("fake-xcrun", "DEMO-0001");
        let mut seen = Box::pin(stream(&watch));
        assert!(matches!(seen.next().await, Some(Seen::Picture(_))));
        let more = tokio::time::timeout(Duration::from_secs(2), seen.next()).await;
        assert!(more.is_err(), "the same picture came again");
        drop(seen);
        picture::sweep(&watch.state_dir);
    }

    #[tokio::test]
    async fn a_device_that_went_away_ends_the_stream_with_a_reason() {
        let watch = watch("fake-xcrun", "GONE");
        let seen: Vec<Seen> = stream(&watch).collect().await;
        assert!(matches!(&seen[..], [Seen::Lost(why)] if why.contains("not answered")));
    }
}
