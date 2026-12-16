//! One picture of a device: asked for, made small enough to draw, and kept
//! in memory only.
//!
//! `simctl` writes a picture to a file and to nothing else: given `-`, it
//! writes a file of that name. So a simulator's picture is on disk, in a
//! folder only the owner can open, for the moment it takes to read it.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::advanced::graphics::image as pixels;
use iced::advanced::image::Handle;

use super::tools::{self, Tools};
use super::{Device, Platform};

/// The folder under the state folder that pictures pass through.
pub const PASSING: &str = "preview";
const WITHIN: Duration = Duration::from_secs(15);

/// What is on a device's screen, as it is drawn in the pane.
#[derive(Debug, Clone)]
pub struct Picture {
    pub handle: Handle,
    /// The size of `handle`.
    pub shown: (u32, u32),
    /// The size of the device's own screen, in its pixels.
    pub screen: (u32, u32),
    /// The same for the same screen, so an unchanged one is not drawn.
    pub mark: u64,
}

impl Picture {
    /// A number for what is drawn, the same for the same pixels.
    pub fn name(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        if let Handle::Rgba { pixels, .. } = &self.handle {
            pixels.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Writes the picture as a PNG the owner alone can open, in a folder
    /// made for it.
    pub fn save(&self, file: &Path) -> Result<(), String> {
        let folder = file.parent().ok_or("No folder for the picture")?;
        closed(folder)?;
        pixels::load(&self.handle)
            .map_err(|error| error.to_string())?
            .save(file)
            .map_err(|error| error.to_string())
    }
}

/// What a tool gave, before any of it is unpacked.
pub enum Taken {
    /// A picture file.
    File(Vec<u8>),
    /// Width, height, and four bytes a pixel.
    Pixels(u32, u32, Vec<u8>),
}

/// Removes the file when the one waiting for it goes away.
struct Passing(PathBuf);

impl Drop for Passing {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Makes a folder for pictures, closed to other people.
fn closed(folder: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::set_permissions(folder, PermissionsExt::from_mode(0o700)))
        .map_err(|error| format!("No place for a picture: {error}"))
}

/// Removes any picture an earlier run left when it was cut off.
pub fn sweep(state_dir: &Path) {
    let _ = std::fs::remove_dir_all(state_dir.join(PASSING));
}

/// Asks for a picture. `name` keeps two panes' files apart.
pub async fn take(
    tools: &Tools,
    device: &Device,
    state_dir: &Path,
    name: &str,
) -> Result<Taken, String> {
    match device.platform {
        Platform::Ios => {
            let xcrun = tools.xcrun.as_ref().ok_or("Xcode was not found")?;
            let folder = state_dir.join(PASSING);
            closed(&folder)?;
            let file = Passing(folder.join(format!("{name}.jpg")));
            let path = file.0.to_string_lossy().into_owned();
            // A JPEG is a 25th of the size of the bitmap and no slower.
            let args = [
                "simctl",
                "io",
                &device.id,
                "screenshot",
                "--type=jpeg",
                &path,
            ];
            tools::run(xcrun, &args, WITHIN).await?;
            let bytes = std::fs::read(&file.0)
                .map_err(|error| format!("The picture could not be read: {error}"))?;
            Ok(Taken::File(bytes))
        }
        Platform::Android => {
            let adb = tools.adb.as_ref().ok_or("adb was not found")?;
            let args = ["-s", &device.id, "exec-out", "screencap"];
            raw(tools::run(adb, &args, WITHIN).await?)
        }
    }
}

/// Reads what `screencap` sends: width, height, pixel format and colour
/// space, four bytes each, then four bytes a pixel.
pub fn raw(mut bytes: Vec<u8>) -> Result<Taken, String> {
    let word = |at: usize| {
        let four = bytes.get(at..at + 4)?;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    };
    let (Some(width), Some(height), Some(format)) = (word(0), word(4), word(8)) else {
        return Err(String::from("adb sent no picture"));
    };
    let size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4));
    // 1 is RGBA, 2 the same with the last byte unused.
    match size {
        Some(size) if size > 0 && bytes.len() == size + 16 && matches!(format, 1 | 2) => {
            bytes.drain(..16);
            Ok(Taken::Pixels(width, height, bytes))
        }
        _ => Err(String::from("adb sent a picture this cannot read")),
    }
}

impl Taken {
    /// Names the content. Not a security hash.
    pub fn mark(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        match self {
            Taken::File(bytes) => bytes.hash(&mut hasher),
            Taken::Pixels(_, _, bytes) => bytes.hash(&mut hasher),
        }
        hasher.finish()
    }

    /// Unpacks the picture and makes it at most `tall` pixels high, so the
    /// window draws it at about its own size.
    pub fn ready(self, tall: u32) -> Result<Picture, String> {
        let mark = self.mark();
        let (screen, (shown, small)) = match self {
            Taken::File(bytes) => {
                let unpacked = pixels::load(&Handle::from_bytes(bytes))
                    .map_err(|_| String::from("The picture could not be unpacked"))?;
                let (width, height) = unpacked.dimensions();
                ((width, height), shrink(&unpacked, width, height, tall))
            }
            Taken::Pixels(width, height, bytes) => {
                ((width, height), shrink(&bytes, width, height, tall))
            }
        };
        Ok(Picture {
            handle: Handle::from_rgba(shown.0, shown.1, small),
            shown,
            screen,
            mark,
        })
    }
}

/// Averages the source pixels under each drawn pixel. It never enlarges.
fn shrink(bytes: &[u8], width: u32, height: u32, tall: u32) -> ((u32, u32), Vec<u8>) {
    let new_height = height.min(tall.max(1));
    let new_width = (u64::from(width) * u64::from(new_height) / u64::from(height)).max(1) as u32;
    let span = |at: u32, new: u32, old: u32| {
        let edge = |at: u32| (u64::from(at) * u64::from(old) / u64::from(new)) as usize;
        edge(at)..edge(at + 1).max(edge(at) + 1)
    };
    let columns: Vec<_> = (0..new_width).map(|x| span(x, new_width, width)).collect();
    let mut small = Vec::with_capacity(new_width as usize * new_height as usize * 4);
    for y in 0..new_height {
        let lines = span(y, new_height, height);
        for column in &columns {
            let mut sum = [0u32; 3];
            for line in lines.clone() {
                let start = line * width as usize * 4;
                for pixel in bytes[start + column.start * 4..start + column.end * 4]
                    .as_chunks::<4>()
                    .0
                {
                    sum[0] += u32::from(pixel[0]);
                    sum[1] += u32::from(pixel[1]);
                    sum[2] += u32::from(pixel[2]);
                }
            }
            let count = (lines.len() * column.len()) as u32;
            small.extend(sum.map(|sum| (sum / count) as u8));
            small.push(255);
        }
    }
    ((new_width, new_height), small)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::Power;

    fn device(platform: Platform, id: &str) -> Device {
        Device {
            platform,
            id: String::from(id),
            name: String::from("demo"),
            system: String::new(),
            power: Power::On,
        }
    }

    #[test]
    fn a_smaller_picture_averages_and_a_small_one_is_left_alone() {
        // Two columns, black then white, two lines.
        let bytes = [[0, 0, 0, 255], [255, 255, 255, 255]].concat().repeat(2);
        let (size, small) = shrink(&bytes, 2, 2, 1);
        assert_eq!((size, small), ((1, 1), vec![127, 127, 127, 255]));
        assert_eq!(shrink(&bytes, 2, 2, 900), ((2, 2), bytes));
    }

    #[test]
    fn a_cut_off_or_empty_answer_is_not_a_picture() {
        let mut sent = [2u32, 1, 1, 1].map(u32::to_le_bytes).concat();
        sent.extend([1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(matches!(raw(sent.clone()), Ok(Taken::Pixels(2, 1, _))));
        sent.pop();
        assert!(raw(sent).is_err());
        assert!(raw(Vec::new()).is_err());
        assert!(raw([0u32; 4].map(u32::to_le_bytes).concat()).is_err());
        assert!(Taken::File(b"no picture".to_vec()).ready(100).is_err());
    }

    #[tokio::test]
    async fn a_simulators_picture_leaves_no_file_behind() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scripts");
        let tools = Tools {
            xcrun: Some(root.join("fake-xcrun")),
            developer: None,
            adb: Some(root.join("fake-adb")),
            emulator: None,
        };
        let dir = std::env::temp_dir().join(format!("krang-picture-{}", std::process::id()));
        let phone = device(Platform::Ios, "DEMO-0001");
        let taken = take(&tools, &phone, &dir, "one").await;
        let picture = taken.and_then(|taken| taken.ready(437));
        let left = std::fs::read_dir(dir.join(PASSING)).map(Iterator::count);
        sweep(&dir);
        assert!(!dir.join(PASSING).exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left.ok(), Some(0));
        let picture = picture.unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((picture.shown, picture.screen), ((201, 437), (402, 874)));

        let emulator = device(Platform::Android, "emulator-5580");
        let taken = take(&tools, &emulator, &dir, "two").await;
        let same = taken.and_then(|taken| taken.ready(437));
        assert_eq!(same.map(|same| same.shown), Ok((201, 437)));
    }
}
